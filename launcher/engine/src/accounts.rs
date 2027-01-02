mod auth;
mod login;
mod model;
pub(crate) use model::ProfileResponse;
pub use model::{AccountSnapshot, CapeSummary, ProfileSummary, SignInProgress};
type AccountReply = crate::Reply<AccountSnapshot>;
mod refresh;
pub(crate) use refresh::LaunchAccount;
#[cfg(all(test, unix))]
use refresh::LaunchAuthError;
mod store;
#[cfg(test)]
mod tests;
mod wardrobe;

use crate::Engine;
use md5::{Digest, Md5};

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use store::{Account, Store};

const UNAVAILABLE: &str = "Microsoft sign-in is unavailable. Configure SheepLauncher with a Microsoft application client ID.";
const OWNER_REQUIRED: &str =
    "Sign in with a Microsoft account that owns Minecraft: Java Edition first.";
const UNKNOWN: &str = "Unknown account ID.";
const SIGN_IN_AGAIN: &str = "This Microsoft account needs to be signed in again.";

#[derive(Default)]
pub(crate) struct AccountState {
    state: Mutex<State>,
    edits: Mutex<EditQueue>,
    edit_worker: Mutex<()>,
    queued: Mutex<HashMap<Request, uuid::Uuid>>,
    #[cfg(test)]
    queue_pause: Mutex<()>,
    pub(crate) skins: Mutex<()>,
}

pub enum AccountEdit {
    Select(String),
    Move {
        account_id: String,
        target_id: String,
    },
    Remove(String),
    AddOffline(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SignInMethod {
    Device,
    Browser,
}

#[derive(Clone)]
pub struct LoginRequest {
    pub login_id: String,
    pub account_id: Option<String>,
    pub method: SignInMethod,
}

#[derive(Clone)]
pub struct RefreshRequest {
    pub account_id: String,
    pub refresh_id: String,
}

pub struct ProfileName {
    pub login_id: String,
    pub name: String,
}

pub struct SkinChange {
    pub account_id: String,
    pub confirmed: bool,
    pub upload: Option<SkinUpload>,
}

pub struct SkinUpload {
    pub png: Vec<u8>,
    pub model: crate::SkinModel,
}

#[derive(Default)]
struct EditQueue {
    pending: VecDeque<PendingEdit>,
    scheduled: bool,
}

struct PendingEdit {
    operation: AccountEdit,
    reply: async_channel::Sender<AccountReply>,
}

#[derive(Clone, Eq, Hash, PartialEq)]
enum Request {
    Login(String),
    Refresh(String, String),
}

impl Request {
    fn login(id: &str) -> Result<Self, String> {
        Ok(Self::Login(request_id(id, "login")?.into()))
    }

    fn refresh(request: &RefreshRequest) -> Result<Self, String> {
        Ok(Self::Refresh(
            account_id(&request.account_id)?.into(),
            request_id(&request.refresh_id, "refresh")?.into(),
        ))
    }
}

struct Reservation {
    request: Request,
    generation: uuid::Uuid,
}

#[derive(Default)]
struct State {
    sequence: u64,
    default_revision: u64,
    loaded: bool,
    storage_error: Option<String>,
    store: Store,
    used_login_ids: HashSet<String>,
    login: Option<login::Login>,
    refreshes: HashMap<String, Arc<refresh::Refresh>>,
    changes: HashSet<String>,
    capes: HashMap<String, Vec<u8>>,
    cape_downloads: usize,
}

pub(crate) fn offline_uuid(name: &str) -> String {
    let mut bytes: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}")).into();
    bytes[6] = (bytes[6] & 15) | 0x30;
    bytes[8] = (bytes[8] & 63) | 0x80;
    uuid::Uuid::from_bytes(bytes).simple().to_string()
}

fn valid_name(name: &str, minimum: usize) -> bool {
    (minimum..=16).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id.bytes().all(|b| b.is_ascii_hexdigit())
        && id != "00000000000000000000000000000000"
}

fn request_id<'a>(id: &'a str, kind: &str) -> Result<&'a str, String> {
    if id.trim().is_empty() || id.encode_utf16().count() > 128 {
        return Err(format!(
            "Specify a nonempty {kind} ID of at most 128 characters"
        ));
    }
    Ok(id)
}

fn account_id(id: &str) -> Result<&str, String> {
    if id.is_empty() {
        return Err("Specify an account ID".into());
    }
    Ok(id)
}

impl Engine {
    pub fn queue_account_edit(
        &self,
        operation: AccountEdit,
    ) -> Result<async_channel::Receiver<AccountReply>, String> {
        let (reply, receiver) = async_channel::bounded(1);
        let mut edits = self.accounts.edits.lock().unwrap();
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        let start_worker = !edits.scheduled;
        edits.scheduled = true;
        edits.pending.push_back(PendingEdit { operation, reply });
        drop(edits);
        if start_worker {
            let engine = self.clone();
            blocking::unblock(move || {
                #[cfg(test)]
                drop(engine.accounts.queue_pause.lock().unwrap());
                engine.drain_account_edits();
            })
            .detach();
        }
        Ok(receiver)
    }

    pub(crate) fn drain_account_edits(&self) {
        let _worker = self.accounts.edit_worker.lock().unwrap();
        loop {
            let edit = {
                let mut edits = self.accounts.edits.lock().unwrap();
                let Some(edit) = edits.pending.pop_front() else {
                    edits.scheduled = false;
                    break;
                };
                edit
            };
            let result = match edit.operation {
                AccountEdit::Select(id) => self.accounts_select(&id),
                AccountEdit::Move {
                    account_id,
                    target_id,
                } => self.accounts_move(&account_id, &target_id),
                AccountEdit::Remove(id) => self.accounts_remove(&id),
                AccountEdit::AddOffline(name) => self.accounts_add_offline(&name),
            };
            let _ = edit.reply.try_send(result);
        }
    }

    pub fn queue_login(
        &self,
        login: LoginRequest,
    ) -> Result<async_channel::Receiver<AccountReply>, String> {
        self.queue_account(
            Request::login(&login.login_id)?,
            move |engine, reservation| engine.start_login(login, Some(reservation)),
        )
    }

    pub fn queue_refresh(
        &self,
        refresh: RefreshRequest,
    ) -> Result<async_channel::Receiver<AccountReply>, String> {
        self.queue_account(Request::refresh(&refresh)?, move |engine, reservation| {
            engine.start_refresh(refresh, Some(reservation))
        })
    }

    pub fn queue_cancel_login(
        &self,
        id: &str,
    ) -> Result<async_channel::Receiver<AccountReply>, String> {
        self.queue_cancel_account(Request::login(id)?, Self::accounts_cancel, id.to_owned())
    }

    pub fn queue_cancel_refresh(
        &self,
        refresh: RefreshRequest,
    ) -> Result<async_channel::Receiver<AccountReply>, String> {
        self.queue_cancel_account(
            Request::refresh(&refresh)?,
            Self::accounts_cancel_refresh,
            refresh,
        )
    }

    fn remove_queued(&self, request: &Request) -> bool {
        self.accounts
            .queued
            .lock()
            .unwrap()
            .remove(request)
            .is_some()
    }

    fn queue_cancel_account<I: Send + 'static>(
        &self,
        request: Request,
        action: crate::Operation<AccountSnapshot, I>,
        input: I,
    ) -> Result<async_channel::Receiver<AccountReply>, String> {
        if self.remove_queued(&request) {
            self.queue(|engine, ()| engine.account_snapshot(), ())
        } else {
            self.queue(action, input)
        }
    }

    fn queue_account(
        &self,
        request: Request,
        action: impl FnOnce(&Self, &Reservation) -> AccountReply + Send + 'static,
    ) -> Result<async_channel::Receiver<AccountReply>, String> {
        let mut queued = self.accounts.queued.lock().unwrap();
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        if queued.contains_key(&request) {
            return Err("This account request is already pending.".into());
        }
        let generation = uuid::Uuid::new_v4();
        queued.insert(request.clone(), generation);
        drop(queued);
        let reservation = Reservation {
            request,
            generation,
        };
        let engine = self.clone();
        let (sender, receiver) = async_channel::bounded(1);
        blocking::unblock(move || {
            #[cfg(test)]
            drop(engine.accounts.queue_pause.lock().unwrap());
            #[cfg(feature = "qa-fixtures")]
            let result = engine
                .hold_qa_work()
                .and_then(|()| action(&engine, &reservation));
            #[cfg(not(feature = "qa-fixtures"))]
            let result = action(&engine, &reservation);
            engine.release_reservation(&reservation);
            let _ = sender.try_send(result);
        })
        .detach();
        Ok(receiver)
    }

    fn release_reservation(&self, reservation: &Reservation) -> bool {
        let mut queued = self.accounts.queued.lock().unwrap();
        if queued.get(&reservation.request) != Some(&reservation.generation) {
            return false;
        }
        queued.remove(&reservation.request);
        true
    }

    fn claim_account_request(&self, reservation: Option<&Reservation>) -> Result<(), String> {
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        if let Some(reservation) = reservation
            && !self.release_reservation(reservation)
        {
            return Err(match reservation.request {
                Request::Login(_) => login::CANCELLED,
                Request::Refresh(..) => auth::Failure::Cancelled.refresh_error(),
            }
            .into());
        }
        Ok(())
    }

    pub(crate) fn stop_accounts(&self) {
        self.accounts.queued.lock().unwrap().clear();
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = &self.qa_recovery {
            fixture.stop();
        }
        let mut state = self.accounts.state.lock().unwrap();
        state.stop_login();
        for (_, refresh) in state.refreshes.drain() {
            refresh.cancel();
        }
    }

    fn client_id(&self) -> Result<String, String> {
        Ok(self
            .global()?
            .remove("MSAClientIDOverride")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::MSA_CLIENT_ID.to_owned()))
    }

    fn account_state(&self) -> Result<MutexGuard<'_, State>, String> {
        #[cfg(feature = "qa-fixtures")]
        if self.qa_recovery.is_some() {
            return Err("Account access is disabled in the synthetic recovery fixture.".into());
        }
        let mut state = self.accounts.state.lock().unwrap();
        if !state.loaded {
            state.loaded = true;
            match Store::load(&self.data) {
                Ok(store) => state.store = store,
                Err(error) => state.storage_error = Some(error),
            }
        }
        state.expire_login();
        if let Some(error) = &state.storage_error {
            return Err(error.clone());
        }
        Ok(state)
    }

    fn edit_accounts(
        &self,
        edit: impl FnOnce(&mut Store, &State, &str) -> Result<bool, String>,
    ) -> AccountReply {
        let client = self.client_id()?;
        let mut state = self.account_state()?;
        let mut updated = state.store.clone();
        if edit(&mut updated, &state, &client)? {
            updated.save(&self.data)?;
            state.publish(updated);
        }
        Ok(state.snapshot(&client))
    }

    pub(crate) fn account_snapshot(&self) -> AccountReply {
        self.launch_account_snapshot().map(|(snapshot, _)| snapshot)
    }

    pub(crate) fn launch_account_snapshot(&self) -> Result<(AccountSnapshot, u64), String> {
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = &self.qa_recovery {
            return fixture.accounts().map(|snapshot| (snapshot, 0));
        }
        let client = self.client_id()?;
        let mut state = self.account_state()?;
        Ok((state.snapshot(&client), state.default_revision))
    }

    pub async fn accounts_list(&self) -> AccountReply {
        self.background(Self::account_snapshot).await
    }

    pub fn accounts_add_offline(&self, name: &str) -> AccountReply {
        self.edit_accounts(|store, _, client| {
            if !valid_name(name, 3) {
                return Err(
                    "Use 3–16 letters, numbers or underscores for the offline name.".into(),
                );
            }
            if store.owner(client, false).is_none() {
                return Err(OWNER_REQUIRED.into());
            }
            let row = Account::offline(name);
            if store.find(&row.id()).is_some() {
                return Err("An offline profile with this name already exists.".into());
            }
            store.accounts.push(row);
            Ok(true)
        })
    }

    pub(crate) fn remember_launch_account(
        &self,
        id: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        self.edit_accounts(|store, _, client| {
            if self.stopping() || cancelled() {
                return Err("Aborted".into());
            }
            if !store.active_id().is_empty()
                || !store.find(id).is_some_and(|account| {
                    if account.is_offline() {
                        store.owner(client, false).is_some()
                    } else {
                        account.eligible(client)
                    }
                })
            {
                return Err(
                    "The launch account preferences have changed. Launch the instance again."
                        .into(),
                );
            }
            store.select(id);
            Ok(true)
        })
        .map(|_| ())
    }

    pub fn accounts_select(&self, id: &str) -> AccountReply {
        self.edit_accounts(|store, _, client| {
            if !id.is_empty() {
                let row = store.find(id).ok_or(UNKNOWN)?;
                if row.is_offline() && store.owner(client, false).is_none() {
                    return Err(OWNER_REQUIRED.into());
                }
            }
            if store.active_id() == id {
                return Ok(false);
            }
            store.select(id);
            Ok(true)
        })
    }

    pub fn accounts_move(&self, id: &str, target: &str) -> AccountReply {
        self.edit_accounts(|store, _, _| {
            if id.len() != 32 || target.len() != 32 {
                return Err("Specify two saved account IDs".into());
            }
            let from = store.index(id).ok_or(UNKNOWN)?;
            let to = store.index(target).ok_or(UNKNOWN)?;
            if from == to {
                return Ok(false);
            }
            let row = store.accounts.remove(from);
            store.accounts.insert(to, row);
            Ok(true)
        })
    }

    pub fn accounts_remove(&self, id: &str) -> AccountReply {
        self.edit_accounts(|store, state, _| {
            let id = account_id(id)?;
            let index = store.index(id).ok_or(UNKNOWN)?;
            if state.busy(id) || self.account_in_use(id) {
                return Err("Wait for the account operation or game to finish before removing this account.".into());
            }
            store.accounts.remove(index);
            Ok(true)
        })
    }
}

impl State {
    fn publish(&mut self, updated: Store) {
        if self.store.active_id() != updated.active_id() {
            self.default_revision = self.default_revision.wrapping_add(1);
        }
        self.store = updated;
    }

    fn busy(&self, id: &str) -> bool {
        self.refreshes.contains_key(id) || self.changes.contains(id)
    }

    fn snapshot(&mut self, client: &str) -> AccountSnapshot {
        self.sequence += 1;
        let configured = !client.trim().is_empty();
        let offline_eligible = self.store.owner(client, false).is_some();
        let mut budget = 16 * 1024 * 1024;
        let accounts = self
            .store
            .accounts
            .iter()
            .map(|account| {
                let id = account.id();
                let refreshing = self.refreshes.contains_key(&id);
                let mut summary = ProfileSummary {
                    id,
                    name: account.profile.name.clone(),
                    owns_minecraft: account.owns(),
                    status: Some(account.status(client, refreshing).to_owned()),
                    offline: account.is_offline(),
                    launch_eligible: if account.is_offline() {
                        offline_eligible
                    } else {
                        account.eligible(client)
                    },
                    ..ProfileSummary::default()
                };
                account.appearance(&mut summary, &mut budget);
                summary
            })
            .collect();
        AccountSnapshot {
            sequence: self.sequence,
            configured,
            accounts,
            active_id: self.store.active_id(),
            login: self.login.as_ref().map(login::Login::snapshot),
            provider: if configured && client == crate::MSA_CLIENT_ID {
                option_env!("SHEEP_MSA_APP_NAME")
            } else {
                None
            },
        }
    }
}

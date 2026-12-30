use super::auth::{Failure, Flow};
use super::store::Account;
use super::{AccountReply, RefreshRequest};
use super::{SIGN_IN_AGAIN, UNAVAILABLE, UNKNOWN, account_id, request_id};
use crate::{Engine, launch::AccountSelection};
use std::collections::HashSet;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

const NOT_PENDING: &str = "This account refresh is no longer pending.";
const CHANGED: &str =
    "The active Minecraft account has changed. Choose the account again and retry.";

#[derive(Default)]
pub(super) struct Refresh {
    work: Mutex<Work>,
    ready: Condvar,
}

#[derive(Default)]
struct Work {
    requests: HashSet<String>,
    shared: bool,
    result: Option<Result<(), String>>,
    agent: Option<ureq::Agent>,
}

impl Work {
    fn cancel(&mut self) {
        if let Some(agent) = self.agent.take() {
            agent.shutdown();
        }
        self.result = Some(Err(Failure::Cancelled.refresh_error().into()));
    }
}

impl Refresh {
    pub(super) fn cancel(&self) {
        self.work.lock().unwrap().cancel();
        self.ready.notify_all();
    }

    pub(super) fn attach(&self, agent: &ureq::Agent) -> Result<(), Failure> {
        let mut work = self.work.lock().unwrap();
        if work.result.is_some() {
            return Err(Failure::Cancelled);
        }
        work.agent = Some(agent.clone());
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn attached(&self) -> bool {
        self.work.lock().unwrap().agent.is_some()
    }

    pub(super) fn join(&self, request: Option<&str>) -> Result<(), String> {
        let mut work = self.work.lock().unwrap();
        if let Some(id) = request {
            if !work.requests.insert(id.into()) {
                return Err("This account refresh is already pending.".into());
            }
        } else {
            work.shared = true;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn wait(&self, request: Option<&str>) -> Result<(), String> {
        self.wait_until(request, &|| false)
    }

    pub(super) fn wait_until(
        &self,
        request: Option<&str>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        loop {
            if cancelled() {
                return Err(Failure::Cancelled.refresh_error().into());
            }
            let work = self.work.lock().unwrap();
            if request.is_some_and(|id| !work.requests.contains(id)) {
                return Err(Failure::Cancelled.refresh_error().into());
            }
            if let Some(result) = &work.result {
                return result.clone();
            }
            drop(
                self.ready
                    .wait_timeout(work, Duration::from_millis(100))
                    .unwrap(),
            );
        }
    }
}

impl Engine {
    pub fn accounts_refresh(&self, params: RefreshRequest) -> AccountReply {
        self.start_refresh(params, None)
    }

    pub(super) fn start_refresh(
        &self,
        params: RefreshRequest,
        reservation: Option<&super::Reservation>,
    ) -> AccountReply {
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = &self.qa_recovery {
            return fixture.refresh(&params, || self.claim_account_request(reservation));
        }
        let id = account_id(&params.account_id)?;
        let request = request_id(&params.refresh_id, "refresh")?;
        self.refresh_reserved(id, Some(request), reservation)?;
        self.account_snapshot()
    }

    pub fn accounts_cancel_refresh(&self, params: RefreshRequest) -> AccountReply {
        let request = super::Request::refresh(&params)?;
        if self.remove_queued(&request) {
            return self.account_snapshot();
        }
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = &self.qa_recovery {
            return fixture.cancel_refresh(&params);
        }
        let id = account_id(&params.account_id)?;
        let request = request_id(&params.refresh_id, "refresh")?;
        let client = self.client_id()?;
        let mut state = self.account_state()?;
        let refresh = state.refreshes.get(id).ok_or(NOT_PENDING)?.clone();
        let mut work = refresh.work.lock().unwrap();
        if !work.requests.remove(request) {
            return Err(NOT_PENDING.into());
        }
        if work.requests.is_empty() && !work.shared {
            state.refreshes.remove(id);
            work.cancel();
        }
        refresh.ready.notify_all();
        Ok(state.snapshot(&client))
    }

    pub(super) fn refresh_account(&self, id: &str, request: Option<&str>) -> Result<(), String> {
        self.refresh_reserved(id, request, None)
    }

    fn refresh_reserved(
        &self,
        id: &str,
        request: Option<&str>,
        reservation: Option<&super::Reservation>,
    ) -> Result<(), String> {
        if self.stopping() {
            return Err(Failure::Cancelled.refresh_error().into());
        }
        let client = self.client_id()?;
        let mut state = self.account_state()?;
        self.claim_account_request(reservation)?;
        let pending = self.begin_refresh(&mut state, client, id, request, false)?;
        drop(state);
        if let Some(refresh) = pending {
            refresh.wait_until(request, &|| self.stopping())?;
        }
        Ok(())
    }

    fn begin_refresh(
        &self,
        state: &mut super::State,
        client: String,
        id: &str,
        request: Option<&str>,
        launch: bool,
    ) -> Result<Option<Arc<Refresh>>, String> {
        let row = state.store.find(id).ok_or(UNKNOWN)?;
        if client.trim().is_empty() {
            return Err(UNAVAILABLE.into());
        }
        if row.is_offline() {
            return Err("Offline profiles cannot be refreshed.".into());
        }
        if let Some(refresh) = state.refreshes.get(id).cloned() {
            refresh.join(request)?;
            return Ok(Some(refresh));
        }
        let in_use = if request.is_some() {
            self.account_in_use(id)
        } else {
            self.account_game_in_use(id)
        };
        if in_use {
            if launch && row.failure.is_none() && row.current_token() {
                return Ok(None);
            }
            return Err(
                "Close the games using this Microsoft account before refreshing it.".into(),
            );
        }
        if matches!(row.status(&client, false), "Expired" | "Sign In Required") {
            return Err(SIGN_IN_AGAIN.into());
        }
        if state.changes.contains(id) {
            return Err("Wait for the game or skin change to finish.".into());
        }
        let previous = row.msa.refresh_token.clone();
        let refresh = Arc::new(Refresh::default());
        refresh.join(request)?;
        state.refreshes.insert(id.into(), refresh.clone());
        let engine = self.clone();
        let worker = refresh.clone();
        let account = id.to_owned();
        let result = std::thread::Builder::new()
            .spawn(move || engine.do_refresh(&account, &client, &previous, &worker));
        if result.is_err() {
            state.refreshes.remove(id);
            return Err(Failure::Invalid.refresh_error().into());
        }
        Ok(Some(refresh))
    }

    fn do_refresh(&self, id: &str, client: &str, previous: &str, refresh: &Arc<Refresh>) {
        let alive = || {
            !self.stopping()
                && self.account_state().is_ok_and(|state| {
                    state
                        .refreshes
                        .get(id)
                        .is_some_and(|current| Arc::ptr_eq(current, refresh))
                })
        };
        let result = self.http().map_err(|_| Failure::Offline).and_then(|agent| {
            refresh.attach(&agent)?;
            let flow = Flow {
                engine: self,
                agent,
                deadline: Instant::now() + Duration::from_secs(60),
                alive: &alive,
            };
            let account = flow.refresh(client, previous)?;
            if account.id() != id
                || !account.valid()
                || !account.current_token()
                || account.entitlement.is_none()
            {
                return Err(Failure::Invalid);
            }
            Ok(account)
        });
        self.finish_refresh(id, refresh, result);
    }

    pub(super) fn finish_refresh(
        &self,
        id: &str,
        refresh: &Arc<Refresh>,
        result: Result<Account, Failure>,
    ) {
        let mut state = match self.account_state() {
            Ok(state) => state,
            Err(error) => {
                refresh.work.lock().unwrap().result = Some(Err(error));
                refresh.ready.notify_all();
                return;
            }
        };
        if !state
            .refreshes
            .get(id)
            .is_some_and(|current| Arc::ptr_eq(current, refresh))
        {
            return;
        }
        state.refreshes.remove(id);
        let mut work = refresh.work.lock().unwrap();
        work.agent = None;
        let Some(index) = state.store.index(id) else {
            work.result = Some(Err(UNKNOWN.into()));
            refresh.ready.notify_all();
            return;
        };
        work.result = Some(match result {
            Ok(mut updated) => {
                let mut next = state.store.clone();
                let row = &mut next.accounts[index];
                updated.active = row.active;
                updated.profile.id.clone_from(&row.profile.id);
                *row = updated;
                match next.save(&self.data) {
                    Ok(()) => {
                        state.publish(next);
                        Ok(())
                    }
                    Err(error) => {
                        let previous = &mut state.store.accounts[index];
                        previous.verified = false;
                        previous.failure = Some(Failure::Invalid);
                        Err(error)
                    }
                }
            }
            Err(Failure::Expired) => {
                let row = &mut state.store.accounts[index];
                row.failure = Some(Failure::Expired);
                row.verified = false;
                row.msa.token.clear();
                row.msa.refresh_token.clear();
                state.store.save(&self.data).and(Err(SIGN_IN_AGAIN.into()))
            }
            Err(error) => {
                state.store.accounts[index].failure = Some(error);
                Err(error.refresh_error().into())
            }
        });
        refresh.ready.notify_all();
    }
}

pub(crate) struct LaunchAccount {
    pub id: String,
    pub name: String,
    pub access_token: String,
    pub user_type: &'static str,
    pub client_id: String,
    pub xuid: String,
    pub offline: bool,
    pub network_offline: bool,
}

pub(crate) struct LaunchAuthError {
    pub message: String,
    pub recovery: Option<crate::AccountRecovery>,
}

impl From<String> for LaunchAuthError {
    fn from(message: String) -> Self {
        Self {
            message,
            recovery: None,
        }
    }
}

impl LaunchAuthError {
    fn recovery(message: &str, id: Option<&str>) -> Self {
        Self {
            message: message.to_owned(),
            recovery: Some(match id {
                Some(id) => crate::AccountRecovery::Reauthenticate {
                    account_id: id.to_owned(),
                },
                None => crate::AccountRecovery::SignIn,
            }),
        }
    }
}

impl Engine {
    #[cfg(test)]
    pub(super) fn launch_account(
        &self,
        selection: AccountSelection<'_>,
        offline: bool,
        cancelled: &dyn Fn() -> bool,
        on_refresh: &dyn Fn(),
    ) -> Result<LaunchAccount, LaunchAuthError> {
        self.authenticate_launch(
            selection,
            offline,
            &AtomicBool::new(false),
            cancelled,
            on_refresh,
        )
    }

    pub(crate) fn authenticate_launch(
        &self,
        selection: AccountSelection<'_>,
        offline: bool,
        authenticated: &AtomicBool,
        cancelled: &dyn Fn() -> bool,
        on_refresh: &dyn Fn(),
    ) -> Result<LaunchAccount, LaunchAuthError> {
        let client = self.client_id()?;
        if cancelled() {
            return Err("Aborted".to_owned().into());
        }
        let mut state = self.account_state()?;
        let (selected, inherited) = match selection {
            AccountSelection::Inherited(id, revision) => (id.to_ascii_lowercase(), Some(revision)),
            AccountSelection::Pinned(id) => (id.to_ascii_lowercase(), None),
        };
        let changed = |state: &super::State| {
            inherited.is_some_and(|revision| {
                revision != state.default_revision || selected != state.store.active_id()
            })
        };
        if changed(&state) {
            return Err(CHANGED.to_owned().into());
        }
        let row = state.store.find(&selected);
        let owner = row.and_then(|row| {
            if row.is_offline() {
                state.store.owner(&client, true)
            } else {
                Some(row)
            }
        });
        if client.trim().is_empty() {
            return Err(UNAVAILABLE.to_owned().into());
        }
        let target = owner.ok_or_else(|| {
            LaunchAuthError::recovery(
                "Sign in with a Microsoft account that owns Minecraft: Java Edition to launch.",
                None,
            )
        })?;
        let owner = target.id();
        let offline_player = offline || row.is_some_and(Account::is_offline);
        let cached_offline =
            offline && matches!(target.failure, Some(Failure::Offline | Failure::Timeout));
        let mut needs_refresh = state.refreshes.contains_key(&owner)
            || (!cached_offline
                && (target.failure.is_some()
                    || !target.verified
                    || (!offline && target.should_refresh())));
        let stale = || {
            cancelled()
                || (inherited.is_some() && self.account_state().is_ok_and(|state| changed(&state)))
        };
        let result = loop {
            if !needs_refresh {
                break Ok(());
            }
            let request = self
                .claim_account_request(None)
                .and_then(|()| self.begin_refresh(&mut state, client.clone(), &owner, None, true));
            let refresh = match request {
                Ok(Some(refresh)) => refresh,
                Ok(None) => break Ok(()),
                Err(error) => break Err(error),
            };
            drop(state);
            on_refresh();
            let status = refresh.wait_until(None, &stale);
            if cancelled() {
                return Err("Aborted".to_owned().into());
            }
            state = self.account_state()?;
            if changed(&state) {
                return Err(CHANGED.to_owned().into());
            }
            if status.is_err() {
                break status;
            }
            needs_refresh = state.refreshes.contains_key(&owner);
        };
        let current_client = self.client_id()?;
        if current_client != client {
            return Err(LaunchAuthError::recovery(
                "The Microsoft account needs to be signed in again before launching Minecraft.",
                Some(&owner),
            ));
        }
        let account = state.store.find(&selected).ok_or_else(|| {
            LaunchAuthError::recovery("The selected Minecraft profile is unavailable.", None)
        })?;
        let target = state.store.find(&owner).ok_or_else(|| {
            LaunchAuthError::recovery("The Microsoft account is unavailable.", None)
        })?;
        #[cfg(feature = "qa-fixtures")]
        if let Some(reason) = target.failure {
            self.log(match reason {
                Failure::Offline => "Launch phase: account-network",
                Failure::Timeout => "Launch phase: account-timeout",
                Failure::Expired | Failure::Disabled => "Launch phase: account-signin",
                _ => "Launch phase: account-refresh",
            });
        }
        if matches!(
            target.status(&client, false),
            "Expired" | "Sign In Required"
        ) {
            return Err(LaunchAuthError::recovery(
                "The Microsoft account needs to be signed in again before launching Minecraft.",
                Some(&owner),
            ));
        }
        let cached = offline_player
            && matches!(target.failure, Some(Failure::Offline | Failure::Timeout))
            && target.owns();
        if !cached {
            if matches!(target.failure, Some(Failure::Offline | Failure::Timeout)) {
                return Err(
                    "Couldn't reach the account servers. Check your connection and try again."
                        .to_owned()
                        .into(),
                );
            }
            if target.failure.is_some() {
                return Err(
                    "Couldn't verify the Microsoft account. Retry the account refresh."
                        .to_owned()
                        .into(),
                );
            }
            result?;
        }
        if !target.owns() {
            return Err(LaunchAuthError::recovery(
                "Sign in with a Microsoft account that owns Minecraft: Java Edition to launch.",
                None,
            ));
        }
        if !offline_player && !target.current_token() {
            return Err(LaunchAuthError::recovery(
                "The Microsoft account returned an invalid Minecraft session. Sign in again and retry.",
                Some(&owner),
            ));
        }
        authenticated.store(true, Ordering::Release);
        Ok(LaunchAccount {
            id: selected,
            name: account.profile.name.clone(),
            user_type: if account.is_offline() {
                "offline"
            } else {
                "msa"
            },
            access_token: if offline_player {
                "0".into()
            } else {
                target.ygg.token.clone()
            },
            client_id: if offline_player {
                String::new()
            } else {
                client
            },
            xuid: if offline_player {
                String::new()
            } else {
                target.xsts.extra["xid"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            },
            offline: offline_player,
            network_offline: offline || cached,
        })
    }
}

use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{
    AccountSnapshot, Engine, LaunchReceipt, LaunchRequest, ProfileSummary, Reply,
    accounts::{LoginRequest, ProfileName, ProfileResponse, RefreshRequest, SignInMethod},
};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

const INVALID: &str = "Invalid synthetic account recovery fixture.";
const DEFAULT: &str = "qa-default";
const SECONDARY: &str = "qa-secondary";

#[derive(Copy, Clone, Eq, PartialEq)]
enum Action {
    Empty,
    SignIn,
    Reauthenticate,
    Refresh,
    Profile,
}

pub(crate) struct Recovery {
    root: PathBuf,
    tag: String,
    action: Action,
    state: Mutex<State>,
    released: Condvar,
}

#[derive(Default)]
struct State {
    sequence: u64,
    seen: HashSet<String>,
    login: Value,
    attempt: usize,
    available: bool,
    created: bool,
    cancelled_profile: bool,
    refresh: usize,
    held: Option<String>,
    status: Option<&'static str>,
}

fn private_marker(path: &Path) -> bool {
    path.linked_snapshot()
        .is_ok_and(|meta| meta.is_file() && meta.nlink() == 1)
}

fn profile(id: &str, name: &str, status: &str) -> ProfileSummary {
    ProfileSummary {
        id: id.into(),
        name: name.into(),
        owns_minecraft: true,
        status: Some(status.into()),
        launch_eligible: status != "Expired",
        ..ProfileSummary::default()
    }
}

fn identifier(id: &str) -> Result<&str, String> {
    if id.trim().is_empty() || id.encode_utf16().count() > 128 {
        return Err(INVALID.into());
    }
    Ok(id)
}

impl Recovery {
    pub(crate) fn open(data: &Path, home: &Path) -> Result<Option<Self>, String> {
        let Some(action) = std::env::var_os("QA_RECOVERY") else {
            return Ok(None);
        };
        let tag = std::env::var("QA_TAG").map_err(|_| INVALID)?;
        if std::env::var_os("HOME").as_deref() != Some(home.as_os_str()) {
            return Err(INVALID.into());
        }
        Self::fixture(data, home, action.to_str().ok_or(INVALID)?, &tag).map(Some)
    }

    fn fixture(data: &Path, home: &Path, action: &str, tag: &str) -> Result<Self, String> {
        let action = match action {
            "empty" => Action::Empty,
            "signIn" => Action::SignIn,
            "reauthenticate" => Action::Reauthenticate,
            "refresh" => Action::Refresh,
            "profile" => Action::Profile,
            _ => return Err(INVALID.into()),
        };
        let root = home.join("SheepQA");
        if !home.is_absolute()
            || data != root.join("sheep")
            || !tag.strip_prefix("copy-check-").is_some_and(|suffix| {
                suffix.len() == 32
                    && suffix
                        .bytes()
                        .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            })
        {
            return Err(INVALID.into());
        }
        let fixture = Self {
            root,
            tag: tag.to_owned(),
            action,
            state: Mutex::new(State::default()),
            released: Condvar::new(),
        };
        fixture.verify()?;
        Ok(fixture)
    }

    fn source(&self) -> PathBuf {
        self.root.join("sheep/instances/WoolSource")
    }

    fn verify(&self) -> Result<(), String> {
        let source = self.source();
        if source.canonicalize().ok().as_ref() != Some(&source)
            || !private_marker(&self.root.join(".guest-only"))
            || !private_marker(&source.join(&self.tag))
        {
            return Err(INVALID.into());
        }
        Ok(())
    }

    fn marker(&self, name: &str) -> Result<(), String> {
        self.verify()?;
        fs::create_dir(self.source().join(format!("{name}-{}", self.tag)))
            .map_err(|_| INVALID.into())
    }

    fn snapshot(&self, state: &mut State) -> Reply<AccountSnapshot> {
        state.sequence += 1;
        let (accounts, active) = match self.action {
            Action::Profile if state.created => {
                (vec![profile("qa-new", "WoolNew", "Signed In")], "qa-new")
            }
            Action::Empty | Action::Profile => (Vec::new(), ""),
            Action::Refresh => (
                vec![
                    profile(DEFAULT, "WoolDefault", "Signed In"),
                    profile(
                        SECONDARY,
                        "WoolSecondary",
                        state.status.unwrap_or("Signed In"),
                    ),
                ],
                DEFAULT,
            ),
            Action::SignIn | Action::Reauthenticate => {
                (vec![profile(DEFAULT, "WoolDefault", "Signed In")], DEFAULT)
            }
        };
        Ok(AccountSnapshot {
            sequence: state.sequence,
            configured: true,
            accounts,
            active_id: active.to_owned(),
            provider: None,
            login: serde_json::from_value(state.login.clone()).map_err(|_| INVALID)?,
        })
    }

    pub(crate) fn stop(&self) {
        let mut state = self.state.lock().unwrap();
        state.login = Value::Null;
        state.held = None;
        self.released.notify_all();
    }

    pub(crate) fn accounts(&self) -> Reply<AccountSnapshot> {
        self.verify()?;
        self.snapshot(&mut self.state.lock().unwrap())
    }

    pub(crate) fn launch(&self, engine: &Engine, params: &LaunchRequest) -> Reply<LaunchReceipt> {
        self.verify()?;
        if params.instance_id != "WoolSource"
            || !matches!(self.action, Action::SignIn | Action::Reauthenticate)
        {
            return Err(INVALID.into());
        }
        let id = &params.launch_id;
        if id.trim().is_empty() || id.encode_utf16().count() > 128 {
            return Err(INVALID.into());
        }
        let recovery = match self.action {
            Action::SignIn => crate::AccountRecovery::SignIn,
            Action::Reauthenticate if params.account_id.as_deref() == Some(DEFAULT) => {
                crate::AccountRecovery::Reauthenticate {
                    account_id: DEFAULT.into(),
                }
            }
            _ => return Err(INVALID.into()),
        };
        engine.launch_event(
            id,
            crate::LaunchState::Exited {
                exit_code: Some(1),
                quit_after_game_stop: false,
                error: Some("Synthetic launch account failure".into()),
                account_recovery: Some(recovery),
                download_failures: Vec::new(),
            },
        );
        Ok(LaunchReceipt {
            launch_id: id.clone(),
            account_default_changed: false,
        })
    }

    pub(crate) fn login(
        &self,
        params: &LoginRequest,
        claim: impl FnOnce() -> Result<(), String>,
    ) -> Reply<AccountSnapshot> {
        self.verify()?;
        let id = identifier(&params.login_id)?;
        let mut state = self.state.lock().unwrap();
        claim()?;
        let attempt = state.attempt + 1;
        let flow = if self.action == Action::Reauthenticate && attempt == 3 {
            SignInMethod::Browser
        } else {
            SignInMethod::Device
        };
        let target = match self.action {
            Action::Reauthenticate => params.account_id.as_deref() == Some(DEFAULT),
            Action::Refresh => {
                params.account_id.as_deref() == Some(SECONDARY)
                    && state.refresh == 6
                    && state.held.is_none()
            }
            _ => params.account_id.is_none(),
        };
        if !target
            || params.method != flow
            || matches!(state.login["state"].as_str(), Some("pending" | "profile"))
            || !state.seen.insert(id.to_owned())
        {
            return Err(INVALID.into());
        }
        state.attempt = attempt;
        state.login = match (self.action, attempt) {
            (Action::Profile, 1 | 2) => {
                json!({"id":id,"state":"profile","status":"Choose Minecraft name"})
            }
            (Action::Refresh, 1) => {
                json!({"id":id,"state":"failed","status":"Synthetic sign-in failure"})
            }
            (Action::Reauthenticate, 1) => {
                json!({"id":id,"state":"failed","status":"Synthetic failure"})
            }
            (Action::Reauthenticate, 3) => {
                json!({"id":id,"state":"pending","status":"Synthetic browser challenge"})
            }
            (Action::Refresh, 3) if state.login.is_null() => {
                self.marker("recovered")?;
                state.status = Some("Signed In");
                json!({"id":id,"state":"success","status":"Signed in"})
            }
            (Action::Refresh, 2)
            | (Action::Reauthenticate, 2 | 4)
            | (Action::Empty | Action::SignIn, 1) => {
                json!({"id":id,"state":"pending","status":"Synthetic challenge","url":"https://www.microsoft.com/link","userCode":"QA-ONLY","expiresIn":180})
            }
            _ => return Err(INVALID.into()),
        };
        self.snapshot(&mut state)
    }

    pub(crate) fn cancel(&self, id: &str) -> Reply<AccountSnapshot> {
        self.verify()?;
        let mut state = self.state.lock().unwrap();
        let id = identifier(id)?;
        if state.login["id"] != id
            || !matches!(state.login["state"].as_str(), Some("pending" | "profile"))
        {
            return Err(INVALID.into());
        }
        state.login = Value::Null;
        match self.action {
            Action::Profile => {
                self.marker("profile-cancelled")?;
                state.cancelled_profile = true;
                state.available = false;
            }
            Action::Refresh if state.attempt == 2 => {}
            Action::Reauthenticate if state.attempt < 4 => {}
            Action::Empty | Action::SignIn | Action::Reauthenticate => {
                self.marker("cancelled")?;
                state.login =
                    json!({"id":id,"state":"failed","status":"Microsoft sign-in was cancelled."});
            }
            _ => return Err(INVALID.into()),
        }
        self.snapshot(&mut state)
    }

    pub(crate) fn name(&self, params: &ProfileName, create: bool) -> Reply<ProfileResponse> {
        self.verify()?;
        let mut state = self.state.lock().unwrap();
        let id = identifier(&params.login_id)?;
        if self.action != Action::Profile
            || state.login["state"] != "profile"
            || state.login["id"] != id
        {
            return Err(INVALID.into());
        }
        let name = params.name.as_str();
        if !create {
            let status = match name {
                "WoolTaken" => "DUPLICATE",
                "WoolDenied" => "NOT_ALLOWED",
                "WoolNew" => "AVAILABLE",
                _ => return Err(INVALID.into()),
            };
            state.available = status == "AVAILABLE";
            return Ok(ProfileResponse::Availability(status.into()));
        }
        if !state.cancelled_profile
            || !state.available
            || name != "WoolNew"
            || !self
                .source()
                .join(format!("profile-cancelled-{}", self.tag))
                .is_dir()
        {
            return Err(INVALID.into());
        }
        self.marker("profile-created")?;
        state.created = true;
        state.login = json!({"id":id,"state":"success","status":"Signed in"});
        self.snapshot(&mut state)
            .map(Box::new)
            .map(ProfileResponse::Created)
    }

    fn refresh_id<'a>(&self, params: &'a RefreshRequest) -> Result<&'a str, String> {
        self.verify()?;
        if self.action != Action::Refresh || params.account_id.as_str() != SECONDARY {
            return Err(INVALID.into());
        }
        identifier(&params.refresh_id)
    }

    pub(crate) fn refresh(
        &self,
        params: &RefreshRequest,
        claim: impl FnOnce() -> Result<(), String>,
    ) -> Reply<AccountSnapshot> {
        let id = self.refresh_id(params)?;
        let mut state = self.state.lock().unwrap();
        claim()?;
        if state.held.is_some() || !state.seen.insert(id.into()) || state.refresh >= 6 {
            return Err(INVALID.into());
        }
        state.refresh += 1;
        if state.refresh == 1 {
            state.held = Some(id.into());
            let (mut state, timeout) = self
                .released
                .wait_timeout_while(state, Duration::from_secs(30), |state| state.held.is_some())
                .unwrap();
            if timeout.timed_out() {
                state.held = None;
                return Err(INVALID.into());
            }
            return Err("Account refresh cancelled.".into());
        }
        let status = [
            "Offline",
            "Timed Out",
            "Refresh Failed",
            "Signed In",
            "Expired",
        ][state.refresh - 2];
        state.status = Some(status);
        if status != "Signed In" {
            return Err("Synthetic refresh failure".into());
        }
        self.snapshot(&mut state)
    }

    pub(crate) fn cancel_refresh(&self, params: &RefreshRequest) -> Reply<AccountSnapshot> {
        let id = self.refresh_id(params)?;
        let mut state = self.state.lock().unwrap();
        if state.held.as_deref() != Some(id) {
            return Err(INVALID.into());
        }
        state.held = None;
        self.released.notify_all();
        self.snapshot(&mut state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Instant;
    const TAG: &str = "copy-check-0123456789abcdef0123456789abcdef";

    fn engine(
        action: &str,
    ) -> (
        tempfile::TempDir,
        Engine,
        async_channel::Receiver<crate::Event>,
    ) {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().canonicalize().unwrap();
        let data = home.join("SheepQA/sheep");
        let source = data.join("instances/WoolSource");
        fs::create_dir_all(&source).unwrap();
        fs::write(home.join("SheepQA/.guest-only"), b"").unwrap();
        fs::write(source.join(TAG), b"").unwrap();
        let (mut engine, events) = Engine::open(data, home).unwrap();
        Arc::get_mut(&mut engine.state).unwrap().qa_recovery =
            Some(Recovery::fixture(&engine.data, &engine.home, action, TAG).unwrap());
        (folder, engine, events)
    }

    #[test]
    fn rejects_unsafe_roots_and_untagged_instances() {
        let (_folder, engine, _) = engine("empty");
        let source = engine.data.join("instances/WoolSource");
        assert!(Recovery::fixture(&engine.data, &engine.home, "unknown", TAG).is_err());
        assert!(Recovery::fixture(&engine.data, &engine.home, "profile", "../test").is_err());
        assert!(Recovery::fixture(&source, &engine.home, "profile", TAG).is_err());
        fs::remove_file(source.join(TAG)).unwrap();
        assert!(engine.account_snapshot().is_err());
        assert!(engine.accounts_add_offline("Fixture").is_err());
        assert!(!engine.data.join("accounts.json").exists());
    }

    #[test]
    fn synthetic_launch_recovery_and_cancellation() {
        let (_folder, engine, events) = engine("reauthenticate");
        assert!(
            engine
                .launch_start(LaunchRequest::new("test", "Wrong"))
                .is_err()
        );
        let mut params = LaunchRequest::new("test", "WoolSource");
        params.account_id = Some(DEFAULT.into());
        assert_eq!(engine.launch_start(params).unwrap().launch_id, "test");
        let crate::Event::Launch(event) = events.try_recv().unwrap() else {
            panic!("Expected launch recovery")
        };
        assert!(
            matches!(event.state, crate::LaunchState::Exited{account_recovery:Some(crate::AccountRecovery::Reauthenticate{account_id}),..} if account_id==DEFAULT)
        );
        for (id, flow, state) in [
            ("one", SignInMethod::Device, "failed"),
            ("two", SignInMethod::Device, "pending"),
            ("three", SignInMethod::Browser, "pending"),
            ("four", SignInMethod::Device, "pending"),
        ] {
            let login = engine
                .queue_login(LoginRequest {
                    login_id: id.into(),
                    account_id: Some(DEFAULT.into()),
                    method: flow,
                })
                .unwrap()
                .recv_blocking()
                .unwrap()
                .unwrap();
            assert_eq!(login.login.unwrap().state, state);
            if state == "pending" {
                engine
                    .queue_cancel_login(id)
                    .unwrap()
                    .recv_blocking()
                    .unwrap()
                    .unwrap();
            }
        }
        assert!(
            engine
                .data
                .join(format!("instances/WoolSource/cancelled-{TAG}"))
                .is_dir()
        );
        assert!(!engine.data.join("accounts.json").exists());
    }

    #[test]
    fn name_setup_requires_checked_name_and_cancelled_attempt() {
        let (_folder, engine, _) = engine("profile");
        for id in ["first", "second"] {
            engine
                .accounts_login(LoginRequest {
                    login_id: id.into(),
                    account_id: None,
                    method: SignInMethod::Device,
                })
                .unwrap();
            let params = || ProfileName {
                login_id: id.into(),
                name: "WoolNew".into(),
            };
            assert!(engine.accounts_profile_create(params()).is_err());
            assert_eq!(
                engine.accounts_profile_check(params()).unwrap(),
                "AVAILABLE"
            );
            if id == "first" {
                assert!(engine.accounts_profile_create(params()).is_err());
                engine.accounts_cancel(id.into()).unwrap();
            } else {
                engine.accounts_profile_create(params()).unwrap();
            }
        }
        let first = engine.account_snapshot().unwrap();
        assert_eq!(first.active_id, "qa-new");
        assert!(engine.account_snapshot().unwrap().sequence > first.sequence);
        assert!(!engine.data.join("accounts.json").exists());
    }

    #[test]
    fn cancel_refresh_and_retry_only_the_secondary_profile() {
        let (_folder, engine, _) = engine("refresh");
        let params = RefreshRequest {
            account_id: SECONDARY.into(),
            refresh_id: "first".into(),
        };
        let pending = engine.queue_refresh(params).unwrap();
        let start = Instant::now();
        while engine
            .qa_recovery
            .as_ref()
            .unwrap()
            .state
            .lock()
            .unwrap()
            .held
            .is_none()
        {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::yield_now();
        }
        assert!(
            engine
                .accounts_cancel_refresh(RefreshRequest {
                    account_id: DEFAULT.into(),
                    refresh_id: "first".into()
                })
                .is_err()
        );
        engine
            .queue_cancel_refresh(RefreshRequest {
                account_id: SECONDARY.into(),
                refresh_id: "first".into(),
            })
            .unwrap()
            .recv_blocking()
            .unwrap()
            .unwrap();
        assert_eq!(
            pending.recv_blocking().unwrap().unwrap_err(),
            "Account refresh cancelled."
        );
        for (id, status) in [
            "Offline",
            "Timed Out",
            "Refresh Failed",
            "Signed In",
            "Expired",
        ]
        .iter()
        .enumerate()
        {
            let result = engine.accounts_refresh(RefreshRequest {
                account_id: SECONDARY.into(),
                refresh_id: id.to_string(),
            });
            assert_eq!(result.is_ok(), *status == "Signed In");
            let list = engine.account_snapshot().unwrap();
            assert_eq!(list.active_id, DEFAULT);
            assert_eq!(list.accounts[1].status.as_deref().unwrap(), *status);
        }
        assert!(!engine.data.join("accounts.json").exists());
    }
}

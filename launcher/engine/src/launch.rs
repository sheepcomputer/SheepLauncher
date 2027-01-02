use crate::platform_fs::Snapshot;
use crate::{
    AccountRecovery, Config, DownloadFailure, Engine, LaunchChoice, LaunchResponse, LaunchState,
    LogLevel, QuickPlay, Reply,
    accounts::LaunchAccount,
    metadata::{array, text},
    runtime::{flag, setting},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque, hash_map::Entry},
    fs::File,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

mod diagnostics;
pub(crate) mod dns;
mod extract;
mod linked;
mod logs;
mod options;
pub(crate) use options::supports_demo;
pub(crate) use prepare::{arch as java_arch, requires_windows_x64};
mod player;
mod prepare;
mod process;
#[cfg(windows)]
pub(crate) use process::ProcessGroup;
mod script;

fn java_memory(settings: &Config) -> (u64, u64) {
    let min = setting(settings, "MinMemAlloc")
        .parse::<u64>()
        .unwrap_or(512);
    let max = setting(settings, "MaxMemAlloc")
        .parse::<u64>()
        .unwrap_or(4096);
    (min.min(max), min.max(max))
}

#[derive(Clone, Default)]
pub struct LaunchRequest {
    pub launch_id: String,
    pub instance_id: String,
    pub instance_uuid: Option<String>,
    pub player: Option<LaunchPlayer>,
    pub account_id: Option<String>,
    pub profile_id: Option<String>,
    pub chosen_profile_id: Option<String>,
    pub remember_account: bool,
    pub mode: LaunchMode,
    pub allow_invalid_username: bool,
    pub quick_play: Option<QuickPlay>,
    pub java_path: Option<PathBuf>,
    pub preferred_java_path: Option<PathBuf>,
    pub window_agent: Option<WindowAgent>,
    pub window_size: Option<[u32; 2]>,
    pub tab_selection: Option<PathBuf>,
    pub show_window: bool,
    pub interactive_downloads: bool,
}

impl LaunchRequest {
    pub fn new(launch_id: impl Into<String>, instance_id: impl Into<String>) -> Self {
        Self {
            launch_id: launch_id.into(),
            instance_id: instance_id.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct LaunchPlayer {
    pub environment_id: String,
    pub player_id: String,
}

#[derive(Clone, Default)]
pub enum LaunchMode {
    #[default]
    Online,
    Offline(String),
    Demo(String),
}

#[derive(Clone)]
pub struct WindowAgent {
    pub fullscreen: bool,
    pub path: PathBuf,
    pub window_id: u32,
    pub frontend_pid: u32,
    pub top_inset: f64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LaunchReceipt {
    pub launch_id: String,
    pub account_default_changed: bool,
}

impl LaunchReceipt {
    fn accepted(launch_id: String) -> Self {
        Self {
            launch_id,
            account_default_changed: false,
        }
    }
}

#[derive(Default)]
pub(crate) struct Registry {
    active: Mutex<HashMap<String, Arc<Session>>>,
    queued: Mutex<LaunchQueue>,
    snapshots: Mutex<()>,
    #[cfg(test)]
    queue_pause: Mutex<()>,
    downloads: Mutex<HashMap<String, Arc<Download>>>,
    #[cfg(test)]
    pause: Mutex<()>,
}

#[derive(Default)]
struct LaunchQueue {
    cancels: HashMap<String, Arc<AtomicBool>>,
    environments: HashMap<String, VecDeque<Registration>>,
}

type WriteLine = Box<dyn Fn(&str, LogLevel) + Send + Sync>;

struct LaunchConsole {
    write: WriteLine,
    status: Mutex<Option<String>>,
}

struct Registration {
    console: LaunchConsole,
    params: LaunchRequest,
    cancel: Arc<AtomicBool>,
    reply: async_channel::Sender<Reply<LaunchReceipt>>,
}

impl LaunchQueue {
    fn next(&mut self, environment: &str) -> Option<Registration> {
        let next = self.environments.get_mut(environment)?.pop_front();
        if next.is_none() {
            self.environments.remove(environment);
        }
        next
    }
}

struct Download {
    cancel: AtomicBool,
    message: Mutex<String>,
}

pub struct VersionDownload(Arc<Download>);

#[derive(Debug, PartialEq, Eq)]
pub enum VersionDownloadOutcome {
    Complete,
    Cancelled,
}

type VersionDownloadResult = Result<VersionDownloadOutcome, String>;

impl VersionDownload {
    pub fn cancel(&self) {
        self.0.cancel.store(true, Ordering::Release);
    }

    pub fn message(&self) -> String {
        self.0.message.lock().unwrap().clone()
    }
}

pub(crate) enum AccountSelection<'a> {
    Inherited(&'a str, u64),
    Pinned(&'a str),
}

struct Session {
    console: Option<LaunchConsole>,
    id: String,
    instance: String,
    account: String,
    temporary_offline: bool,
    inherited_revision: Option<u64>,
    player: Option<LaunchPlayer>,
    minimum_mib: AtomicU64,
    server: bool,
    ready: Option<PathBuf>,
    resource_settings: Option<PathBuf>,
    started: OnceLock<Instant>,
    playtime: Mutex<Option<ActivePlaytime>>,
    finished: AtomicBool,
    cancel: Arc<AtomicBool>,
    prompt: Mutex<Option<Prompt>>,
    process_started: AtomicBool,
    closing: AtomicBool,
    authenticated: AtomicBool,
}

struct Reservation<'a> {
    active: &'a Mutex<HashMap<String, Arc<Session>>>,
    id: &'a str,
    disarmed: bool,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if !self.disarmed
            && let Some(session) = self.active.lock().unwrap().remove(self.id)
        {
            session.finished.store(true, Ordering::Release);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PromptKind {
    Download,
    Memory,
    Profiler,
}

struct Prompt {
    id: String,
    kind: PromptKind,
    response: mpsc::Sender<LaunchChoice>,
}

struct ActivePlaytime {
    started: Instant,
    directory_identity: (u64, u64),
    game: GameDirectory,
}

impl ActivePlaytime {
    fn elapsed(&self, path: &Path, config: &Config) -> Option<u64> {
        if setting(config, "uuid") != self.game.uuid
            || crate::library::directory_identity(path).ok() != Some(self.directory_identity)
            || !self.game.matches(path).ok()?
        {
            return None;
        }
        Some(self.started.elapsed().as_secs())
    }
}

#[derive(Clone)]
struct GameDirectory {
    path: PathBuf,
    identity: Option<(u64, u64)>,
    uuid: String,
}

impl std::ops::Deref for GameDirectory {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for GameDirectory {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl GameDirectory {
    fn selected(root: &Path, uuid: String) -> Result<Self, String> {
        let path = crate::library::safe_game(root)?;
        let identity = Self::identity(&path)?;
        Ok(Self {
            path,
            identity,
            uuid,
        })
    }

    fn identity(path: &Path) -> Result<Option<(u64, u64)>, String> {
        match path.linked_snapshot() {
            Ok(info) if info.is_dir() => Ok(Some(crate::library::identity(&info))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            _ => Err("Unknown instance or unsafe game directory.".into()),
        }
    }

    fn create(&mut self) -> Result<(), String> {
        if self.identity.is_none() {
            std::fs::create_dir(&self.path).map_err(|e| e.to_string())?;
            self.identity = Some(crate::library::directory_identity(&self.path)?);
        }
        Ok(())
    }

    fn matches(&self, root: &Path) -> Result<bool, String> {
        Ok(crate::library::safe_game(root)? == self.path
            && Self::identity(&self.path)? == self.identity)
    }

    fn verify(&self, lock: &File, root: &Path, changed: &str) -> Result<Config, String> {
        if !crate::library::matches_path(lock, root) || !self.matches(root)? {
            return Err(changed.into());
        }
        let path = root.join("instance.cfg");
        if !path.symlink_metadata().is_ok_and(|info| info.is_file()) {
            return Err(changed.into());
        }
        let config = crate::read_config(&path)?;
        if setting(&config, "uuid") != self.uuid {
            return Err(changed.into());
        }
        Ok(config)
    }
}

struct Request {
    path: PathBuf,
    game: GameDirectory,
    params: LaunchRequest,
    settings: Config,
    lock: crate::InstanceLock,
}

#[derive(Default)]
struct Outcome {
    code: i32,
    quit_after_game_stop: bool,
    recovery: Option<AccountRecovery>,
    failures: Vec<DownloadFailure>,
}

struct Job {
    engine: Engine,
    session: Arc<Session>,
    path: PathBuf,
    game: GameDirectory,
    params: LaunchRequest,
    settings: Config,
    account: LaunchAccount,
    failures: Vec<DownloadFailure>,
    failure_level: LogLevel,
    exit_code: i32,
    lock: crate::InstanceLock,
}

impl Session {
    fn claims_account(&self, id: &str) -> bool {
        !self.temporary_offline && !id.is_empty() && self.account.eq_ignore_ascii_case(id)
    }

    fn emit(&self, engine: &Engine, state: LaunchState) {
        if let Some(console) = &self.console {
            match &state {
                LaunchState::Log { message, level } => {
                    (console.write)(message, *level);
                    return;
                }
                LaunchState::Progress(progress)
                    if !self.process_started.load(Ordering::Acquire) =>
                {
                    let mut last = console.status.lock().unwrap();
                    let status = &progress.status.message;
                    if last.as_ref() != Some(status) {
                        *last = Some(status.clone());
                        (console.write)(&format!("[Launcher] {status}"), LogLevel::Launcher);
                    }
                }
                _ => {}
            }
        }
        engine.launch_event(&self.id, state);
    }

    fn waiting_for_window(&self, now: Instant) -> bool {
        !self.finished.load(Ordering::Acquire)
            && !self.cancelled()
            && self.started.get().is_none_or(|started| {
                now.saturating_duration_since(*started) < Duration::from_secs(60)
            })
            && self.ready.as_ref().is_some_and(|marker| !marker.is_file())
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
    fn stop(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Registry {
    fn check_memory(&self, requested: u64, replacing: Option<&Session>) -> Reply<()> {
        let active = self.active.lock().unwrap();
        let minimum = active.values().fold(requested, |sum, session| {
            if replacing.is_some_and(|current| current.id == session.id) {
                return sum;
            }
            sum.saturating_add(session.minimum_mib.load(Ordering::Relaxed))
        });
        let total = crate::settings::system_memory();
        if total > 0 && minimum > total {
            return Err(format!(
                "Running and selected games need at least {minimum} MiB of Java memory. This computer has {total} MiB. Reduce the minimum memory or start fewer players."
            ));
        }
        if let Some(session) = replacing {
            session.minimum_mib.store(requested, Ordering::Relaxed);
        }
        Ok(())
    }

    fn update_memory(&self, session: &Session, settings: &Config) -> Reply<()> {
        let minimum = java_memory(settings).0;
        if session.player.is_some() {
            self.check_memory(minimum, Some(session))
        } else {
            session.minimum_mib.store(minimum, Ordering::Relaxed);
            Ok(())
        }
    }
}

impl Engine {
    pub(crate) fn game_process_active(&self) -> bool {
        self.launches
            .active
            .lock()
            .unwrap()
            .values()
            .any(|s| s.process_started.load(Ordering::Acquire))
    }

    pub(crate) fn any_running(&self) -> bool {
        !self.launches.queued.lock().unwrap().cancels.is_empty()
            || !self.launches.active.lock().unwrap().is_empty()
    }
    pub(crate) fn running(&self, id: &str) -> bool {
        self.instance_session(id).is_some()
    }

    pub(crate) fn console_launch(&self, id: &str) -> Option<String> {
        self.instance_session(id).map(|session| session.id.clone())
    }

    fn instance_session(&self, id: &str) -> Option<Arc<Session>> {
        self.launches
            .active
            .lock()
            .unwrap()
            .values()
            .find(|s| s.instance == id && s.player.is_none())
            .cloned()
    }

    pub(crate) fn config_with_playtime(
        &self,
        id: &str,
        path: &Path,
    ) -> Reply<(Config, Option<u64>)> {
        let session = self.instance_session(id);
        let playtime = session.as_ref().map(|s| s.playtime.lock().unwrap());
        let config = crate::library::instance_config(path)?;
        let elapsed = playtime
            .as_deref()
            .and_then(Option::as_ref)
            .and_then(|active| active.elapsed(path, &config));
        Ok((config, elapsed))
    }

    pub(crate) fn account_in_use(&self, id: &str) -> bool {
        self.launches
            .active
            .lock()
            .unwrap()
            .values()
            .any(|s| s.claims_account(id))
    }
    pub(crate) fn account_game_in_use(&self, id: &str) -> bool {
        self.launches
            .active
            .lock()
            .unwrap()
            .values()
            .any(|s| s.claims_account(id) && s.authenticated.load(Ordering::Acquire))
    }
    pub(crate) fn downloading_versions(&self) -> bool {
        !self.launches.downloads.lock().unwrap().is_empty()
    }
    pub(crate) fn stop_launches(&self) {
        for flag in self.launches.queued.lock().unwrap().cancels.values() {
            flag.store(true, Ordering::Release);
        }
        for download in self.launches.downloads.lock().unwrap().values() {
            download.cancel.store(true, Ordering::Release);
        }
        let sessions: Vec<_> = self
            .launches
            .active
            .lock()
            .unwrap()
            .values()
            .cloned()
            .collect();
        for s in &sessions {
            if s.process_started.load(Ordering::Acquire) {
                s.closing.store(true, Ordering::Release);
            } else {
                s.stop();
            }
        }
        let pending = || self.any_running() || self.downloading_versions();
        let start = Instant::now();
        while pending() && start.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(50));
        }
        for s in &sessions {
            if !s.finished.load(Ordering::Acquire) {
                s.stop();
            }
        }
        let start = Instant::now();
        while pending() && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn queue_launch(
        &self,
        params: LaunchRequest,
        write: impl Fn(&str, LogLevel) + Send + Sync + 'static,
    ) -> Reply<async_channel::Receiver<Reply<LaunchReceipt>>> {
        let id = params.launch_id.clone();
        if id.is_empty() || id.encode_utf16().count() > 128 {
            return Err("Invalid launch ID or unknown instance".into());
        }
        let (reply, receiver) = async_channel::bounded(1);
        let environment = params
            .player
            .as_ref()
            .map(|player| player.environment_id.clone());
        let mut request = Registration {
            console: LaunchConsole {
                write: Box::new(write),
                status: Mutex::default(),
            },
            params,
            cancel: Arc::default(),
            reply,
        };
        {
            let mut queued = self.launches.queued.lock().unwrap();
            if self.stopping()
                || queued.cancels.contains_key(&id)
                || self.launches.active.lock().unwrap().contains_key(&id)
            {
                return Err("Launch ID or instance already active".into());
            }
            queued.cancels.insert(id, request.cancel.clone());
            if let Some(environment) = &environment {
                match queued.environments.entry(environment.clone()) {
                    Entry::Occupied(mut entry) => {
                        entry.get_mut().push_back(request);
                        return Ok(receiver);
                    }
                    Entry::Vacant(entry) => {
                        entry.insert(VecDeque::new());
                    }
                }
            }
        }
        let engine = self.clone();
        blocking::unblock(move || {
            loop {
                #[cfg(test)]
                drop(engine.launches.queue_pause.lock().unwrap());
                let id = request.params.launch_id.clone();
                let result = engine.ready().and_then(|()| {
                    engine.launch_start_queued(
                        request.params,
                        request.cancel.clone(),
                        request.console,
                    )
                });
                if result.is_err() {
                    engine.log_at(LogLevel::Error, "Launch rejected");
                }
                let mut queued = engine.launches.queued.lock().unwrap();
                if queued
                    .cancels
                    .get(&id)
                    .is_some_and(|value| Arc::ptr_eq(value, &request.cancel))
                {
                    queued.cancels.remove(&id);
                }
                let next = environment.as_deref().and_then(|env| queued.next(env));
                drop(queued);
                let _ = request.reply.try_send(result);
                let Some(next) = next else { break };
                request = next;
            }
        })
        .detach();
        Ok(receiver)
    }

    fn launch_start_queued(
        &self,
        params: LaunchRequest,
        cancel: Arc<AtomicBool>,
        console: LaunchConsole,
    ) -> Reply<LaunchReceipt> {
        let id = &params.launch_id;
        if cancel.load(Ordering::Acquire) {
            self.launches.queued.lock().unwrap().cancels.remove(id);
            self.launch_event(id, LaunchState::aborted());
            return Ok(LaunchReceipt::accepted(params.launch_id));
        }
        self.start(params, Some(cancel), Some(console))
    }

    pub fn launch_start(&self, params: LaunchRequest) -> Reply<LaunchReceipt> {
        self.start(params, None, None)
    }

    fn launch_settings(&self, path: &Path) -> Reply<Config> {
        let settings = self.effective_settings(path)?;
        crate::runtime::java::validate_args(setting(&settings, "JvmArgs"))?;
        Ok(settings)
    }

    fn lock_launch_source(
        &self,
        id: &str,
        source: &std::path::Path,
        uuid: &str,
    ) -> Result<crate::InstanceLock, String> {
        let lock = self.lock_instance(id)?;
        if self.instance(id)? != source
            || setting(&crate::read_config(&source.join("instance.cfg"))?, "uuid") != uuid
        {
            return Err("The instance associated with this shortcut has changed".into());
        }
        Ok(lock)
    }

    fn start(
        &self,
        mut params: LaunchRequest,
        queued_cancel: Option<Arc<AtomicBool>>,
        console: Option<LaunchConsole>,
    ) -> Reply<LaunchReceipt> {
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = &self.qa_recovery {
            return fixture.launch(self, &params);
        }
        let id = params.launch_id.clone();
        let instance = params.instance_id.clone();
        let source = self
            .instance(&instance)
            .map_err(|_| "Invalid launch ID or unknown instance")?;
        if id.is_empty() || id.encode_utf16().count() > 128 {
            return Err("Invalid launch ID or unknown instance".into());
        }
        let uuid = crate::read_config(&source.join("instance.cfg"))?
            .get("uuid")
            .cloned()
            .unwrap_or_default();
        if params
            .instance_uuid
            .as_ref()
            .is_some_and(|expected| expected != &uuid)
        {
            return Err("The instance associated with this shortcut has changed".into());
        }
        if self.managing_java() {
            return Err("Finish active Java operations and stop instances first".into());
        }
        if self.running(&instance) || self.launches.active.lock().unwrap().contains_key(&id) {
            return Err("Launch ID or instance already active".into());
        }
        let player = params.player.clone();
        let settings = self.launch_settings(&source)?;
        let minimum = match &player {
            Some(player) => {
                self.player_minimum(&source, &uuid, &player.environment_id, &player.player_id)?
            }
            None => java_memory(&settings).0,
        };
        let (account, inherited_revision) = self.launch_options(&source, &settings, &mut params)?;
        let server = matches!(params.quick_play, Some(QuickPlay::Server(_)));
        let resource_settings = params
            .window_agent
            .as_ref()
            .map(|_| self.publish_resource_settings())
            .transpose()?;
        let ready = resource_settings
            .as_ref()
            .filter(|_| player.is_some())
            .map(|policy| {
                policy.with_file_name(format!("policy.ready-{}", uuid::Uuid::new_v4().simple()))
            });
        let session = Arc::new(Session {
            console,
            id: id.clone(),
            instance,
            account,
            temporary_offline: matches!(params.mode, LaunchMode::Offline(_)),
            inherited_revision,
            player,
            minimum_mib: AtomicU64::new(minimum),
            server,
            ready,
            resource_settings,
            started: OnceLock::new(),
            playtime: Mutex::default(),
            finished: AtomicBool::new(false),
            cancel: queued_cancel.clone().unwrap_or_default(),
            prompt: Mutex::new(None),
            process_started: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            authenticated: AtomicBool::new(false),
        });
        let earlier = {
            let mut queued = self.launches.queued.lock().unwrap();
            let mut active = self.launches.active.lock().unwrap();
            if queued_cancel.is_none() && queued.cancels.contains_key(&id) {
                return Err("Launch ID or instance already active".into());
            }
            if active.contains_key(&id) || self.stopping() {
                return Err("Launch ID or instance already active".into());
            }
            let mut earlier = Vec::new();
            for other in active.values() {
                if let Some(player) = &session.player {
                    if session.player == other.player
                        || (server
                            && other.server
                            && !session.account.is_empty()
                            && session.account == other.account
                            && other.player.is_some())
                    {
                        return Err(
                            "This player or account is already active in an environment.".into(),
                        );
                    }
                    if other
                        .player
                        .as_ref()
                        .is_some_and(|other| other.environment_id == player.environment_id)
                        && other.ready.is_some()
                    {
                        earlier.push(other.clone());
                    }
                } else if other.instance == session.instance && other.player.is_none() {
                    return Err("Launch ID or instance already active".into());
                }
            }
            active.insert(id.clone(), session.clone());
            queued.cancels.remove(&id);
            earlier
        };
        let mut reservation = Reservation {
            active: &self.launches.active,
            id: &id,
            disarmed: false,
        };
        let worker = self.begin_staging()?;
        let (path, lock, uuid) = if let Some(player) = &session.player {
            let snapshot = (|| {
                let _snapshot = loop {
                    if session.cancelled() {
                        return Err("Aborted".to_owned());
                    }
                    if let Ok(guard) = self.launches.snapshots.try_lock() {
                        break guard;
                    }
                    std::thread::sleep(Duration::from_millis(25));
                };
                let _lock = self.lock_launch_source(&session.instance, &source, &uuid)?;
                self.player_snapshot(
                    &source,
                    &uuid,
                    &player.environment_id,
                    &player.player_id,
                    &|| session.cancelled(),
                )
            })();
            match snapshot {
                Err(_) if session.cancelled() => {
                    drop(reservation);
                    self.launch_event(&id, LaunchState::aborted());
                    return Ok(LaunchReceipt::accepted(params.launch_id));
                }
                result => result?,
            }
        } else {
            let lock = self.lock_launch_source(&session.instance, &source, &uuid)?;
            (source, lock, uuid)
        };
        let game = GameDirectory::selected(&path, uuid)?;
        options::check_world(self, &game, &params)?;
        let settings = self.launch_settings(&path)?;
        self.launches.update_memory(&session, &settings)?;
        let profiler = setting(&settings, "Profiler");
        if matches!(profiler, "jvisualvm" | "jprofiler") {
            self.profiler_command(profiler, 1).map_err(|error| {
                let name = if profiler == "jvisualvm" {
                    "VisualVM"
                } else {
                    "JProfiler"
                };
                format!("Couldn't start {name}: {error}")
            })?;
        }
        let remember = params.remember_account;
        if remember {
            self.remember_launch_account(&session.account, &|| session.cancelled())?;
        }
        let result = LaunchReceipt {
            launch_id: id.clone(),
            account_default_changed: remember,
        };
        let engine = self.clone();
        let spawn = std::thread::Builder::new()
            .name("sheep-launch".into())
            .spawn(move || {
                let _worker = worker;
                let mut outcome = Outcome {
                    code: -1,
                    ..Outcome::default()
                };
                let result = engine.run_launch(
                    &session,
                    earlier,
                    Request {
                        path,
                        game,
                        params,
                        settings,
                        lock,
                    },
                    &mut outcome,
                );
                let state = if session.cancelled() {
                    engine.log("Launch cancelled");
                    LaunchState::aborted()
                } else {
                    if result.is_err() {
                        engine.log_at(LogLevel::Error, "Launch failed");
                    } else {
                        engine.log("Launch finished");
                    }
                    LaunchState::Exited {
                        exit_code: Some(outcome.code),
                        quit_after_game_stop: outcome.quit_after_game_stop,
                        error: result.err(),
                        account_recovery: outcome.recovery,
                        download_failures: outcome.failures,
                    }
                };
                if let Some(ready) = &session.ready {
                    let _ = std::fs::remove_file(ready);
                }
                session.finished.store(true, Ordering::Release);
                engine.launches.active.lock().unwrap().remove(&session.id);
                engine.launch_event(&session.id, state);
            });
        spawn.map_err(|e| e.to_string())?;
        reservation.disarmed = true;
        Ok(result)
    }

    fn run_launch(
        &self,
        session: &Arc<Session>,
        earlier: Vec<Arc<Session>>,
        request: Request,
        outcome: &mut Outcome,
    ) -> Result<(), String> {
        let Request {
            path,
            game,
            params,
            settings,
            lock,
        } = request;
        #[cfg(test)]
        drop(self.launches.pause.lock().unwrap());
        let mut waiting = false;
        while !session.cancelled()
            && earlier
                .iter()
                .any(|other| other.waiting_for_window(Instant::now()))
        {
            if !waiting {
                session.emit(
                    self,
                    LaunchState::progress("Waiting for the previous player’s window".into(), 0, -1),
                );
                waiting = true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        drop(earlier);
        if session.cancelled() {
            return Err("Aborted".into());
        }
        session.started.get_or_init(Instant::now);
        let demo = matches!(params.mode, LaunchMode::Demo(_));
        let offline = session.temporary_offline;
        self.log("Launch phase: account");
        let mut account = if let LaunchMode::Demo(name) = &params.mode {
            LaunchAccount {
                id: crate::accounts::offline_uuid(name),
                name: name.clone(),
                access_token: "0".into(),
                user_type: "",
                client_id: String::new(),
                xuid: String::new(),
                offline: false,
                network_offline: false,
            }
        } else {
            let profile = match session.inherited_revision {
                Some(revision) => AccountSelection::Inherited(&session.account, revision),
                None => AccountSelection::Pinned(&session.account),
            };
            match self.authenticate_launch(
                profile,
                offline,
                &session.authenticated,
                &|| session.cancelled() || self.stopping(),
                &|| {
                    session.emit(
                        self,
                        LaunchState::progress("Refreshing the Microsoft account".into(), 0, -1),
                    )
                },
            ) {
                Ok(account) => account,
                Err(error) => {
                    outcome.recovery = error.recovery;
                    return Err(error.message);
                }
            }
        };
        if !demo {
            #[cfg(feature = "qa-fixtures")]
            self.log("Launch phase: account-state");
            let (snapshot, revision) = self.launch_account_snapshot()?;
            if session
                .inherited_revision
                .is_some_and(|initial| initial != revision || snapshot.active_id != session.account)
            {
                return Err(
                    "The active Minecraft account has changed. Choose the account again and retry."
                        .into(),
                );
            }
        }
        if let LaunchMode::Offline(name) = &params.mode {
            account.name = name.clone();
            account.offline = true;
        }
        if account.offline {
            account.access_token = "0".into();
        }
        self.log("Launch phase: preparation");
        let mut job = Job {
            engine: self.clone(),
            session: session.clone(),
            path,
            game,
            params,
            settings,
            account,
            failures: Vec::new(),
            failure_level: LogLevel::Error,
            exit_code: -1,
            lock,
        };
        let result = job.execute();
        if let Err(reason) = &result
            && !job.cancelled()
        {
            job.event(LaunchState::Log {
                level: job.failure_level,
                message: job.censor(reason),
            });
        }
        outcome.code = job.exit_code;
        outcome.quit_after_game_stop = flag(&job.settings, "QuitAfterGameStop");
        if !job.failures.is_empty() && !session.cancelled() {
            outcome.failures = std::mem::take(&mut job.failures);
        }
        result.map_err(|e| job.censor(&e))
    }

    pub fn launch_cancel(&self, launch_id: String) -> Reply<()> {
        let queued = self.launches.queued.lock().unwrap();
        if let Some(cancel) = queued.cancels.get(&launch_id) {
            cancel.store(true, Ordering::Release);
            return Ok(());
        }
        let active = self.launches.active.lock().unwrap();
        let session = active.get(&launch_id).ok_or("Unknown launch ID")?;
        session.stop();
        Ok(())
    }

    pub fn launch_respond(&self, response: LaunchResponse) -> Reply<()> {
        let active = self.launches.active.lock().unwrap();
        let session = active.get(&response.launch_id).ok_or("Unknown launch ID")?;
        let mut prompt = session.prompt.lock().unwrap();
        let current = prompt
            .take_if(|p| {
                p.id == response.prompt_id
                    && (p.kind == PromptKind::Profiler
                        || response.choice != LaunchChoice::ContinueWithoutProfiler)
            })
            .ok_or("Invalid prompt or response")?;
        if response.choice == LaunchChoice::Cancel && current.kind != PromptKind::Memory {
            session.stop();
        }
        current
            .response
            .send(response.choice)
            .map_err(|_| "The launch prompt has closed.".into())
    }
}

impl Job {
    fn reload_launch_settings(&mut self) -> Result<(), String> {
        let current = self.current_config()?;
        let settings = Engine::effective_for_profile(
            &current,
            self.engine.effective_global()?,
            &self.engine.local_profile(&self.path),
        );
        crate::runtime::java::validate_args(setting(&settings, "JvmArgs"))?;
        for key in [
            "UseAccountForInstance",
            "InstanceAccountId",
            "JoinServerOnLaunch",
            "JoinServerOnLaunchAddress",
            "JoinWorldOnLaunch",
            "Profiler",
        ] {
            if setting(&self.settings, key) != setting(&settings, key) {
                return Err(
                    "The launch options changed while starting Minecraft. Please try again.".into(),
                );
            }
        }
        self.engine
            .launches
            .update_memory(&self.session, &settings)?;
        self.settings = settings;
        Ok(())
    }

    fn current_config(&self) -> Result<Config, String> {
        self.game.verify(
            &self.lock,
            &self.path,
            "The Minecraft instance changed during launch.",
        )
    }

    fn cancelled(&self) -> bool {
        self.session.cancelled()
    }
    fn event(&self, state: LaunchState) {
        self.session.emit(&self.engine, state);
    }
    fn censor(&self, message: &str) -> String {
        let mut message = message.to_owned();
        if self.account.access_token != "0" && !self.account.access_token.is_empty() {
            let session = format!("token:{}:{}", self.account.access_token, self.account.id);
            message = message.replace(&session, "<SESSION ID>");
        }
        if let Ok(id) = uuid::Uuid::parse_str(&self.account.id) {
            for canonical in [id.to_string(), id.simple().to_string()] {
                message = message
                    .replace(&canonical, "<PROFILE ID>")
                    .replace(&canonical.to_ascii_uppercase(), "<PROFILE ID>");
            }
        }
        for (secret, label) in [
            (&self.account.access_token, "<ACCESS TOKEN>"),
            (&self.account.id, "<PROFILE ID>"),
            (&self.account.xuid, "<XUID>"),
        ] {
            if !secret.is_empty() && secret != "0" {
                message = message.replace(secret, label);
            }
        }
        message
    }
    fn log(&self, level: &str, message: &str) {
        self.event(LaunchState::Log {
            level: level.into(),
            message: self.censor(message),
        });
    }
    fn progress(&self, message: &str, current: i64, total: i64) {
        if !self.session.process_started.load(Ordering::Acquire) {
            self.event(LaunchState::progress(self.censor(message), current, total));
        }
    }
    fn prompt(
        &self,
        kind: PromptKind,
        event: impl FnOnce(String) -> LaunchState,
    ) -> Result<LaunchChoice, String> {
        let (sender, receiver) = mpsc::channel();
        let id = uuid::Uuid::new_v4().to_string();
        *self.session.prompt.lock().unwrap() = Some(Prompt {
            id: id.clone(),
            kind,
            response: sender,
        });
        self.event(event(id));
        while !self.cancelled() {
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(choice) if !self.cancelled() => return Ok(choice),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                _ => break,
            }
        }
        self.session.prompt.lock().unwrap().take();
        Err("Aborted".into())
    }
}
#[cfg(test)]
mod tests;

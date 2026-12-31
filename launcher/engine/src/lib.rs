use crate::platform_fs::{MetadataExt, Snapshot};
use async_channel::{Receiver, Sender};
use std::{
    fs::{self, File},
    io::Write,
    ops::Deref,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

mod accounts;
pub mod platform;
pub use accounts::{
    AccountEdit, AccountSnapshot, CapeSummary, LoginRequest, ProfileName, ProfileSummary,
    RefreshRequest, SignInMethod, SignInProgress, SkinChange, SkinUpload,
};
mod archive;
pub use archive::{
    ArchivePreview, ExportFormat, ExportRequest, ExportSelection, ImportRequest, ImportSource,
    PackwizReview, direct_archive_url,
};
mod command;
pub mod content;
pub use content::{
    LogEntry, LogFolders, LogListing, LogSelection, LogSnapshot, LogSource, ResourceTargets,
    SavedServer, ServerEdit, ServerList, ServerMove, ServerPolicy, ServerStatus,
    ServerStatusUpdate, TargetInstance,
};
pub mod downloads;
pub mod environments;
mod events;
pub use events::*;
mod ftb_app;
pub use ftb_app::{FtbAppCatalog, FtbAppInstance};
mod icons;
pub use icons::IconCatalog;
mod launch;
pub use launch::{
    LaunchMode, LaunchPlayer, LaunchReceipt, LaunchRequest, VersionDownload,
    VersionDownloadOutcome, WindowAgent,
};
mod library;
pub use library::{
    CopyMode, CopyPart, CopyRequest, CreationOutcome, CreationRoot, CreationRoots,
    CreationSettings, CustomIcon, DeleteConfirmation, GroupChange, InstalledInstance, Instance,
    InstanceDetails, InstanceNotes, Library, MemoryLimits, ModSummary, QuickPlay, Removal,
    RenameInstance,
};
mod metadata;
pub use metadata::{
    ComponentCatalog, CreationCatalog, Loader, LoaderQuery, Release, matches_version_filter,
};
mod nbt;
#[cfg(test)]
mod network_tests;
mod order;
mod packs;
mod platform_fs;
pub use packs::{
    CreateRequest, CreateSource, ManagedPackCatalog, ManagedPackRelease, ManagedPackSnapshot,
    ModrinthProjectType, PackAction, PackApplyRequest, PackCatalog, PackCatalogRequest,
    PackFilters, PackOption, PackOptions, PackPreview, PackPreviewRequest, PackProject, PackPrompt,
    PackPromptItem, PackPromptKind, PackQuery, PackResponse, PackUpdateRequest, PackVersion,
    PackVersionsRequest,
};
#[cfg(feature = "qa-fixtures")]
mod qa_recovery;
mod retry;
mod runtime;
pub use runtime::{
    JavaBuild, JavaBuildRequest, JavaCatalog, JavaCatalogRequest, JavaDownload,
    JavaDownloadRequest, JavaDownloadResult, JavaInstallation, JavaProvider, JavaRuntimes,
    JavaSelection, JavaTest, JavaTestResult,
};
mod settings;
pub use settings::{
    GlobalSettings, InstanceCapabilities, InstanceSettings, ProfileChoice, Profiler,
    ProfilerOptions, ProfilerPath, SettingsValues,
};
mod proxy;
mod shortcuts;
#[cfg(all(test, feature = "qa-fixtures"))]
mod shutdown_tests;
pub use shortcuts::{
    ShortcutDestination, ShortcutOptions, ShortcutRequest, ShortcutTarget, ShortcutWorld,
};
mod skins;
pub use skins::{
    LocalSkin, SkinDelete, SkinDownload, SkinExport, SkinModel, SkinPage, SkinRename, SkinSelection,
};
mod storage;
#[cfg(target_os = "macos")]
mod system_proxy;
pub mod upload;
mod versions;
pub mod zip_entry;
pub use storage::{Config, game_root, read_config, safe_name, write_atomic, write_config};
pub use versions::{
    Component, ComponentEdit, ComponentProblem, ComponentProfile, ComponentRevision,
    ComponentUpdate, ConflictAction, LoaderConflict, LoaderInstallPreview, LoaderPreviewRequest,
    ManagedPack, ProblemSeverity, VersionFolder,
};

#[cfg(unix)]
pub type InstanceLock = File;

#[cfg(windows)]
#[derive(Debug)]
pub struct InstanceLock {
    directory: File,
    _guard: std::os::windows::io::OwnedHandle,
}

#[cfg(windows)]
impl Deref for InstanceLock {
    type Target = File;

    fn deref(&self) -> &File {
        &self.directory
    }
}

pub const USER_AGENT: &str = concat!(
    "SheepLauncher/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/sheepcomputer/SheepLauncher)"
);
pub type Operation<T, I> = fn(&Engine, I) -> Reply<T>;
pub type Reply<T> = Result<T, String>;
pub const MSA_CLIENT_ID: &str = match option_env!("LAUNCHER_MSA_CLIENT_ID") {
    Some(id) => id,
    None => "ddc6544e-775b-4b0c-b0f2-b634307751bf",
};

#[derive(Clone)]
pub struct Engine {
    state: Arc<State>,
    editor: Option<Arc<library::EditorBinding>>,
    launch_failure: Option<Arc<Mutex<Option<DownloadFailure>>>>,
}

#[derive(Default)]
struct Staging {
    workers: Mutex<usize>,
    idle: Condvar,
}

struct StagingGuard(Arc<Staging>);

impl Drop for StagingGuard {
    fn drop(&mut self) {
        let mut workers = self.0.workers.lock().unwrap();
        *workers -= 1;
        if *workers == 0 {
            self.0.idle.notify_all();
        }
    }
}

pub struct State {
    pub data: PathBuf,
    pub home: PathBuf,
    events: Sender<Event>,
    stopping: AtomicBool,
    staging: Arc<Staging>,
    resource_dir: tempfile::TempDir,
    log: Mutex<File>,
    accounts: accounts::AccountState,
    archive: archive::ArchiveState,
    content: content::ContentState,
    packs: packs::PackState,
    library: library::LibraryState,
    launches: launch::Registry,
    runtime: runtime::RuntimeState,
    #[cfg(target_os = "macos")]
    bookmarks: storage::bookmarks::Bookmarks,
    #[cfg(feature = "qa-fixtures")]
    qa_recovery: Option<qa_recovery::Recovery>,
}

#[cfg(feature = "qa-fixtures")]
impl State {
    fn hold_qa_operation(&self, name: &str) -> Result<(), String> {
        let guest = self.home.join("SheepQA");
        let marker = guest.join(".guest-only");
        let gate = guest
            .join("runtime")
            .join(format!(".hold-{name}-{}", std::process::id()));
        if self.data == guest.join("sheep") && marker.is_file() && !marker.is_symlink() {
            let start = std::time::Instant::now();
            while gate.is_dir() && !gate.is_symlink() && !self.stopping.load(Ordering::Acquire) {
                if start.elapsed() > Duration::from_secs(120) {
                    return Err("Timed out waiting for the QA fixture.".into());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        Ok(())
    }
}

impl Deref for Engine {
    type Target = State;

    fn deref(&self) -> &Self::Target {
        &self.state
    }
}

impl Engine {
    pub fn open(data: PathBuf, home: PathBuf) -> Result<(Self, Receiver<Event>), String> {
        if !data.is_absolute()
            || !home.is_absolute()
            || ["prismlauncher.cfg", "polymc.cfg", "multimc.cfg"]
                .iter()
                .any(|name| data.join(name).exists())
            || data.join("instances").is_symlink()
        {
            return Err("An isolated SheepLauncher data directory is required.".into());
        }
        crate::platform_fs::private_directory()
            .recursive(true)
            .create(&data)
            .map_err(|e| e.to_string())?;
        let data = data.canonicalize().map_err(|e| e.to_string())?;
        let (events, receiver) = async_channel::unbounded();
        let log = Mutex::new(open_log(&data)?);
        let resource_dir = tempfile::Builder::new()
            .prefix("sheep-resource-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        #[cfg(feature = "qa-fixtures")]
        let qa_recovery = qa_recovery::Recovery::open(&data, &home)?;
        let engine = Self {
            editor: None,
            launch_failure: None,
            state: Arc::new(State {
                #[cfg(feature = "qa-fixtures")]
                qa_recovery,
                data,
                home,
                events,
                accounts: Default::default(),
                archive: Default::default(),
                content: Default::default(),
                packs: Default::default(),
                library: Default::default(),
                launches: Default::default(),
                runtime: Default::default(),
                #[cfg(target_os = "macos")]
                bookmarks: Default::default(),
                log,
                resource_dir,
                stopping: AtomicBool::new(false),
                staging: Default::default(),
            }),
        };
        #[cfg(feature = "qa-fixtures")]
        engine.hold_qa_operation("startup")?;
        let original = engine.global()?;
        let mut settings = original.clone();
        settings::repair_services(&mut settings);
        if !storage::ensure_instance_roots(
            &engine.data,
            &engine.home,
            &settings,
            storage::RootSource::Saved,
        )? {
            settings.remove("InstanceDir");
            settings.remove("InstanceDirBookmark");
            settings.remove("AdditionalInstanceDirs");
            if !storage::ensure_instance_roots(
                &engine.data,
                &engine.home,
                &settings,
                storage::RootSource::Saved,
            )? {
                return Err(storage::ROOT_ERROR.into());
            }
        }
        let preferences = engine.data.join("sheeplauncher.cfg");
        #[cfg(target_os = "macos")]
        let writable = preferences
            .linked_snapshot()
            .is_ok_and(|file| file.is_file() && !file.permissions().readonly());
        #[cfg(target_os = "macos")]
        engine
            .bookmarks
            .restore(&engine.data, &engine.home, &mut settings, writable);
        if settings != original {
            settings::save_settings(&preferences, &original, &settings)?;
        }
        #[cfg(target_os = "macos")]
        if writable
            && engine
                .bookmarks
                .add_missing(&engine.data, &engine.home, &settings)
                .is_err()
        {
            engine.log_at(
                LogLevel::Warning,
                "Could not save new folder bookmarks. Using the existing folder paths.",
            );
        }
        if engine.migrate_legacy_groups().is_err() {
            engine.log_at(LogLevel::Warning, "Could not migrate instance groups.");
        }
        engine.log("SheepLauncher started");
        Ok((engine, receiver))
    }

    pub fn data_directory(&self) -> &Path {
        &self.data
    }

    pub fn record_cancelled_requests(&self) {
        self.log_at(
            LogLevel::Error,
            "Cancelled pending instance requests after library load failed.",
        );
    }

    pub fn record_startup(&self) {
        use sha1::{Digest, Sha1};
        let mut id = Sha1::new();
        id.update(self.data.as_os_str().as_encoded_bytes());
        id.update(concat!("-", env!("CARGO_PKG_VERSION")));
        let content = format!("pl{}", hex::encode(&id.finalize()[..6]));
        if write_atomic(&self.data.join("live.check"), content.as_bytes()).is_err() {
            self.log_at(LogLevel::Warning, "Could not write the startup marker.");
        }
    }

    pub fn for_editor(&self, instance: &Instance) -> Self {
        Self {
            state: self.state.clone(),
            editor: Some(Arc::new(library::EditorBinding::from(instance))),
            launch_failure: None,
        }
    }

    pub fn is_editor_for(&self, owner: &Self) -> bool {
        self.editor.is_some() && Arc::ptr_eq(&self.state, &owner.state)
    }

    pub fn editing(&self, instance: &Instance) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|binding| binding.matches(instance))
    }

    fn ready(&self) -> Result<(), String> {
        #[cfg(feature = "qa-fixtures")]
        self.hold_qa_work()?;
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        Ok(())
    }

    fn perform<T, I>(&self, action: Operation<T, I>, input: I) -> Reply<T> {
        self.ready()?;
        action(self, input)
    }

    async fn background<T: Send + 'static>(
        &self,
        action: impl FnOnce(&Self) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let engine = self.clone();
        blocking::unblock(move || {
            engine.ready()?;
            action(&engine)
        })
        .await
    }

    #[cfg(feature = "qa-fixtures")]
    fn qa_instance_flag(&self, instance: &Path, key: &str) -> Option<u8> {
        use std::io::Read;
        let guest = self.home.join("SheepQA");
        let marker = guest.join(".guest-only");
        if self.data != guest.join("sheep")
            || instance != self.data.join("instances/WoolSource")
            || marker.is_symlink()
            || !marker.is_file()
            || instance.is_symlink()
        {
            return None;
        }
        let path = instance.join(format!(".qa-{key}-{}", std::process::id()));
        let mut file = crate::platform_fs::open_read(&path).ok()?;
        let meta = file.snapshot().ok()?;
        if !meta.is_file() || meta.len() != 1 || meta.mode() & 0o077 != 0 || meta.nlink() != 1 {
            return None;
        }
        let mut byte = [0];
        file.read_exact(&mut byte).ok()?;
        Some(byte[0])
    }

    #[cfg(feature = "qa-fixtures")]
    fn hold_qa_work(&self) -> Result<(), String> {
        self.hold_qa_operation("engine")
    }

    pub async fn run<T: Send + 'static, I: Send + 'static>(
        &self,
        action: Operation<T, I>,
        input: I,
    ) -> Reply<T> {
        self.background(move |engine| action(engine, input)).await
    }

    pub fn queue<T: Send + 'static, I: Send + 'static>(
        &self,
        action: Operation<T, I>,
        input: I,
    ) -> Result<Receiver<Reply<T>>, String> {
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        let (sender, receiver) = async_channel::bounded(1);
        let engine = self.clone();
        std::thread::Builder::new()
            .name("sheep-operation".into())
            .spawn(move || {
                let _ = sender.try_send(engine.perform(action, input));
            })
            .map_err(|error| format!("Could not start the launcher operation: {error}"))?;
        Ok(receiver)
    }

    pub fn global(&self) -> Result<Config, String> {
        read_config(&self.data.join("sheeplauncher.cfg"))
    }

    pub fn roots(&self) -> Result<Vec<PathBuf>, String> {
        storage::configured_roots(&self.data, &self.home, &self.global()?)
    }

    pub fn instance(&self, id: &str) -> Result<PathBuf, String> {
        if safe_name(id) && !id.eq_ignore_ascii_case(".tmp") {
            for root in self.roots()? {
                let path = root.join(id);
                if !path.is_symlink()
                    && path.is_dir()
                    && !path.join("instance.cfg").is_symlink()
                    && path.join("instance.cfg").is_file()
                    && path.canonicalize().ok().as_ref() == Some(&path)
                {
                    let config = library::instance_config(&path)?;
                    self.check_editor(id, &path, &config)?;
                    return Ok(path);
                }
            }
        }
        Err("Unknown instance".into())
    }

    pub fn lock_instance(&self, id: &str) -> Result<InstanceLock, String> {
        let path = self.instance(id)?;
        let _probe = self.library.lock_probe.lock().unwrap();
        Self::lock_instance_directory(&path)
    }

    fn instance_locked(&self, path: &Path) -> bool {
        let _probe = self.library.lock_probe.lock().unwrap();
        Self::lock_instance_directory(path).map(drop).is_err()
    }

    fn lock_instance_directory(path: &Path) -> Result<InstanceLock, String> {
        if path.canonicalize().ok().as_deref() != Some(path) {
            return Err("The instance folder changed. Try again.".into());
        }
        let file = crate::platform_fs::open_directory(path).map_err(|e| e.to_string())?;
        let busy = |_| "This instance is in use. Stop the game and try again.".to_owned();
        #[cfg(unix)]
        file.try_lock().map_err(busy)?;
        #[cfg(windows)]
        let file = InstanceLock {
            _guard: platform_fs::directory_lock(&file).map_err(busy)?,
            directory: file,
        };
        let opened = file.snapshot().map_err(|e| e.to_string())?;
        let current = path.linked_snapshot().map_err(|e| e.to_string())?;
        if (opened.dev(), opened.ino()) != (current.dev(), current.ino()) {
            return Err("The instance folder changed. Try again.".into());
        }
        Ok(file)
    }

    pub fn changed(&self) {
        let _ = self.events.try_send(Event::LibraryChanged);
    }

    fn launch_event(&self, id: &str, state: LaunchState) {
        let _ = self.events.try_send(Event::Launch(LaunchEvent {
            id: id.to_owned(),
            state,
        }));
    }

    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::Acquire)
    }

    pub fn busy(&self) -> bool {
        self.any_running()
            || self.managing_java()
            || self.downloading_versions()
            || self.library.creating.try_lock().is_err()
    }

    fn begin_staging(&self) -> Reply<StagingGuard> {
        let mut workers = self.staging.workers.lock().unwrap();
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        *workers += 1;
        Ok(StagingGuard(self.staging.clone()))
    }

    pub fn shutdown(&self) {
        if !self.stopping.swap(true, Ordering::AcqRel) {
            self.drain_account_edits();
            self.stop_accounts();
            self.stop_imports();
            self.stop_java_download();
            self.stop_launches();
            let workers = self.staging.workers.lock().unwrap();
            drop(
                self.staging
                    .idle
                    .wait_while(workers, |count| *count != 0)
                    .unwrap(),
            );
            drop(self.library.mutations.lock().unwrap());
            self.library.watch.lock().unwrap().take();
            self.events.close();
            self.log("SheepLauncher stopped");
        }
    }

    pub fn publish_resource_settings(&self) -> Result<PathBuf, String> {
        let config = self.effective_global()?;
        let active = u8::from(settings::flag(&config, "ResourceManagement"));
        let mute = u8::from(settings::flag(&config, "MuteBackgroundInstances"));
        let [foreground, background, hidden] = [
            "ActiveInstanceFPS",
            "InactiveInstanceFPS",
            "HiddenInstanceFPS",
        ]
        .map(|key| settings::number(&config, key));
        let path = self.resource_dir.path().join("policy");
        let policy = format!("{active} {foreground} {background} {hidden} {mute}\n");
        write_atomic(&path, policy.as_bytes())?;
        Ok(path)
    }

    pub fn http(&self) -> Result<ureq::Agent, String> {
        let config = self.global()?;
        let value = |key: &str| config.get(key).map(String::as_str).unwrap_or("");
        let seconds = value("RequestTimeout").parse::<u64>().unwrap_or(15);
        let timeout = (seconds > 0).then(|| Duration::from_secs(seconds));
        let user_agent =
            value("UserAgentOverride").replace("$LAUNCHER_VER", env!("CARGO_PKG_VERSION"));
        let mut builder = ureq::Agent::config_builder()
            .timeout_resolve(timeout)
            .timeout_connect(timeout)
            .timeout_per_read(timeout)
            .timeout_per_write(timeout)
            .http_status_as_error(false)
            .max_redirects(0)
            .user_agent(match user_agent.as_str() {
                "" => USER_AGENT,
                agent => agent,
            });
        match proxy::Settings::from_config(&config) {
            proxy::Settings::System => {
                #[cfg(target_os = "macos")]
                {
                    builder = builder.proxy(None).middleware(system_proxy::route);
                }
            }
            proxy::Settings::Manual(proxy) => builder = builder.proxy(Some(proxy)),
            proxy::Settings::Direct => builder = builder.proxy(None),
            proxy::Settings::Invalid => return Err("Invalid proxy settings.".into()),
        }
        Ok(builder.build().new_agent())
    }

    fn log(&self, text: &str) {
        self.log_at(LogLevel::Message, text);
    }

    fn log_at(&self, level: LogLevel, text: &str) {
        let tag = match level {
            LogLevel::Warning => "[WARN] ",
            LogLevel::Error => "[ERROR] ",
            _ => "",
        };
        if let Ok(mut log) = self.log.lock() {
            let _ = writeln!(log, "[{}] {tag}{text}", time::OffsetDateTime::now_utc());
        }
    }
}

fn open_log(data: &Path) -> Result<File, String> {
    let logs = data.join("logs");
    if logs.is_symlink() {
        return Err("Could not open the launcher log folder.".into());
    }
    crate::platform_fs::private_directory()
        .recursive(true)
        .create(&logs)
        .map_err(|e| e.to_string())?;
    let log = |index| logs.join(format!("SheepLauncher-{index}.log"));
    for index in 0..=4 {
        if let Ok(info) = log(index).linked_snapshot()
            && (!info.is_file() || info.nlink() != 1)
        {
            return Err("The launcher log path must contain a regular file.".into());
        }
    }
    for index in (1..=4).rev() {
        if let Err(error) = fs::rename(log(index - 1), log(index))
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err("Could not rotate the launcher logs.".into());
        }
    }
    crate::platform_fs::private_file()
        .create_new(true)
        .write(true)
        .open(log(0))
        .map_err(|e| e.to_string())
}

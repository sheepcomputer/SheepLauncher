#[cfg(all(test, unix))]
use std::fs;
use std::{
    env, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_channel::Receiver;
#[cfg(all(test, unix))]
use serde_json::{Value, json};
pub(crate) use sheep_engine::{
    AccountRecovery, CustomIcon, DownloadFailure, Engine as Backend, Event, JavaInstallation,
    JavaRuntimes, LaunchEvent, LaunchProgress, LaunchState, Library, Loader, LogLevel,
    ProgressStatus, Release, SignInProgress as Login, matches_version_filter,
};

use crate::platform::TabTarget;

mod shortcut;
pub use shortcut::{Invocation, OpenPolicy, OpenQueue, OpenRequest, Owner, ShortcutLaunch};

pub struct Configuration {
    data: PathBuf,
}

impl Configuration {
    pub(crate) fn data_directory(&self) -> &Path {
        &self.data
    }

    pub fn detect(support: &Path, override_data: Option<&Path>) -> Result<Self, String> {
        let data = override_data
            .map(Path::to_path_buf)
            .or_else(|| env::var_os("SHEEP_DATA_DIR").map(PathBuf::from))
            .unwrap_or_else(|| support.join("SheepLauncher"));
        if !data.is_absolute()
            || data
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            return Err("SHEEP_DATA_DIR must be an absolute path.".into());
        }
        Ok(Self { data })
    }

    fn prepare_data(&self) -> Result<PathBuf, String> {
        let support = crate::client::WorkspaceStore::application_support()
            .map_err(|error| error.to_string())?;
        self.prepare_data_in(&support)
    }

    fn prepare_data_in(&self, support: &Path) -> Result<PathBuf, String> {
        let data = resolved_path(&self.data)?;
        let legacy = resolved_path(&support.join("Minecraft Workspace/library"))?;
        let prism = resolved_path(&support.join("PrismLauncher"))?;
        let sheep = resolved_path(&support.join("SheepLauncher"))?;
        let workspace = resolved_path(&sheep.join("workspace"))?;
        if [legacy, prism]
            .iter()
            .any(|reserved| paths_overlap(&data, reserved) || paths_overlap(&sheep, reserved))
            || (data != sheep && paths_overlap(&data, &workspace))
        {
            return Err("SHEEP_DATA_DIR must use a separate Sheep data directory.".into());
        }
        crate::client::create_private_directory(&data)
            .map_err(|error| format!("Couldn’t open Sheep data: {error}"))?;
        Ok(data)
    }

    pub async fn start(self) -> Result<(Backend, Receiver<Event>), String> {
        let home = env::home_dir().ok_or("Couldn’t locate the home folder.")?;
        Backend::open(self.prepare_data()?, home)
    }
}

fn resolved_path(path: &Path) -> Result<PathBuf, String> {
    let mut missing = Vec::new();
    for ancestor in path.ancestors() {
        match ancestor.canonicalize() {
            Ok(mut resolved) => {
                resolved.extend(missing.iter().rev());
                return Ok(resolved);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if let Some(name) = ancestor.file_name() {
                    missing.push(name);
                } else {
                    return Err(format!("Invalid Sheep data directory: {}", path.display()));
                }
            }
            Err(error) => return Err(format!("Couldn’t resolve {}: {error}", path.display())),
        }
    }
    Err(format!("Couldn’t resolve {}.", path.display()))
}

fn paths_overlap(left: &Path, right: &Path) -> bool {
    left.starts_with(right) || right.starts_with(left)
}

pub(crate) async fn queued_accounts(
    queued: Result<Receiver<sheep_engine::Reply<sheep_engine::AccountSnapshot>>, String>,
) -> Result<Accounts, String> {
    let reply = queued?
        .recv()
        .await
        .map_err(|_| "Account service unavailable.".to_owned())??;
    Accounts::from_snapshot(reply)
}

#[derive(Clone)]
pub struct Accounts {
    pub sequence: u64,
    pub configured: bool,
    pub accounts: Vec<Account>,
    pub active_id: String,
    pub login: Option<Login>,
}

impl Accounts {
    pub(crate) async fn load(engine: &Backend) -> Result<Self, String> {
        Self::from_snapshot(engine.accounts_list().await?)
    }

    pub(crate) fn from_snapshot(snapshot: sheep_engine::AccountSnapshot) -> Result<Self, String> {
        let accounts = Self {
            sequence: snapshot.sequence,
            configured: snapshot.configured,
            accounts: snapshot
                .accounts
                .into_iter()
                .map(|profile| Account {
                    profile,
                    face_cache: Default::default(),
                })
                .collect(),
            active_id: snapshot.active_id,
            login: snapshot.login,
        };
        if !accounts.active_id.is_empty() && accounts.active().is_none() {
            return Err("The selected Minecraft account is unavailable.".into());
        }
        Ok(accounts)
    }

    pub fn active(&self) -> Option<&Account> {
        self.accounts
            .iter()
            .find(|a| !a.id.is_empty() && a.id == self.active_id)
    }
}

#[derive(Clone)]
pub struct Account {
    profile: sheep_engine::ProfileSummary,
    face_cache: Arc<std::sync::OnceLock<Option<Arc<gpui::RenderImage>>>>,
}

impl std::ops::Deref for Account {
    type Target = sheep_engine::ProfileSummary;

    fn deref(&self) -> &Self::Target {
        &self.profile
    }
}

impl Account {
    pub fn reuse_face(&mut self, previous: &Self) {
        if self.face_bgra == previous.face_bgra {
            self.face_cache = previous.face_cache.clone();
        }
    }

    pub fn face(&self) -> Option<Arc<gpui::RenderImage>> {
        self.face_cache
            .get_or_init(|| {
                use image::{Frame, RgbaImage, imageops};
                let pixels = self.face_bgra.clone()?;
                let face = RgbaImage::from_raw(8, 8, pixels)?;
                let face = imageops::resize(&face, 32, 32, imageops::FilterType::Nearest);
                Some(Arc::new(gpui::RenderImage::new([Frame::new(face)])))
            })
            .clone()
    }
}

pub fn launch_parameters(
    launch_id: &str,
    instance_id: &str,
    tab: &TabTarget,
    agent: Option<&Path>,
) -> sheep_engine::LaunchRequest {
    let mut request = sheep_engine::LaunchRequest::new(launch_id, instance_id);
    #[cfg(not(windows))]
    {
        request.window_size = Some([tab.width, tab.height]);
        request.window_agent = agent.map(|agent| sheep_engine::WindowAgent {
            fullscreen: tab.fullscreen,
            path: agent.to_owned(),
            frontend_pid: std::process::id(),
            window_id: tab.window_id,
            top_inset: tab.top_inset,
        });

        request.tab_selection = agent.map(|_| tab.selection_path.clone());
    }
    #[cfg(windows)]
    {
        let _ = tab;
        debug_assert!(agent.is_none());
    }

    request.preferred_java_path = env::var_os("SHEEP_JAVA_PATH").map(PathBuf::from);
    request
}

#[cfg(all(test, unix))]
mod integration;

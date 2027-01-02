mod export;
pub use export::{ArchivePreview, ExportFormat, ExportRequest, ExportSelection};
pub(crate) mod fs;
mod import;
mod modrinth;
pub(crate) use modrinth::{client_files, managed_manifest};
pub(crate) mod profile;
mod remote;
pub use remote::direct_archive_url;
mod technic;
#[cfg(test)]
mod tests;

use crate::{CreationOutcome, CreationSettings, Engine, Event, ImportProgress, Reply};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use unicode_normalization::UnicodeNormalization;

const MAX_ENTRIES: usize = 200_000;
const MAX_DEPTH: usize = 64;
const MAX_METADATA: usize = 1024 * 1024;
const MAX_INDEX: usize = 16 * 1024 * 1024;
const MAX_EXPANDED: u64 = 32 * 1024 * 1024 * 1024;
const BOOTSTRAP: &str = "packwiz-installer-bootstrap.jar";
const CANCELLED: &str = "Archive import cancelled.";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ModrinthSource {
    #[default]
    Import,
    VerifiedCatalog,
}

#[derive(Default)]
pub(crate) struct ModrinthInstall<'a> {
    pub project_id: &'a str,
    pub version_id: &'a str,
    pub interactive: bool,
    pub updating: bool,
    pub source: ModrinthSource,
    pub remote: bool,
    pub allow_bundled_mods: Option<bool>,
}

#[derive(Clone)]
pub struct ImportRequest {
    pub settings: CreationSettings,
    pub source: ImportSource,
    pub operation_id: Option<String>,
    pub interactive: bool,
    pub offer_duplicate_update: bool,
}

#[derive(Clone)]
pub enum ImportSource {
    Archive {
        path: PathBuf,
        remote: bool,
        allow_bundled_mods: Option<bool>,
        packwiz: Option<PackwizReview>,
        minecraft_version: Option<String>,
    },
    FtbApp(PathBuf),
}

#[derive(Clone)]
pub struct PackwizReview {
    pub digest: String,
    pub trust: bool,
}

impl ImportRequest {
    pub fn archive(path: PathBuf, settings: CreationSettings) -> Self {
        Self {
            settings,
            source: ImportSource::Archive {
                path,
                remote: false,
                allow_bundled_mods: None,
                packwiz: None,
                minecraft_version: None,
            },
            operation_id: None,
            interactive: false,
            offer_duplicate_update: false,
        }
    }
}

#[derive(Default)]
pub(crate) struct ArchiveState {
    current: Mutex<Option<Arc<Operation>>>,
}

#[derive(Default)]
pub(crate) struct Operation {
    #[cfg(feature = "qa-fixtures")]
    fixture: std::sync::Weak<crate::State>,
    id: String,
    cancelled: AtomicBool,
    publishing: AtomicBool,
    progress: AtomicUsize,
    events: Option<async_channel::Sender<Event>>,
}

impl Operation {
    fn status(&self) -> ImportProgress {
        ImportProgress {
            id: self.id.clone(),
            can_cancel: !self.cancelled.load(Ordering::Acquire)
                && !self.publishing.load(Ordering::Acquire),
            percent: (self.progress.load(Ordering::Acquire).min(1000) / 10) as u64,
        }
    }

    fn notify(&self) {
        if let Some(events) = &self.events {
            let _ = events.try_send(Event::Import(self.status()));
        }
    }

    fn report(&self, current: usize) {
        let previous = self.progress.swap(current, Ordering::AcqRel);
        if previous / 10 != current / 10 {
            self.notify();
        }
    }

    fn publish(&self) -> Result<(), String> {
        self.check()?;
        self.publishing.store(true, Ordering::Release);
        self.report(1000);
        Ok(())
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) {
            Err(CANCELLED.into())
        } else {
            Ok(())
        }
    }

    fn advance(&self, completed: usize, count: usize) -> Result<(), String> {
        self.check()?;
        self.report(400 + 550 * completed / count.max(1));
        Ok(())
    }
}

fn valid_component(name: &str) -> bool {
    #[cfg(windows)]
    if !crate::safe_name(name) {
        return false;
    }
    !name.is_empty()
        && !matches!(name, "." | "..")
        && name.len() <= 255
        && !name.contains([':', '\\', '/', '\u{fffd}'])
        && !name.ends_with(['.', ' '])
        && !name.chars().any(char::is_control)
}

fn valid_path(path: &str) -> bool {
    path.encode_utf16().count() <= 4096
        && path.split('/').count() <= MAX_DEPTH
        && path.split('/').all(valid_component)
}

fn normalized(path: &str) -> String {
    path.nfc().flat_map(char::to_lowercase).collect()
}

fn private_directory(name: &str) -> bool {
    name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case(".ssh")
}

fn private_file(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        ".ds_store"
            | ".env"
            | ".git"
            | ".ssh"
            | "accounts.json"
            | "credentials.json"
            | "devicecodes.json"
            | "launcher_accounts.json"
            | "launcher_profiles.json"
            | "session.lock"
            | "thumbs.db"
            | "usercache.json"
    ) || name.starts_with(".env.")
        || name.ends_with(".pem")
        || name.ends_with(".key")
}

fn opt_in_file(path: &str) -> bool {
    matches!(path, "options.txt" | "debug-profile.json")
}

fn folder_option(folder: &str) -> Option<&'static str> {
    match folder {
        "mods" | "coremods" | "nilmods" => Some("mods"),
        "config" | "defaultconfigs" | "kubejs" | "scripts" => Some("config"),
        "resourcepacks" | "texturepacks" => Some("resourcePacks"),
        "shaderpacks" => Some("shaderPacks"),
        "saves" => Some("saves"),
        "datapacks" | "fancymenu_data" | "resources" | "asm" => Some("packData"),
        _ => None,
    }
}

impl Engine {
    pub(crate) fn stop_imports(&self) {
        if let Some(operation) = self.archive.current.lock().unwrap().as_ref()
            && !operation.publishing.load(Ordering::Acquire)
        {
            operation.cancelled.store(true, Ordering::Release);
        }
    }

    pub(crate) fn publish_import(&self, operation: &Operation) -> Result<(), String> {
        let active = self.archive.current.lock().unwrap();
        if self.stopping()
            || !active
                .as_deref()
                .is_some_and(|current| std::ptr::eq(current, operation))
        {
            return Err(CANCELLED.into());
        }
        operation.publish()
    }

    pub(crate) fn publish_updated_pack(&self, operation_id: Option<&str>) -> Result<(), String> {
        let operation = self.archive.current.lock().unwrap();
        if self.stopping() {
            return Err(CANCELLED.into());
        }
        if let Some(id) = operation_id.filter(|s| !s.is_empty()) {
            operation
                .as_ref()
                .filter(|op| op.id == id)
                .ok_or(CANCELLED)?
                .publish()?;
        }
        Ok(())
    }

    pub(crate) fn import_was_cancelled(&self, id: &str) -> bool {
        self.archive
            .current
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|op| op.id == id && op.cancelled.load(Ordering::Acquire))
    }

    pub fn import_progress(&self, id: &str) -> Option<ImportProgress> {
        self.archive
            .current
            .lock()
            .unwrap()
            .as_ref()
            .filter(|op| !id.is_empty() && op.id == id)
            .map(|op| op.status())
    }

    pub fn cancel_import(&self, id: &str) -> bool {
        let operation = self.archive.current.lock().unwrap();
        operation.as_ref().is_some_and(|op| {
            !id.is_empty()
                && op.id == id
                && !op.publishing.load(Ordering::Acquire)
                && !op.cancelled.swap(true, Ordering::AcqRel)
        })
    }

    pub fn instances_import(&self, request: ImportRequest) -> Reply<CreationOutcome> {
        let id = request.operation_id.as_deref().unwrap_or_default();
        if request.operation_id.is_some()
            && (id.is_empty()
                || id.len() > 64
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')))
        {
            return Err("Invalid archive operation ID.".into());
        }
        let operation = Arc::new(Operation {
            id: id.into(),
            events: (!id.is_empty()).then(|| self.events.clone()),
            #[cfg(feature = "qa-fixtures")]
            fixture: Arc::downgrade(&self.state),
            ..Operation::default()
        });
        let _staging = self.begin_staging()?;
        let mut active = self.archive.current.lock().unwrap();
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        if active.is_some() {
            return Err("Another instance is being created.".into());
        }
        *active = Some(operation.clone());
        operation.notify();
        drop(active);
        let result = self.import_archive(&request, &operation);
        let mut active = self.archive.current.lock().unwrap();
        *active = None;
        if operation.cancelled.load(Ordering::Acquire)
            || matches!(&result, Err(error) if error == "Aborted")
        {
            return Ok(CreationOutcome::Cancelled);
        }
        result
    }

    fn import_archive(
        &self,
        request: &ImportRequest,
        operation: &Operation,
    ) -> Reply<CreationOutcome> {
        let (path, options) = match &request.source {
            ImportSource::FtbApp(source) => {
                return self
                    .import_ftb_app(&request.settings, source, operation)
                    .map(CreationOutcome::Created);
            }
            ImportSource::Archive {
                path,
                remote,
                allow_bundled_mods,
                packwiz,
                minecraft_version,
            } => (
                path,
                import::ArchiveOptions {
                    remote: *remote,
                    allow_bundled_mods: *allow_bundled_mods,
                    packwiz: packwiz.as_ref(),
                    minecraft_version: minecraft_version.as_deref(),
                    use_template: request.settings.template_id.is_some(),
                    interactive: request.interactive,
                },
            ),
        };
        if path.to_str().is_none() {
            return Err("The selected filename must be valid UTF-8.".into());
        }
        let mut pack = import::Archive::open(path, &options, operation)?;
        if request.offer_duplicate_update
            && request.interactive
            && !options.remote
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("mrpack"))
            && let Some((manifest, hash)) = pack.local_modrinth()?
            && let Some(result) = self.modrinth_duplicate(crate::packs::DuplicateSource::Local {
                name: manifest["name"].as_str().unwrap_or_default().trim(),
                hash: &hash,
                path,
                operation_id: request.operation_id.as_deref(),
            })?
        {
            return Ok(result);
        }
        self.stage_instance(&request.settings, Some(operation), |staging| {
            pack.unpack(self, &options, staging, operation)
        })
        .map(CreationOutcome::Created)
    }

    pub(crate) fn stage_modrinth(
        &self,
        install: &ModrinthInstall,
        path: &Path,
        file: &Path,
    ) -> Reply<(Option<String>, Option<image::DynamicImage>)> {
        let operation = Operation::default();
        let mut pack = import::Archive::downloaded(file, &operation)?;
        pack.modrinth(self, install, path, &operation)
    }
}

use crate::{Config, Engine, Reply, game_root, write_config};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, Metadata},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
};
use uuid::Uuid;

mod creation;
pub use creation::{
    CopyMode, CopyPart, CopyRequest, CreationOutcome, CreationRoot, CreationRoots,
    CreationSettings, InstalledInstance,
};
mod details;
pub use details::{InstanceDetails, InstanceNotes, ModSummary};
mod groups;
pub use groups::GroupChange;
mod listing;
mod model;
pub use model::{CustomIcon, Instance, Library, QuickPlay};

#[derive(Default)]
struct InstanceFolders {
    entries: Vec<(String, PathBuf)>,
    duplicate_uuids: HashSet<String>,
}

enum RootScan {
    Available,
    Complete,
    Dependencies,
}

fn existing_instance_config(path: &Path) -> Reply<Config> {
    let bytes = config_snapshot(&path.join("instance.cfg"))?;
    crate::storage::parse_config(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)
}

pub(super) fn instance_config(path: &Path) -> Reply<Config> {
    let config = existing_instance_config(path)?;
    if config
        .get("InstanceType")
        .is_some_and(|v| !v.is_empty() && v != "OneSix")
    {
        return Err("Unknown instance".into());
    }
    Ok(config)
}

pub struct MemoryLimits {
    pub minimum_mib: Option<u32>,
    pub maximum_mib: u32,
}

pub struct RenameInstance {
    pub name: String,
    pub rename_folder: bool,
}

#[cfg(test)]
mod tests;
mod trash;
pub use trash::{DeleteConfirmation, Removal};
mod watch;

pub(crate) use listing::{LOADERS, Profile};
pub(crate) use trash::move_to_trash;

#[derive(Default)]
pub(crate) struct LibraryState {
    pub(crate) mutations: Mutex<()>,
    pub(super) lock_probe: Mutex<()>,
    pub(crate) creating: Mutex<()>,
    trash: Mutex<trash::History>,
    pub(super) watch: Mutex<Option<watch::LibraryWatch>>,
}

fn valid_label(text: &str, allow_empty: bool) -> Option<&str> {
    let text = text.trim();
    (text.encode_utf16().count() <= 128
        && (allow_empty || !text.is_empty())
        && !text.chars().any(|c| c < ' '))
    .then_some(text)
}

pub(crate) fn filename(name: &str, replacement: char) -> String {
    name.chars()
        .map(|c| {
            if c.is_control() || "<>:\"|?*!\\/".contains(c) {
                replacement
            } else {
                c
            }
        })
        .collect()
}

fn new_id(roots: &[PathBuf], name: &str) -> Result<String, String> {
    let base = filename(name, '-');
    let error = "Choose a name that can be used for the instance folder.";
    if matches!(base.as_str(), "" | "." | "..") || base.eq_ignore_ascii_case(".tmp") {
        return Err(error.into());
    }
    for n in 0..=9000 {
        let candidate = if n == 0 {
            base.clone()
        } else {
            format!("{base}({n})")
        };
        if candidate.len() > 255 {
            break;
        }
        if roots.iter().all(|root| {
            root.join(&candidate)
                .symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        }) {
            return Ok(candidate);
        }
    }
    Err(error.into())
}

pub(crate) fn rename_exclusive(source: &Path, destination: &Path) -> Result<(), String> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, source, CWD, destination, RenameFlags::NOREPLACE).map_err(|e| e.to_string())
}

fn move_instance_directory(opened: &File, source: &Path, destination: &Path) -> Reply<()> {
    use crate::storage::documents::Directory;
    use rustix::fs::{RenameFlags, renameat_with};

    const STALE: &str = "The instance folder changed. Check the library before trying again.";
    let from = Directory::open(source.parent().ok_or(STALE)?, STALE, STALE)?;
    let to = Directory::open(destination.parent().ok_or(STALE)?, STALE, STALE)?;
    if !matches_path(opened, source) || !from.current_directory() || !to.current_directory() {
        return Err(STALE.into());
    }
    renameat_with(
        &from.directory,
        source.file_name().ok_or(STALE)?,
        &to.directory,
        destination.file_name().ok_or(STALE)?,
        RenameFlags::NOREPLACE,
    )
    .map_err(|error| error.to_string())?;
    if !matches_path(opened, destination) || !to.current_directory() {
        return Err(STALE.into());
    }
    Ok(())
}

pub(crate) fn identity(metadata: &Metadata) -> (u64, u64) {
    (metadata.dev(), metadata.ino())
}

pub(crate) fn directory_identity(path: &Path) -> Result<(u64, u64), String> {
    path.symlink_metadata()
        .ok()
        .filter(Metadata::is_dir)
        .map(|metadata| identity(&metadata))
        .ok_or_else(|| "The instance folder is unavailable.".into())
}

fn digest(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub(crate) fn read_file(path: &Path, limit: u64) -> Result<File, String> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| e.to_string())?;
    let info = file.metadata().map_err(|e| e.to_string())?;
    if !info.is_file() || info.len() > limit {
        return Err("Expected a regular file within the size limit.".into());
    }
    Ok(file)
}

pub(crate) fn config_snapshot(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut bytes = Vec::new();
    read_file(path, LIMIT)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Invalid launcher configuration file.".into());
    }
    Ok(bytes)
}

pub(crate) fn safe_game(path: &Path) -> Result<PathBuf, String> {
    let game = game_root(path);
    if game.is_symlink() || (game.exists() && !game.is_dir()) || game.parent() != Some(path) {
        return Err("Unknown instance or unsafe game directory.".into());
    }
    Ok(game)
}

pub(crate) struct LockedInstance {
    pub(crate) path: PathBuf,
    pub(crate) config: Config,
    lock: File,
}

pub(crate) fn matches_path(file: &File, path: &Path) -> bool {
    file.metadata()
        .ok()
        .zip(path.symlink_metadata().ok())
        .is_some_and(|(opened, actual)| identity(&opened) == identity(&actual))
}

impl LockedInstance {
    pub(crate) fn current(&self) -> bool {
        matches_path(&self.lock, &self.path)
    }

    pub(crate) fn save(&self) -> Result<(), String> {
        if !self.current() {
            return Err("The instance directory is no longer available.".into());
        }
        write_config(&self.path.join("instance.cfg"), &self.config)
    }
}

pub(super) struct EditorBinding {
    pub(super) id: String,
    path: PathBuf,
    uuid: String,
    directory_identity: Mutex<(u64, u64)>,
}

impl From<&Instance> for EditorBinding {
    fn from(instance: &Instance) -> Self {
        Self {
            id: instance.id.clone(),
            path: instance.path.clone(),
            uuid: instance.uuid.clone(),
            directory_identity: Mutex::new(instance.directory_identity),
        }
    }
}

impl EditorBinding {
    pub(super) fn matches(&self, instance: &Instance) -> bool {
        self.id == instance.id
            && self.path == instance.path
            && self.uuid == instance.uuid
            && *self.directory_identity.lock().unwrap() == instance.directory_identity
    }
}

impl Engine {
    pub(crate) fn exchange_managed_instance(
        &self,
        path: &Path,
        staged: &Path,
    ) -> Result<(), String> {
        let replacement = staged
            .symlink_metadata()
            .map_err(|error| error.to_string())?;
        if !replacement.is_dir() {
            return Err("The updated instance folder is unavailable.".into());
        }
        let mut binding = self
            .editor
            .as_ref()
            .filter(|editor| editor.path == path)
            .map(|editor| editor.directory_identity.lock().unwrap());
        rustix::fs::renameat_with(
            rustix::fs::CWD,
            staged,
            rustix::fs::CWD,
            path,
            rustix::fs::RenameFlags::EXCHANGE,
        )
        .map_err(|_| "Could not replace the original instance with the updated modpack.")?;
        if let Some(identity_slot) = binding.as_deref_mut() {
            *identity_slot = identity(&replacement);
        }
        Ok(())
    }

    pub(crate) fn library_mutation(&self) -> Result<std::sync::MutexGuard<'_, ()>, String> {
        let guard = self.library.mutations.lock().unwrap();
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        Ok(guard)
    }

    pub(super) fn check_editor(
        &self,
        id: &str,
        path: &Path,
        config: &Config,
    ) -> Result<(), String> {
        if let Some(original) = self.editor.as_ref().filter(|editor| editor.id == id)
            && (path != original.path
                || config.get("uuid").map(String::as_str).unwrap_or_default() != original.uuid
                || path.symlink_metadata().map(|m| identity(&m)).ok()
                    != Some(*original.directory_identity.lock().unwrap()))
        {
            return Err("The requested instance has changed. Reopen the editor.".into());
        }
        Ok(())
    }

    pub(crate) fn locked_instance(&self, id: &str) -> Result<LockedInstance, String> {
        if self.running(id) {
            return Err("Unknown or running instance.".into());
        }
        let lock = self.lock_instance(id)?;
        let path = self.instance(id)?;
        safe_game(&path)?;
        let config = instance_config(&path)?;
        self.check_editor(id, &path, &config)?;
        let instance = LockedInstance { path, config, lock };
        if !instance.current() {
            return Err("The instance directory is no longer available.".into());
        }
        Ok(instance)
    }

    pub(crate) fn instance_folders(&self) -> Result<Vec<(String, PathBuf)>, String> {
        Ok(Self::instance_folders_in(&self.roots()?, RootScan::Complete)?.entries)
    }

    pub(crate) fn check_player_source(&self, source: &Path, uuid: &str) -> Reply<()> {
        let folders = Self::instance_folders_in(&self.roots()?, RootScan::Available)?;
        if !folders.entries.iter().any(|(_, path)| path == source)
            || crate::runtime::setting(&instance_config(source)?, "uuid") != uuid
        {
            return Err("The source instance changed while copying player data.".into());
        }
        if folders.duplicate_uuids.contains(&uuid.to_ascii_lowercase()) {
            return Err("More than one instance has this ID.".into());
        }
        Ok(())
    }

    pub(super) fn check_shortcut_uuid(&self, source: &Path, uuid: &str) -> Reply<()> {
        let folders = Self::instance_folders_in(&self.roots()?, RootScan::Complete)?;
        if !folders.entries.iter().any(|(_, path)| path == source) {
            return Err("The instance associated with this shortcut has changed".into());
        }
        if folders.duplicate_uuids.contains(&uuid.to_ascii_lowercase()) {
            return Err("More than one instance has this shortcut ID.".into());
        }
        Ok(())
    }

    fn instance_folders_in(roots: &[PathBuf], scan: RootScan) -> Reply<InstanceFolders> {
        let mut folders = InstanceFolders::default();
        let mut seen = HashSet::new();
        let mut uuids = HashSet::new();
        for (index, root) in roots.iter().enumerate() {
            let reader = match fs::read_dir(root) {
                Ok(reader) => reader,
                Err(error)
                    if index > 0
                        && matches!(scan, RootScan::Available)
                        && error.kind() == std::io::ErrorKind::NotFound =>
                {
                    continue;
                }
                Err(error) => return Err(error.to_string()),
            };
            let mut children = reader
                .collect::<std::io::Result<Vec<_>>>()
                .map_err(|e| e.to_string())?;
            if !matches!(scan, RootScan::Available) {
                children.sort_by_key(|entry| entry.file_name());
            }
            for entry in children {
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                let path = entry.path();
                if name.eq_ignore_ascii_case(".tmp")
                    || !crate::safe_name(&name)
                    || !entry.file_type().map_err(|e| e.to_string())?.is_dir()
                {
                    continue;
                }
                let file = path.join("instance.cfg");
                let info = match file.symlink_metadata() {
                    Ok(info) => info,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(_) if matches!(scan, RootScan::Dependencies) => {
                        return Err("Could not verify linked instances.".into());
                    }
                    Err(_) => continue,
                };
                if matches!(scan, RootScan::Dependencies) {
                    if !info.is_file() {
                        return Err("Could not verify linked instances.".into());
                    }
                    folders.entries.push((name, path));
                } else if info.is_file() {
                    let visible = seen.insert(name.clone());
                    let Ok(config) = instance_config(&path) else {
                        continue;
                    };
                    if let Some(uuid) = config.get("uuid").filter(|v| !v.is_empty()) {
                        let uuid = uuid.to_ascii_lowercase();
                        if !uuids.insert(uuid.clone()) {
                            folders.duplicate_uuids.insert(uuid);
                        }
                    }
                    if visible {
                        folders.entries.push((name, path));
                    }
                }
            }
        }
        Ok(folders)
    }

    fn check_dependents(&self, id: &str) -> Result<(), String> {
        for (_, path) in Self::instance_folders_in(&self.roots()?, RootScan::Dependencies)?.entries
        {
            let config = existing_instance_config(&path)
                .map_err(|_| "Could not verify linked instances.")?;
            let Some(raw) = config.get("linkedInstances").filter(|v| !v.is_empty()) else {
                continue;
            };
            let links: Vec<String> =
                serde_json::from_str(raw).map_err(|_| "Could not verify linked instances.")?;
            if links.iter().any(|link| link == id) {
                return Err(
                    "Other instances are linked to this instance. Remove those links first.".into(),
                );
            }
        }
        Ok(())
    }

    fn ensure_uuid(
        &self,
        id: &str,
        path: &Path,
        directory: (u64, u64),
        config: &mut Config,
    ) -> Result<(), String> {
        if config.get("uuid").is_none_or(String::is_empty) {
            let mut instance = self.locked_instance(id)?;
            if instance.path != path
                || identity(&instance.lock.metadata().map_err(|e| e.to_string())?) != directory
                || &instance.config != config
            {
                return Err("The instance changed. Refresh the library.".into());
            }
            if instance.config.get("uuid").is_none_or(String::is_empty) {
                let metadata = instance
                    .path
                    .join("instance.cfg")
                    .symlink_metadata()
                    .map_err(|e| e.to_string())?;
                if !metadata.is_file() || metadata.permissions().readonly() {
                    return Ok(());
                }
                instance
                    .config
                    .insert("uuid".into(), Uuid::new_v4().simple().to_string());
                instance.save()?;
            }
            *config = instance.config;
        }
        Ok(())
    }

    pub fn instances_memory(&self, limits: Option<MemoryLimits>) -> Reply<()> {
        let _guard = self.library_mutation()?;
        let mut instance = self.locked_instance(self.editor_id()?)?;
        if let Some(limits) = limits {
            let error = "Memory limits must be positive integers, with the minimum at or below the maximum.";
            let maximum = u64::from(limits.maximum_mib);
            if !(1..=i32::MAX as u64).contains(&maximum) {
                return Err(error.into());
            }
            let minimum = match limits.minimum_mib.map(u64::from) {
                Some(value) if (1..=maximum).contains(&value) => value,
                Some(_) => return Err(error.into()),
                None => crate::settings::number(
                    &self.effective_settings(&instance.path)?,
                    "MinMemAlloc",
                )
                .clamp(1, maximum),
            };
            instance
                .config
                .insert("OverrideMemory".into(), "true".into());
            instance
                .config
                .insert("MinMemAlloc".into(), minimum.to_string());
            instance
                .config
                .insert("MaxMemAlloc".into(), maximum.to_string());
        } else {
            for key in ["OverrideMemory", "MinMemAlloc", "MaxMemAlloc"] {
                instance.config.remove(key);
            }
        }
        instance.save()?;
        self.changed();
        Ok(())
    }

    pub fn instances_icon(&self, key: String) -> Reply<()> {
        self.set_icon_key(self.editor_id()?, key)
    }

    pub(crate) fn set_icon_key(&self, id: &str, key: String) -> Reply<()> {
        let _guard = self.library_mutation()?;
        let mut instance = self.locked_instance(id)?;
        if !self.valid_icon(&key) {
            return Err("Choose a built-in or installed custom instance icon.".into());
        }
        instance.config.insert("iconKey".into(), key);
        instance.save()?;
        self.changed();
        Ok(())
    }

    pub(crate) fn editor_id(&self) -> Reply<&str> {
        self.editor
            .as_ref()
            .map(|editor| editor.id.as_str())
            .ok_or_else(|| "Reopen the instance editor.".to_owned())
    }

    pub fn rename_instance(&self, change: RenameInstance) -> Reply<String> {
        let id = self.editor_id()?;
        let name = valid_label(&change.name, false).ok_or("Invalid instance name.")?;
        let physical = change.rename_folder;
        let _guard = self.library_mutation()?;
        if physical && self.library.creating.try_lock().is_err() {
            return Err(
                "Wait for the new instance to finish staging before renaming a folder.".into(),
            );
        }
        let mut instance = self.locked_instance(id)?;
        if instance.config.get("name").is_some_and(|old| old == name) {
            return Ok(id.to_owned());
        }
        let previous = instance.config.clone();
        instance.config.insert("name".into(), name.into());
        if !physical || filename(name, '-') == id {
            instance.save()?;
            self.changed();
            return Ok(id.to_owned());
        }
        if self.check_dependents(id).is_err()
            || !crate::shortcuts::registered(&instance.config)?.is_empty()
        {
            return Err("Rename the display name only while this instance has shortcuts or other instances linked to it.".into());
        }
        let replacement = new_id(&self.roots()?, name)?;
        let destination = instance.path.with_file_name(&replacement);
        let mut update = self.group_update()?;
        let group = update.groups.group_of(id).to_owned();
        instance.save()?;
        if move_instance_directory(&instance.lock, &instance.path, &destination).is_err() {
            self.changed();
            instance.config = previous;
            instance.save()?;
            return Err("The instance folder could not be renamed.".into());
        }
        if !group.is_empty() {
            update.groups.assign(id, "");
            update.groups.assign(&replacement, &group);
            if let Err(error) = update.save() {
                self.changed();
                move_instance_directory(&instance.lock, &destination, &instance.path).map_err(
                    |_| {
                        format!(
                            "{error} The instance folder could not be restored. Check the library."
                        )
                    },
                )?;
                instance.config = previous;
                instance.save()?;
                return Err(error);
            }
        }
        self.changed();
        Ok(replacement)
    }
}

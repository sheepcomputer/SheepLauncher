use crate::platform_fs::{Metadata, MetadataExt, Snapshot};
use crate::{
    Engine, Reply,
    library::{read_file, rename_exclusive, safe_game},
    safe_name,
    settings::flag,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{ErrorKind, Read},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, atomic::AtomicBool},
};

mod files;
mod logs;
pub use logs::{LogEntry, LogFolders, LogListing, LogSelection, LogSnapshot, LogSource};
pub(crate) mod resources;
mod servers;
pub use servers::{
    SavedServer, ServerEdit, ServerList, ServerMove, ServerPolicy, ServerStatus, ServerStatusUpdate,
};
mod target;
pub use target::{ResourceTargets, TargetInstance};
#[cfg(test)]
mod tests;
mod types;
pub use types::*;
mod worlds;

#[derive(Default)]
pub(crate) struct ContentState {
    pub(crate) uploading: AtomicBool,
    pings: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

const MODS: &[&str] = &["mods", "coremods", "nilmods"];
const PACKS: &[&str] = &["resourcepacks", "shaderpacks", "texturepacks", "datapacks"];
const INVALID: &str = "The selected entry is missing, linked, or cannot be edited this way.";

fn valid_name(name: &str) -> bool {
    !name.starts_with('.') && name.len() <= 255 && safe_name(name)
}

fn selected<'a>(ids: impl IntoIterator<Item = &'a String>) -> Reply<Vec<&'a str>> {
    let mut seen = HashSet::new();
    let mut values = Vec::new();
    for name in ids {
        if values.len() == 64 || !valid_name(name) || !seen.insert(name) {
            return Err("Choose the content to edit.".into());
        }
        values.push(name.as_str());
    }
    if values.is_empty() {
        return Err("Choose the content to edit.".into());
    }
    Ok(values)
}

pub(crate) fn regular(meta: &Metadata) -> bool {
    meta.is_file() && meta.nlink() == 1
}

pub(crate) fn check_world(
    world: &Metadata,
    expected: &impl PartialEq<String>,
) -> Result<(), String> {
    if !world.is_dir() || expected != &format!("{}:{}", world.dev(), world.ino()) {
        return Err("The selected world changed. Refresh Worlds and try again.".into());
    }
    Ok(())
}

#[cfg(windows)]
pub fn entry_revision(entry: &fs::DirEntry) -> std::io::Result<String> {
    Ok(revision(&entry.path().linked_snapshot()?))
}

pub fn revision(meta: &Metadata) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{}",
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec()
    )
}

pub(crate) const SCREENSHOT_UPLOAD_LIMIT: usize = 8 * 1024 * 1024;

pub(crate) fn screenshot_revision(path: &Path, meta: &Metadata) -> Reply<String> {
    let stamp = revision(meta);
    if cfg!(windows) && meta.len() <= SCREENSHOT_UPLOAD_LIMIT as u64 {
        let bytes = read_bounded(path, SCREENSHOT_UPLOAD_LIMIT)?;
        return Ok(format!("{stamp}:{}", digest(&bytes)));
    }
    Ok(stamp)
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(crate) fn read_bounded(path: &Path, size: usize) -> Result<Vec<u8>, String> {
    let file = read_file(path, size as u64)?;
    let meta = file.snapshot().map_err(|e| e.to_string())?;
    if !regular(&meta) {
        return Err(INVALID.into());
    }
    let mut bytes = Vec::new();
    file.take(size as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > size {
        return Err("The file exceeds the size limit.".into());
    }
    Ok(bytes)
}

fn picker_path(text: &str) -> Result<PathBuf, String> {
    let path = Path::new(text);
    if !path.is_absolute()
        || text.contains('\0')
        || path.components().any(|c| c == Component::ParentDir)
    {
        return Err("Choose an absolute local path.".into());
    }
    #[cfg(target_os = "macos")]
    let path = if path.starts_with("/tmp") || path.starts_with("/var") {
        Path::new("/private").join(path.strip_prefix("/").unwrap())
    } else {
        path.to_owned()
    };
    let path = path.components().collect::<PathBuf>();
    if path.canonicalize().ok().as_ref() != Some(&path) || path.is_symlink() {
        return Err(INVALID.into());
    }
    Ok(path)
}

fn folder(root: &Path, relative: &Path, create: bool) -> Result<PathBuf, String> {
    use crate::platform_fs as native;
    let error = "Could not open a content folder without following links.";
    let mut parent = Some(native::open_directory(root).map_err(|_| error)?);
    let mut path = root.to_path_buf();
    for part in relative.components() {
        let Component::Normal(name) = part else {
            return Err("Invalid content folder.".into());
        };
        if !name
            .to_str()
            .is_some_and(|s| safe_name(s) && s.len() <= 255)
        {
            return Err("Invalid content folder.".into());
        }
        path.push(name);
        let Some(current) = parent else { continue };
        parent = match native::directory_at(&current, name) {
            Ok(next) => Some(next),
            Err(e) if e.kind() == ErrorKind::NotFound && !create => None,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                native::mkdir_at(&current, name).map_err(|_| error)?;
                Some(native::directory_at(&current, name).map_err(|_| error)?)
            }
            Err(_) => return Err(error.into()),
        };
    }
    Ok(path)
}

fn names(path: &Path) -> Result<Vec<String>, String> {
    let mut entries = Vec::new();
    let dir = match fs::read_dir(path) {
        Ok(dir) => dir,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(entries),
        Err(_) => return Err("Could not read the content folder.".into()),
    };
    for item in dir {
        if let Ok(name) = item.map_err(|e| e.to_string())?.file_name().into_string() {
            entries.push(name);
        }
    }
    entries.sort_by_cached_key(|name| name.to_lowercase());
    Ok(entries)
}

pub(crate) fn allowed(section: &str, name: &str, meta: &Metadata) -> bool {
    if !valid_name(name) {
        return false;
    }
    if meta.is_dir() {
        return section == "worlds" || MODS.contains(&section) || PACKS.contains(&section);
    }
    if !regular(meta) {
        return false;
    }
    let lower = name
        .strip_suffix(".disabled")
        .unwrap_or(name)
        .to_ascii_lowercase();
    if MODS.contains(&section) {
        [".jar", ".zip", ".litemod", ".nilmod"]
            .iter()
            .any(|ext| lower.ends_with(ext))
    } else if PACKS.contains(&section) {
        lower.ends_with(".zip")
    } else if section == "screenshots" {
        screenshot(name)
    } else {
        false
    }
}

pub(crate) fn screenshot(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    valid_name(name)
        && [".png", ".jpg", ".jpeg"]
            .iter()
            .any(|ext| lower.ends_with(ext))
}

fn entry(path: &Path, name: &str, meta: &Metadata, toggle: bool) -> ContentItem {
    let name_display = if toggle {
        name.strip_suffix(".disabled").unwrap_or(name)
    } else {
        name
    };
    ContentItem {
        id: name.to_owned(),
        revision: revision(meta),
        name: name_display.to_owned(),
        path: path.join(name),
        enabled: name_display == name,
        can_toggle: toggle,
        kind: if meta.is_dir() { "directory" } else { "file" },
        size: meta.len(),
        modified: meta.mtime().saturating_mul(1000),
        ..Default::default()
    }
}

impl Engine {
    fn content_path(
        &self,
        instance: &Path,
        section: &str,
        world: Option<&WorldSelection>,
        create: bool,
    ) -> Result<PathBuf, String> {
        let game = safe_game(instance)?;
        let game = folder(
            instance,
            Path::new(game.file_name().ok_or("Invalid content folder.")?),
            create,
        )?;
        let relative = match section {
            "worlds" => PathBuf::from("saves"),
            "datapacks" if let Some(selected) = world => {
                let world = selected.id.as_str();
                if !valid_name(world) {
                    return Err("Choose a readable world for these data packs.".into());
                }
                let location = folder(&game, &Path::new("saves").join(world), false)?;
                check_world(
                    &location.linked_snapshot().map_err(|_| INVALID)?,
                    &selected.identity,
                )?;
                worlds::read_world(&location)
                    .map_err(|_| "Choose a readable world for these data packs.")?;
                Path::new("saves").join(world).join("datapacks")
            }
            "datapacks" => {
                let config = self.effective_settings(instance)?;
                let value = &config["GlobalDataPacksPath"];
                if value.is_empty() {
                    PathBuf::from("datapacks")
                } else {
                    PathBuf::from(value)
                }
            }
            _ => PathBuf::from(section),
        };
        folder(&game, &relative, create)
    }

    pub(crate) fn pack_support(&self, instance: &Path) -> Result<(bool, bool), String> {
        Ok(self.local_profile(instance).pack_support())
    }
}

impl crate::library::Profile {
    pub(crate) fn pack_support(&self) -> (bool, bool) {
        if self.traits.contains("texturepacks") {
            return (false, true);
        }
        if self.traits.contains("no-texturepacks") {
            return (false, false);
        }
        historical_pack_support(&self.version)
    }
}

pub(crate) fn historical_pack_support(version: &str) -> (bool, bool) {
    if version.is_empty() || !safe_name(version) {
        return (false, false);
    }
    let compare = crate::metadata::Profile::compare_versions;
    if version.starts_with("b1.")
        || (version.starts_with("a1.") && !compare(&version[1..], "1.2.2").is_lt())
        || (version.starts_with("1.") && compare(version, "1.6").is_lt())
        || version.starts_with("11w")
        || version.starts_with("12w")
        || version
            .strip_prefix("13w")
            .and_then(|v| v.get(..2))
            .and_then(|v| v.parse::<u32>().ok())
            .is_some_and(|v| v <= 23)
    {
        return (false, true);
    }
    if version.starts_with(['a', 'c'])
        || ["inf-", "in-", "rd-"]
            .iter()
            .any(|prefix| version.starts_with(prefix))
    {
        return (false, false);
    }
    (true, false)
}

impl Engine {
    pub fn list_content(&self, folder: ContentFolder) -> Reply<ContentListing> {
        self.content_for(self.editor_id()?, &folder)
    }

    pub(crate) fn content_for(&self, id: &str, folder: &ContentFolder) -> Reply<ContentListing> {
        let instance = self.instance(id)?;
        let section = folder.key();
        let path = self.content_path(
            &instance,
            section,
            folder.world(),
            *folder == ContentFolder::Screenshots,
        )?;
        match folder {
            ContentFolder::Worlds | ContentFolder::Screenshots => files::list(&path, section),
            _ => resources::list(self, &instance, &path, section),
        }
    }

    fn modify_content<T>(
        &self,
        folder: &ContentFolder,
        create: bool,
        change: impl FnOnce(&Path, &Path, &str) -> Reply<T>,
    ) -> Reply<T> {
        let _guard = self.library_mutation()?;
        let instance = self.locked_instance(self.editor_id()?)?;
        let section = folder.key();
        let path = self.content_path(&instance.path, section, folder.world(), create)?;
        let result = change(&instance.path, &path, section)?;
        self.changed();
        Ok(result)
    }

    pub fn edit_files(&self, (folder, edit): (ContentFolder, FileEdit)) -> Reply<Option<PathBuf>> {
        self.modify_content(
            &folder,
            matches!(edit, FileEdit::Add(_)),
            |instance, path, section| files::edit(self, instance, path, section, edit),
        )
    }
}

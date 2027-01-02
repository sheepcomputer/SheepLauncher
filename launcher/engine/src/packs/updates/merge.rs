use super::*;
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{content::resources::metadata::indexes, game_root};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

const INVALID: &str = "The installed override history is invalid.";
const UNSAFE: &str = "The instance is unavailable, running, or contains links or special files.";
const BAD_PATH: &str = "Invalid path in the override history.";
const LOCAL_EDIT: &str = "Local files changed during the update. Review the pack again.";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Entry {
    identity: (u64, u64),
    len: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    // Windows can coalesce change timestamps even after restoring the original mtime.
    #[cfg(windows)]
    contents: Option<[u8; 32]>,
}

type Tree = BTreeMap<PathBuf, Entry>;

pub(super) fn snapshot(root: &Path, cancel: &dyn Fn() -> bool) -> Result<Tree, String> {
    fn walk(
        root: &Path,
        tree: &mut Tree,
        depth: usize,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        if cancel() {
            return Err(CANCELLED.into());
        }
        let m = root.linked_snapshot().map_err(|_| UNSAFE)?;
        if depth > 128 || (!m.is_file() && !m.is_dir()) || (m.is_file() && m.nlink() != 1) {
            return Err(UNSAFE.into());
        }
        tree.insert(
            root.to_owned(),
            Entry {
                identity: (m.dev(), m.ino()),
                len: m.len(),
                modified: (m.mtime(), m.mtime_nsec()),
                changed: (m.ctime(), m.ctime_nsec()),
                #[cfg(windows)]
                contents: if m.is_file() {
                    let file = read_file(root, m.len()).map_err(|_| LOCAL_EDIT)?;
                    Some(hash_contents::<Sha256>(file, cancel)?.into())
                } else {
                    None
                },
            },
        );
        if m.is_dir() {
            for item in fs::read_dir(root).map_err(|_| UNSAFE)? {
                walk(&item.map_err(|_| UNSAFE)?.path(), tree, depth + 1, cancel)?;
            }
        }
        Ok(())
    }
    let mut tree = BTreeMap::new();
    walk(root, &mut tree, 0, cancel)?;
    Ok(tree)
}

fn safe(path: &str) -> Result<bool, String> {
    if path.is_empty() || path.contains(['\\', ':', '\0']) || !path.split('/').all(safe_name) {
        return Err(BAD_PATH.into());
    }
    Ok(!path
        .split('/')
        .next()
        .unwrap()
        .eq_ignore_ascii_case("saves"))
}

fn key(path: &str) -> String {
    path.nfc().flat_map(char::to_lowercase).collect()
}

// Override and sidecar decisions are keyed by archive paths on every platform.
fn relative_key(relative: &Path) -> String {
    let path = relative.to_string_lossy();
    #[cfg(windows)]
    let path = path.replace('\\', "/");
    key(&path)
}

fn digest<D: Digest>(root: &Path, path: &str, cancel: &dyn Fn() -> bool) -> Result<String, String> {
    let file = files::child(root, path)?;
    if file.try_exists().is_ok_and(|found| !found) {
        return Ok(String::new());
    }
    let file = read_file(&file, u64::MAX)
        .map_err(|_| format!("Could not compare the pack file {path}."))?;
    Ok(hex::encode(hash_contents::<D>(file, cancel)?))
}

fn history(
    root: &Path,
    incoming: Option<&BTreeMap<String, String>>,
) -> Result<BTreeMap<String, String>, String> {
    let dir = root.join("mrpack");
    if dir.is_symlink() {
        return Err(UNSAFE.into());
    }
    let baseline = dir.join("override-hashes.json");
    let exists = baseline.exists();
    let mut hashes = if exists {
        let file = read_file(&baseline, 64 * 1024 * 1024)?;
        serde_json::from_reader::<_, BTreeMap<String, String>>(file).map_err(|_| INVALID)?
    } else {
        BTreeMap::new()
    };
    if let Some(new) = incoming {
        for name in ["overrides.txt", "client-overrides.txt"] {
            let path = dir.join(name);
            if !path.exists() {
                continue;
            }
            let mut list = String::new();
            read_file(&path, 64 * 1024 * 1024)?
                .read_to_string(&mut list)
                .map_err(|_| INVALID)?;
            for file in list.lines().filter(|s| !s.is_empty()) {
                if !exists || new.contains_key(file) {
                    hashes.entry(file.to_owned()).or_default();
                }
            }
        }
    }
    Ok(hashes)
}

#[derive(Default)]
pub(super) struct Changes {
    keep: HashSet<String>,
    remove: HashSet<String>,
}

impl Engine {
    pub(super) fn review_overrides(
        &self,
        interactive: bool,
        original: &Path,
        incoming: &Path,
        reused: &HashSet<String>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Changes, String> {
        let new = history(incoming, None)?;
        let previous = history(original, Some(&new))?;
        let paths = previous.keys().chain(new.keys()).collect::<BTreeSet<_>>();
        let mut seen = HashSet::new();
        let current = game_root(original);
        let staged = game_root(incoming);
        let mut changes = Changes::default();
        let mut observed = Vec::new();
        let mut choices = vec![];
        for path in paths {
            if !safe(path)? {
                continue;
            }
            if !seen.insert(key(path)) {
                return Err(format!(
                    "The pack contains conflicting override paths for {path}."
                ));
            }
            if cancel() {
                return Err(CANCELLED.into());
            }
            if !new.contains_key(path) && reused.contains(&key(path)) {
                continue;
            }
            let local = digest::<Sha256>(&current, path, cancel)?;
            let next = match new.get(path) {
                Some(value) => value.clone(),
                None => digest::<Sha256>(&staged, path, cancel)?,
            };
            let before = previous.get(path).map(String::as_str).unwrap_or("");
            let unknown = previous.contains_key(path)
                && (before.len() != 64 || !before.bytes().all(|b| b.is_ascii_hexdigit()));
            if previous.contains_key(path) {
                changes.remove.insert(path.clone());
            }
            if local != next && (unknown || local != before) {
                if !unknown && next == before {
                    changes.keep.insert(key(path));
                } else {
                    let action = if next.is_empty() {
                        "Delete"
                    } else if local.is_empty() {
                        "Restore"
                    } else {
                        "Replace"
                    };
                    choices.push((path, format!("{action}: {path}")));
                }
            }
            observed.push((path, local));
        }
        if !choices.is_empty() {
            if !interactive {
                return Err("Review local changes before updating this pack.".into());
            }
            let rows = choices
                .iter()
                .map(|(_, label)| label.clone())
                .collect::<Vec<_>>();
            let selected = self
                .pack_selection(PackPromptKind::Overrides, &rows, cancel)?
                .into_iter()
                .collect::<HashSet<_>>();
            for (path, label) in choices {
                if !selected.contains(&label) {
                    changes.keep.insert(key(path));
                }
            }
        }
        for (path, expected) in observed {
            if digest::<Sha256>(&current, path, cancel)? != expected {
                return Err(LOCAL_EDIT.into());
            }
        }
        Ok(changes)
    }
}

fn copy_tree(
    source: &Path,
    destination: &Path,
    prefix: &Path,
    keep: &HashSet<String>,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    let metadata = source.linked_snapshot().map_err(|_| UNSAFE)?;
    if !metadata.is_dir() || destination.is_symlink() {
        return Err(UNSAFE.into());
    }
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        if cancel() {
            return Err(CANCELLED.into());
        }
        let entry = entry.map_err(|e| e.to_string())?;
        let relative = prefix.join(entry.file_name());
        if !keep.is_empty() && keep.contains(&relative_key(&relative)) {
            continue;
        }
        let src = entry.path();
        let dest = destination.join(entry.file_name());
        let meta = src.linked_snapshot().map_err(|_| UNSAFE)?;
        if meta.is_dir() {
            copy_tree(&src, &dest, &relative, keep, cancel)?;
        } else if meta.is_file() && meta.nlink() == 1 && !dest.is_symlink() {
            let input = read_file(&src, u64::MAX)?;
            let mut file = NamedTempFile::new_in(destination).map_err(|e| e.to_string())?;
            crate::archive::fs::copy_regular(input, &mut file, cancel)?;
            file.as_file()
                .set_permissions(meta.permissions())
                .map_err(|e| e.to_string())?;
            file.persist(&dest).map_err(|e| e.error.to_string())?;
        } else {
            return Err(UNSAFE.into());
        }
    }
    Ok(())
}

fn remove_file(game: &Path, path: &str, keep: &HashSet<String>) -> Result<(), String> {
    if !safe(path)? || keep.contains(&key(path)) {
        return Ok(());
    }
    let file = files::child(game, path)?;
    if file.is_file() {
        fs::remove_file(file)
            .map_err(|_| "Could not replace a file from the installed modpack.")?;
    }
    Ok(())
}

fn reconcile_mod_metadata(
    game: &Path,
    incoming: &Path,
    old: &BTreeMap<String, String>,
    new: &BTreeMap<String, String>,
    keep: &mut HashSet<String>,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    let mut existing = HashSet::new();
    let mods = files::child(game, "mods")?;
    for entry in indexes(&mods, "mods", false)? {
        if cancel() {
            return Err(CANCELLED.into());
        }
        let name = entry
            .filename
            .strip_suffix(".disabled")
            .unwrap_or(&entry.filename);
        let enabled = format!("mods/{name}");
        let disabled = format!("{enabled}.disabled");
        let changed = [&enabled, &disabled].into_iter().any(|path| {
            old.get(path).is_some_and(|hash| {
                new.get(path) != Some(hash) && entry.hash.eq_ignore_ascii_case(hash)
            })
        });
        if changed
            && !entry.curseforge
            && entry.locked
            && entry.hash_format.eq_ignore_ascii_case("sha512")
            && !game.join(&enabled).exists()
            && !game.join(&disabled).exists()
        {
            fs::remove_file(&entry.path).map_err(|_| LOCAL_EDIT)?;
        } else {
            existing.insert(key(name));
        }
    }
    let incoming_mods = files::child(incoming, "mods")?;
    let folder = incoming_mods.join(".index");
    if folder.is_dir() && !folder.is_symlink() {
        for item in fs::read_dir(folder).map_err(|_| UNSAFE)? {
            if cancel() {
                return Err(CANCELLED.into());
            }
            let path = item.map_err(|_| UNSAFE)?.path();
            let relative = path.strip_prefix(incoming).map_err(|_| BAD_PATH)?;
            if game.join(relative).linked_snapshot().is_ok() {
                keep.insert(relative_key(relative));
            }
        }
    }
    for entry in indexes(&incoming_mods, "mods", false)? {
        if cancel() {
            return Err(CANCELLED.into());
        }
        let relative = entry.path.strip_prefix(incoming).map_err(|_| BAD_PATH)?;
        let name = entry
            .filename
            .strip_suffix(".disabled")
            .unwrap_or(&entry.filename);
        let enabled = format!("mods/{name}");
        if existing.contains(&key(name))
            || keep.contains(&key(&enabled))
            || keep.contains(&key(&format!("{enabled}.disabled")))
        {
            keep.insert(relative_key(relative));
        }
    }
    Ok(())
}

pub(super) fn assemble(
    original: &Path,
    incoming: &Path,
    staged: &Path,
    changes: &Changes,
    old: &BTreeMap<String, String>,
    new: &BTreeMap<String, String>,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    copy_tree(original, staged, Path::new(""), &HashSet::new(), cancel)?;
    let game = game_root(staged);
    let downloaded = game_root(incoming);
    for (path, hash) in old {
        if cancel() {
            return Err(CANCELLED.into());
        }
        if new.get(path) == Some(hash) {
            continue;
        }
        let enabled = path.strip_suffix(".disabled").unwrap_or(path);
        for variant in [enabled.to_owned(), format!("{enabled}.disabled")] {
            if digest::<sha2::Sha512>(&game, &variant, cancel)? == *hash {
                remove_file(&game, &variant, &changes.keep)?;
            }
        }
    }
    for path in &changes.remove {
        if cancel() {
            return Err(CANCELLED.into());
        }
        remove_file(&game, path, &changes.keep)?;
    }
    for (path, hash) in new {
        if cancel() {
            return Err(CANCELLED.into());
        }
        if old.get(path) == Some(hash) {
            continue;
        }
        let enabled = path.strip_suffix(".disabled").unwrap_or(path);
        for variant in [enabled.to_owned(), format!("{enabled}.disabled")] {
            if changes.keep.contains(&key(&variant))
                && files::child(&downloaded, &variant)?.is_file()
            {
                continue;
            }
            if files::child(&game, &variant)?.linked_snapshot().is_ok() {
                return Err(LOCAL_EDIT.into());
            }
        }
    }
    let mut keep = changes.keep.clone();
    reconcile_mod_metadata(&game, &downloaded, old, new, &mut keep, cancel)?;
    copy_tree(&downloaded, &game, Path::new(""), &keep, cancel)?;
    fs::remove_dir_all(staged.join("mrpack")).map_err(|_| NO_INDEX)?;
    fs::rename(incoming.join("mrpack"), staged.join("mrpack")).map_err(|e| e.to_string())?;
    fs::rename(incoming.join("mmc-pack.json"), staged.join("mmc-pack.json"))
        .map_err(|e| e.to_string())?;
    let cfg = read_config(&incoming.join("instance.cfg"))?;
    save_managed(
        staged,
        "modrinth",
        get(&cfg, "ManagedPackID"),
        get(&cfg, "ManagedPackName"),
        get(&cfg, "ManagedPackVersionID"),
        get(&cfg, "ManagedPackVersionName"),
    )
}

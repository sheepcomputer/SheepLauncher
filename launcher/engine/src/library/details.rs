use super::{digest, read_file, safe_game};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{Engine, Reply, read_config};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const NOTE_READ: usize = 2 * 1024 * 1024;
const NOTE_WRITE: usize = 1024 * 1024 - 4096;

fn entries(path: &Path, directories: bool) -> Vec<String> {
    if path.is_symlink() {
        return Vec::new();
    }
    let mut names: Vec<_> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let kind = entry.file_type().ok()?;
            (!name.starts_with('.')
                && if directories {
                    kind.is_dir()
                } else {
                    kind.is_file()
                })
            .then_some(name)
        })
        .collect();
    names.sort_by_cached_key(|s| s.to_lowercase());
    names
}

fn latest_log(game: &Path) -> Option<String> {
    let logs = game.join("logs");
    if logs.is_symlink() {
        return None;
    }
    let mut file = read_file(&logs.join("latest.log"), u64::MAX).ok()?;
    let meta = file.snapshot().ok()?;
    if meta.nlink() != 1 {
        return None;
    }
    let limit = 256 * 1024;
    file.seek(SeekFrom::Start(meta.len().saturating_sub(limit)))
        .ok()?;
    let mut data = Vec::new();
    file.take(limit).read_to_end(&mut data).ok()?;
    let mut text = String::from_utf8_lossy(&data).into_owned();
    text.retain(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'));
    Some(text)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModSummary {
    pub name: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceNotes {
    pub text: String,
    pub revision: String,
}

pub struct InstanceDetails {
    pub notes: Option<InstanceNotes>,
    pub latest_log: String,
    pub mods: Vec<ModSummary>,
    pub worlds: Vec<String>,
    pub screenshots: Vec<String>,
}

impl Engine {
    pub fn latest_instance_log(&self, _: ()) -> Reply<String> {
        let path = self.instance(self.editor_id()?)?;
        Ok(latest_log(&safe_game(&path)?).unwrap_or_default())
    }

    pub fn instance_details(&self, _: ()) -> Reply<InstanceDetails> {
        let id = self.editor_id()?;
        let path = self.instance(id)?;
        let game = safe_game(&path)?;
        let mut config = read_config(&path.join("instance.cfg"))?;
        self.check_editor(id, &path, &config)?;
        let text = config.remove("notes").unwrap_or_default();
        let notes = (text.len() <= NOTE_READ).then(|| InstanceNotes {
            revision: digest(text.as_bytes()),
            text,
        });
        let mods: Vec<_> = entries(&game.join("mods"), false)
            .into_iter()
            .filter_map(|name| {
                let enabled = !name.ends_with(".disabled");
                let base = name.strip_suffix(".disabled").unwrap_or(&name);
                let suffix = base.rsplit_once('.')?.1.to_ascii_lowercase();
                matches!(suffix.as_str(), "jar" | "zip" | "litemod")
                    .then_some(ModSummary { name, enabled })
            })
            .take(128)
            .collect();
        let saves = game.join("saves");
        let worlds: Vec<_> = entries(&saves, true)
            .into_iter()
            .filter(|name| {
                saves
                    .join(name)
                    .join("level.dat")
                    .linked_snapshot()
                    .is_ok_and(|m| m.is_file())
            })
            .take(128)
            .collect();
        let screenshots: Vec<_> = entries(&game.join("screenshots"), false)
            .into_iter()
            .filter(|name| {
                name.rsplit_once('.').is_some_and(|(_, suffix)| {
                    matches!(
                        suffix.to_ascii_lowercase().as_str(),
                        "png" | "jpg" | "jpeg" | "gif" | "webp"
                    )
                })
            })
            .take(128)
            .collect();
        Ok(InstanceDetails {
            notes,
            mods,
            worlds,
            screenshots,
            latest_log: latest_log(&game).unwrap_or_default(),
        })
    }

    pub fn save_notes(&self, mut update: InstanceNotes) -> Reply<InstanceNotes> {
        let _guard = self.library_mutation()?;
        let mut instance = self.locked_instance(self.editor_id()?)?;
        if update.text.len() > NOTE_WRITE || update.text.contains('\0') {
            return Err(
                "The notes contain unsupported characters or exceed the save size limit.".into(),
            );
        }
        let file = instance.path.join("instance.cfg");
        let before = super::config_snapshot(&file)
            .map_err(|_| "Could not read the instance configuration.")?;
        let saved = instance
            .config
            .get("notes")
            .map(String::as_str)
            .unwrap_or_default();
        if saved.len() > NOTE_READ {
            return Err("These notes are too large to edit safely.".into());
        }
        if update.revision != digest(saved.as_bytes()) {
            return Err("The saved notes changed outside this editor. Reopen the instance before editing them.".into());
        }
        if crate::storage::parse_config(std::str::from_utf8(&before).map_err(|e| e.to_string())?)?
            != instance.config
            || super::config_snapshot(&file)
                .map_err(|_| "Could not read the instance configuration.")?
                != before
        {
            return Err(
                "The instance configuration changed. Reopen the instance before saving.".into(),
            );
        }
        update.revision = digest(update.text.as_bytes());
        instance.config.insert("notes".into(), update.text.clone());
        instance.save()?;
        self.changed();
        Ok(update)
    }
}

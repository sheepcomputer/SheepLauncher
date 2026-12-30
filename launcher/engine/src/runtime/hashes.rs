use super::{Config, java_folder};
use std::collections::BTreeMap;

const ACTIVE: &str = "AutomaticJavaHashes";
const FOLDERS: &str = "AutomaticJavaHashFolders";

#[derive(serde::Deserialize, serde::Serialize)]
struct Folders {
    active: String,
    other: BTreeMap<String, String>,
}

impl Folders {
    fn read(config: &Config) -> Result<Self, String> {
        match config.get(FOLDERS) {
            Some(raw) => serde_json::from_str(raw)
                .map_err(|_| "Could not read the managed Java folder history.".into()),
            None => Ok(Self {
                active: java_folder(config).to_owned(),
                other: BTreeMap::new(),
            }),
        }
    }

    fn select(&mut self, config: &mut Config) {
        let selected = java_folder(config);
        if self.active == selected {
            return;
        }
        let previous = std::mem::replace(&mut self.active, selected.to_owned());
        if let Some(hashes) = config.remove(ACTIVE) {
            self.other.insert(previous, hashes);
        }
        if let Some(hashes) = self.other.remove(&self.active) {
            config.insert(ACTIVE.into(), hashes);
        }
    }

    fn store(self, config: &mut Config) -> Result<(), String> {
        if self.other.is_empty() && !config.contains_key(ACTIVE) {
            config.remove(FOLDERS);
        } else {
            config.insert(
                FOLDERS.into(),
                serde_json::to_string(&self).map_err(|e| e.to_string())?,
            );
        }
        Ok(())
    }
}

pub(super) fn current(config: &Config) -> Option<String> {
    let mut folders = Folders::read(config).ok()?;
    let selected = java_folder(config);
    if folders.active == selected {
        config.get(ACTIVE).cloned()
    } else {
        folders.other.remove(selected)
    }
}

pub(crate) fn switch_folder(original: &Config, config: &mut Config) -> Result<(), String> {
    let mut folders = Folders::read(original)?;
    folders.select(config);
    folders.store(config)
}

#[cfg(target_os = "macos")]
pub(crate) fn rename_folder(config: &mut Config, old: &str, new: &str) -> Result<(), String> {
    if !config.contains_key(FOLDERS) {
        return Ok(());
    }
    let mut folders = Folders::read(config)?;
    if folders.active == new || folders.other.contains_key(new) {
        return Err("The moved Java folder conflicts with existing hash history.".into());
    }
    if folders.active == old {
        folders.active = new.into();
    } else if let Some(hashes) = folders.other.remove(old) {
        folders.other.insert(new.into(), hashes);
    }
    folders.store(config)
}

pub(super) fn save(
    config: &mut Config,
    hashes: serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    let mut folders = Folders::read(config)?;
    folders.select(config);
    if hashes.is_empty() {
        config.remove(ACTIVE);
    } else {
        config.insert(ACTIVE.into(), serde_json::Value::Object(hashes).to_string());
    }
    folders.store(config)
}

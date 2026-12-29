use super::{config_snapshot, valid_label};
use crate::{
    Engine, Reply,
    storage::documents::{Directory, Revision},
};
use serde_json::{Map, Value, json};
use std::io::ErrorKind;
use std::path::Path;

const GROUPS: &str = "instgroups.json";
const STALE: &str = "The groups changed on disk. Try again.";

fn group_directory(root: &Path) -> Reply<Directory> {
    Directory::open(root, STALE, "Invalid instance group file.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::identity;

    #[test]
    fn group_assignment_rejects_a_newer_file_before_running_followup_writes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let path = engine.data.join(GROUPS);
        let mut initial = engine.group_update().unwrap();
        initial.groups.assign("Seed", "Pasture");
        initial.save().unwrap();
        let mut stale = engine.group_update().unwrap();
        stale.groups.assign("Seed", "");
        stale.groups.assign("Twin", "Pasture");
        let mut later = engine.group_update().unwrap();
        later.groups.assign("Seed", "Hills");
        later.groups.assign("Other", "Pasture");
        later.save().unwrap();
        let before = std::fs::read(&path).unwrap();
        let existing = identity(&path.metadata().unwrap());
        let result =
            stale.save_then(|| panic!("Cannot publish preferences after a stale group write"));
        assert!(result.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(identity(&path.metadata().unwrap()), existing);

        let mut retry = engine.group_update().unwrap();
        retry.groups.assign("Twin", "Pasture");
        assert!(
            retry
                .save_then(|| Err("preferences failed".into()))
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let mut final_edit = engine.group_update().unwrap();
        final_edit.groups.assign("Twin", "Pasture");
        final_edit.save().unwrap();
        let groups = engine.read_groups().unwrap();
        assert_eq!(groups.group_of("Seed"), "Hills");
        assert_eq!(groups.group_of("Other"), "Pasture");
        assert_eq!(groups.group_of("Twin"), "Pasture");
    }

    #[test]
    fn publication_preserves_late_creation_and_identical_replacement() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let file = group_directory(&root).unwrap();
        let path = root.join(GROUPS);
        for existing in [false, true] {
            let previous = file.read(GROUPS).unwrap();
            assert_eq!(previous.is_some(), existing);
            if existing {
                std::fs::remove_file(&path).unwrap();
            }
            std::fs::write(&path, b"original").unwrap();
            let replacement = identity(&path.metadata().unwrap());
            assert!(file.publish(GROUPS, previous.as_ref(), b"updated").is_err());
            assert_eq!(identity(&path.metadata().unwrap()), replacement);
            assert_eq!(std::fs::read(&path).unwrap(), b"original");
            assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupChange {
    Create(String),
    Rename { from: String, to: String },
    Remove(String),
    Icon { name: String, key: String },
    Assign { instance: String, group: String },
}

impl GroupChange {
    fn normalize(&mut self) -> Result<(), String> {
        let name = |name: &mut String| -> Result<(), String> {
            *name = valid_label(name, false)
                .ok_or("Enter a valid group name.")?
                .to_owned();
            Ok(())
        };
        match self {
            Self::Create(group) | Self::Remove(group) | Self::Icon { name: group, .. } => {
                name(group)
            }
            Self::Rename { from, to } => {
                name(from)?;
                name(to)
            }
            Self::Assign { group, .. } => {
                *group = valid_label(group, true).ok_or("Invalid group.")?.to_owned();
                Ok(())
            }
        }
    }
}

pub(super) struct Groups(Value);

impl Groups {
    fn empty() -> Self {
        Self(json!({"formatVersion":"1","groups":{}}))
    }

    fn entries(&self) -> &Map<String, Value> {
        self.0["groups"].as_object().unwrap()
    }

    fn entries_mut(&mut self) -> &mut Map<String, Value> {
        self.0["groups"].as_object_mut().unwrap()
    }

    pub(super) fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = self.entries().keys().cloned().collect();
        names.sort_unstable_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        names
    }

    pub(super) fn icons(&self) -> std::collections::BTreeMap<String, String> {
        let mut icons = std::collections::BTreeMap::new();
        for (name, group) in self.entries() {
            if let Some(key) = group["icon"].as_str().filter(|s| !s.is_empty()) {
                icons.insert(name.clone(), key.to_owned());
            }
        }
        icons
    }

    pub(super) fn group_of(&self, id: &str) -> &str {
        self.entries()
            .iter()
            .filter_map(|(name, group)| {
                group["instances"]
                    .as_array()?
                    .iter()
                    .any(|v| v == id)
                    .then_some(name.as_str())
            })
            .max_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()))
            .unwrap_or_default()
    }

    fn add(&mut self, name: &str) {
        self.entries_mut()
            .entry(name)
            .or_insert_with(|| json!({"icon":"","hidden":false,"instances":[]}));
    }

    pub(super) fn assign(&mut self, id: &str, name: &str) {
        for group in self.entries_mut().values_mut() {
            if let Some(ids) = group["instances"].as_array_mut() {
                ids.retain(|v| v != id);
            }
        }
        if !name.is_empty() {
            self.add(name);
            let ids = self.0["groups"][name]["instances"].as_array_mut().unwrap();
            ids.push(json!(id));
            ids.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
        }
    }
}

pub(super) struct GroupUpdate<'a> {
    engine: &'a Engine,
    file: Directory,
    original: Option<Revision>,
    pub(super) groups: Groups,
}

impl GroupUpdate<'_> {
    pub(super) fn save(self) -> Reply<()> {
        self.save_then(|| Ok(()))
    }

    pub(super) fn save_then(self, save: impl FnOnce() -> Reply<()>) -> Reply<()> {
        let Self {
            engine,
            file,
            original,
            groups,
        } = self;
        let updated = serde_json::to_vec_pretty(&groups.0).map_err(|e| e.to_string())?;
        let published = file.publish(GROUPS, original.as_ref(), &updated)?;
        if let Err(error) = save() {
            let restored = match original {
                Some(previous) => file
                    .publish(GROUPS, Some(&published), &previous.bytes)
                    .map(|_| ()),
                None => file.remove(GROUPS, &published),
            };
            if let Err(failure) = restored {
                engine.changed();
                return Err(format!(
                    "{error} Could not restore the previous groups. {failure} Check the library before retrying."
                ));
            }
            return Err(error);
        }
        Ok(())
    }
}

impl Engine {
    fn group_snapshot(&self) -> Reply<Option<Vec<u8>>> {
        let file = self.data.join(GROUPS);
        if file
            .symlink_metadata()
            .is_err_and(|e| e.kind() == ErrorKind::NotFound)
        {
            return Ok(None);
        }
        config_snapshot(&file).map(Some)
    }

    pub(super) fn read_groups(&self) -> Reply<Groups> {
        Self::parse_groups(self.group_snapshot()?.as_deref())
    }

    pub(super) fn listing_groups(&self) -> Groups {
        let Ok(Some(snapshot)) = self.group_snapshot() else {
            return Groups::empty();
        };
        let Some(mut groups) = Self::group_document(&snapshot) else {
            return Groups::empty();
        };
        groups.entries_mut().retain(|name, group| {
            if name.is_empty() {
                return false;
            }
            let Some(ids) = group.get_mut("instances").and_then(Value::as_array_mut) else {
                return false;
            };
            ids.retain(Value::is_string);
            true
        });
        groups
    }

    fn group_document(input: &[u8]) -> Option<Groups> {
        let document: Value = serde_json::from_slice(input).ok()?;
        if !(document["formatVersion"] == "1" || document["formatVersion"] == 1)
            || !document["groups"].is_object()
        {
            return None;
        }
        Some(Groups(document))
    }

    fn parse_groups(input: Option<&[u8]>) -> Reply<Groups> {
        let Some(input) = input else {
            return Ok(Groups::empty());
        };
        let groups = Self::group_document(input).ok_or("Invalid instance group file.")?;
        if !groups.entries().iter().all(|(name, group)| {
            !name.is_empty()
                && group["instances"]
                    .as_array()
                    .is_some_and(|ids| ids.iter().all(Value::is_string))
        }) {
            return Err("Invalid instance group file.".into());
        }
        Ok(groups)
    }

    pub(super) fn group_update(&self) -> Reply<GroupUpdate<'_>> {
        let file = group_directory(&self.data)?;
        let original = file.read(GROUPS)?;
        let groups =
            Self::parse_groups(original.as_ref().map(|revision| revision.bytes.as_slice()))?;
        Ok(GroupUpdate {
            engine: self,
            file,
            original,
            groups,
        })
    }

    pub fn edit_group(&self, change: GroupChange) -> Reply<GroupChange> {
        self.edit_group_and_save((change, |_| Ok(())))
    }

    pub fn edit_group_and_save<F>(&self, (mut change, save): (GroupChange, F)) -> Reply<GroupChange>
    where
        F: FnOnce(&GroupChange) -> Reply<()>,
    {
        change.normalize()?;
        let _guard = self.library_mutation()?;

        let _instance = match &change {
            GroupChange::Assign { instance, .. } => Some(self.locked_instance(instance)?),
            _ if self.library.creating.try_lock().is_err() => {
                return Err(
                    "Wait for the new instance to finish staging before editing groups.".into(),
                );
            }
            _ => None,
        };
        let mut update = self.group_update()?;
        let groups = &mut update.groups;
        match &change {
            GroupChange::Create(name) => {
                if groups.entries().contains_key(name) {
                    return Err("A group with this name already exists.".into());
                }
                groups.add(name);
            }
            GroupChange::Rename { from, to } => {
                let entry = groups.entries_mut().remove(from).ok_or("Unknown group.")?;
                if from == to {
                    return Ok(change);
                }
                if groups.entries().contains_key(to) {
                    return Err("A group with this name already exists.".into());
                }
                groups.entries_mut().insert(to.clone(), entry);
            }
            GroupChange::Remove(name) => {
                groups.entries_mut().remove(name).ok_or("Unknown group.")?;
            }
            GroupChange::Icon { name, key } => {
                let group = groups.entries_mut().get_mut(name).ok_or("Unknown group.")?;
                if !key.is_empty() && !self.valid_icon(key) {
                    return Err("Choose a built-in or installed custom group icon.".into());
                }
                group["icon"] = json!(key);
            }
            GroupChange::Assign { instance, group } => groups.assign(instance, group),
        }
        update.save_then(|| save(&change))?;
        self.changed();
        Ok(change)
    }
}

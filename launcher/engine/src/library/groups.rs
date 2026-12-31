use super::{config_snapshot, valid_label};
use crate::platform_fs::Snapshot;
use crate::{
    Engine, Reply,
    storage::documents::{Directory, Revision},
};
use serde_json::{Map, Value, json};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const GROUPS: &str = "instgroups.json";
const STALE: &str = "The groups changed on disk. Try again.";

fn group_directory(root: &Path) -> Reply<Directory> {
    Directory::open(root, STALE, "Invalid instance group file.")
}

fn publish_legacy_groups(
    target: &Directory,
    source: &Directory,
    original: &Revision,
) -> Reply<Revision> {
    Engine::parse_groups(Some(&original.bytes))?;
    let staged = target.stage(original.bytes.clone())?;
    source.check(GROUPS, Some(original))?;
    staged.publish(GROUPS, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::identity;

    use crate::platform_fs::symlink;
    use std::fs;

    const LEGACY: &[u8] = br#"{
        "formatVersion":"1", "extra":42,
        "groups":{"Hill":{"icon":"grass","hidden":true,"instances":["Seed"],"extra":true}},
        "ungrouped":{"hidden":true}
    }"#;

    #[test]
    fn legacy_groups_migrate_only_from_the_configured_primary_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let data = root.join("data");
        let primary = data.join("library/primary");
        let secondary = data.join("library/secondary");
        fs::create_dir_all(primary.join("Seed")).unwrap();
        fs::create_dir_all(&secondary).unwrap();
        fs::write(primary.join("Seed/instance.cfg"), "InstanceType=OneSix\n").unwrap();
        fs::write(
            data.join("sheeplauncher.cfg"),
            "InstanceDir=library/primary\nAdditionalInstanceDirs=[\"library/secondary\"]\n",
        )
        .unwrap();
        let open = || Engine::open(data.clone(), root.clone()).unwrap().0;
        let target = data.join(GROUPS);
        fs::write(secondary.join(GROUPS), LEGACY).unwrap();
        assert!(open().load_library().unwrap().groups.is_empty());
        assert!(!target.exists());

        let source = primary.join(GROUPS);
        fs::write(&source, LEGACY).unwrap();
        let original = identity(&source.snapshot().unwrap());
        let engine = open();
        assert_eq!(fs::read(&target).unwrap(), LEGACY);
        assert_eq!(fs::read(&source).unwrap(), LEGACY);
        assert_eq!(identity(&source.snapshot().unwrap()), original);
        let library = engine.load_library().unwrap();
        assert_eq!(library.instances[0].group.as_deref(), Some("Hill"));
        assert_eq!(library.group_icons["Hill"], "grass");
        engine
            .edit_group(GroupChange::Create("New".into()))
            .unwrap();
        let saved = fs::read(&target).unwrap();
        let edited = identity(&target.snapshot().unwrap());
        assert_eq!(fs::read(&source).unwrap(), LEGACY);
        fs::write(&source, br#"{"formatVersion":1,"groups":{}}"#).unwrap();
        let library = open().load_library().unwrap();
        assert_eq!(library.groups, ["Hill", "New"]);
        assert_eq!(identity(&target.snapshot().unwrap()), edited);
        assert_eq!(fs::read(&target).unwrap(), saved);
    }

    #[test]
    fn legacy_groups_keep_partial_discovery_read_only() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let data = root.join("data");
        let primary = data.join("instances");
        fs::create_dir_all(&primary).unwrap();
        let source = primary.join(GROUPS);
        let damaged = br#"{"formatVersion":1,"groups":{"Hill":{"instances":["Seed"]},"Bad":null}}"#;
        fs::write(&source, damaged).unwrap();
        let (engine, _) = Engine::open(data.clone(), root).unwrap();
        assert_eq!(engine.listing_groups().group_of("Seed"), "Hill");
        assert_eq!(
            engine
                .edit_group(GroupChange::Create("New".into()))
                .unwrap_err(),
            "Invalid instance group file."
        );
        assert!(!data.join(GROUPS).exists());
        assert_eq!(fs::read(source).unwrap(), damaged);
    }

    #[test]
    fn legacy_groups_reject_links_oversized_inputs_and_existing_targets() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let data = root.join("data");
        let primary = data.join("instances");
        fs::create_dir_all(&primary).unwrap();
        let source = primary.join(GROUPS);
        let target = data.join(GROUPS);
        let outside = root.join("outside");
        fs::write(&outside, LEGACY).unwrap();
        let open = || Engine::open(data.clone(), root.clone()).unwrap().0;
        let check = || {
            let engine = open();
            assert!(engine.load_library().unwrap().groups.is_empty());
            assert!(
                engine
                    .edit_group(GroupChange::Create("New".into()))
                    .is_err()
            );
        };
        symlink(&outside, &source).unwrap();
        check();
        fs::remove_file(&source).unwrap();
        fs::hard_link(&outside, &source).unwrap();
        check();
        fs::remove_file(&source).unwrap();
        fs::File::create(&source)
            .unwrap()
            .set_len(16 * 1024 * 1024 + 1)
            .unwrap();
        check();
        fs::write(&source, b"{").unwrap();
        check();
        assert!(!target.exists());

        fs::write(&source, LEGACY).unwrap();
        fs::write(&target, b"{").unwrap();
        check();
        assert_eq!(fs::read(&target).unwrap(), b"{");
        fs::remove_file(&target).unwrap();
        for link in [&outside, &root.join("missing")] {
            symlink(link, &target).unwrap();
            check();
            assert_eq!(fs::read_link(&target).unwrap(), *link);
            fs::remove_file(&target).unwrap();
        }
        assert_eq!(fs::read(&outside).unwrap(), LEGACY);
    }

    #[test]
    fn legacy_groups_preserve_concurrent_source_replacement_and_target_creation() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let primary = root.join("instances");
        fs::create_dir(&primary).unwrap();
        let source = group_directory(&primary).unwrap();
        let target = group_directory(&root).unwrap();
        let path = primary.join(GROUPS);
        fs::write(&path, LEGACY).unwrap();
        let original = source.read(GROUPS).unwrap().unwrap();
        fs::remove_file(&path).unwrap();
        fs::write(&path, LEGACY).unwrap();
        assert!(publish_legacy_groups(&target, &source, &original).is_err());
        assert!(!root.join(GROUPS).exists());

        let original = source.read(GROUPS).unwrap().unwrap();
        let current = root.join(GROUPS);
        fs::write(&current, b"newer").unwrap();
        let replacement = identity(&current.snapshot().unwrap());
        assert!(publish_legacy_groups(&target, &source, &original).is_err());
        assert_eq!(identity(&current.snapshot().unwrap()), replacement);
        assert_eq!(fs::read(current).unwrap(), b"newer");
        assert_eq!(fs::read(path).unwrap(), LEGACY);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
    }

    #[test]
    fn legacy_groups_leave_a_hard_linked_current_file_visible_and_read_only() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let data = root.join("data");
        let primary = data.join("instances");
        fs::create_dir_all(&primary).unwrap();
        let source = primary.join(GROUPS);
        fs::write(&source, LEGACY).unwrap();
        let current = br#"{"formatVersion":1,"groups":{"Current":{"instances":["Seed"]}}}"#;
        let peer = root.join("peer");
        let target = data.join(GROUPS);
        fs::write(&peer, current).unwrap();
        fs::hard_link(&peer, &target).unwrap();
        let existing = identity(&target.snapshot().unwrap());
        let (engine, _) = Engine::open(data, root).unwrap();
        assert_eq!(engine.listing_groups().group_of("Seed"), "Current");
        assert_eq!(engine.read_groups().unwrap().group_of("Seed"), "Current");
        assert!(
            engine
                .edit_group(GroupChange::Create("New".into()))
                .is_err()
        );
        assert_eq!(identity(&target.snapshot().unwrap()), existing);
        assert_eq!(identity(&peer.snapshot().unwrap()), existing);
        assert_eq!(fs::read(target).unwrap(), current);
        assert_eq!(fs::read(source).unwrap(), LEGACY);
    }

    #[test]
    fn legacy_groups_added_after_startup_migrate_before_edit_commit() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let data = root.join("data");
        let open = || Engine::open(data.clone(), root.clone()).unwrap().0;
        let target = data.join(GROUPS);
        let source = data.join("instances").join(GROUPS);
        let engine = open();
        assert!(!target.exists());
        engine
            .edit_group(GroupChange::Create("First".into()))
            .unwrap();
        assert_eq!(engine.listing_groups().names(), ["First"]);
        fs::remove_file(&target).unwrap();
        fs::write(&source, LEGACY).unwrap();
        assert_eq!(engine.listing_groups().group_of("Seed"), "Hill");
        let save = |_: &GroupChange| {
            assert_eq!(engine.listing_groups().names(), ["Hill", "New"]);
            Err("preferences failed".into())
        };
        assert_eq!(
            engine
                .edit_group_and_save((GroupChange::Create("New".into()), save))
                .unwrap_err(),
            "preferences failed"
        );
        assert_eq!(fs::read(&target).unwrap(), LEGACY);
        engine
            .edit_group(GroupChange::Create("New".into()))
            .unwrap();
        assert_eq!(open().listing_groups().names(), ["Hill", "New"]);
        assert_eq!(fs::read(source).unwrap(), LEGACY);
    }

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
        let existing = identity(&path.snapshot().unwrap());
        let result =
            stale.save_then(|| panic!("Cannot publish preferences after a stale group write"));
        assert!(result.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(identity(&path.snapshot().unwrap()), existing);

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
            let replacement = identity(&path.snapshot().unwrap());
            assert!(file.publish(GROUPS, previous.as_ref(), b"updated").is_err());
            assert_eq!(identity(&path.snapshot().unwrap()), replacement);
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
    fn legacy_groups(&self) -> Reply<Option<(Directory, Revision)>> {
        let primary = self
            .roots()?
            .into_iter()
            .next()
            .ok_or(crate::storage::ROOT_ERROR)?;
        let source = group_directory(&primary)?;
        let Some(original) = source.read(GROUPS)? else {
            return Ok(None);
        };
        Ok(Some((source, original)))
    }

    fn current_group_file(&self) -> Reply<Option<PathBuf>> {
        let file = self.data.join(GROUPS);
        match file.linked_snapshot() {
            Ok(_) => Ok(Some(file)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn migrate_groups_to(&self, target: &Directory) -> Reply<Option<Revision>> {
        let Some((source, original)) = self.legacy_groups()? else {
            return Ok(None);
        };
        publish_legacy_groups(target, &source, &original).map(Some)
    }

    pub(crate) fn migrate_legacy_groups(&self) -> Reply<()> {
        if self.current_group_file()?.is_none() {
            self.migrate_groups_to(&group_directory(&self.data)?)?;
        }
        Ok(())
    }

    fn group_snapshot(&self) -> Reply<Option<Vec<u8>>> {
        if let Some(file) = self.current_group_file()? {
            return config_snapshot(&file).map(Some);
        }
        Ok(self.legacy_groups()?.map(|(_, original)| original.bytes))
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
        let original = match file.read(GROUPS)? {
            Some(current) => Some(current),
            None => self.migrate_groups_to(&file)?,
        };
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

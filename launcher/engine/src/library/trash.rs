use super::{digest, identity, rename_exclusive};
use crate::platform_fs::Snapshot;
use crate::{Engine, Reply, shortcuts::ShortcutRevision};
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const STALE: &str =
    "The instance changed or this confirmation expired. Try moving it to the Trash again.";
const READ_ONLY: &str =
    "The instance folder cannot be removed because its parent folder is not writable.";

#[cfg(target_os = "macos")]
pub(crate) fn move_to_trash(path: &Path) -> Result<PathBuf, String> {
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let error = "Could not move the item to the system Trash.";
    if !path.is_absolute() || path.is_symlink() || path.canonicalize().ok().as_deref() != Some(path)
    {
        return Err(error.into());
    }
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str().ok_or(error)?));
        let mut location = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, Some(&mut location))
            .map_err(|_| error)?;
        let result = location.and_then(|url| url.path()).ok_or(error)?;
        Ok(PathBuf::from(result.to_string()))
    })
}

#[cfg(windows)]
mod recycle;
#[cfg(windows)]
pub(crate) use recycle::move_to_trash;

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn move_to_trash(_: &Path) -> Result<PathBuf, String> {
    Err("Could not move the item to the system Trash.".into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DeleteConfirmation(Uuid);

pub enum Removal {
    Confirm(DeleteConfirmation),
    Removed { warning: Option<&'static str> },
}

const SHORTCUT_WARNING: &str =
    "The instance was deleted, but some registered shortcuts could not be removed.";

const GROUP_WARNING: &str =
    "The instance was deleted, but its group membership could not be updated. Check the library.";
const BOTH_WARNINGS: &str = "The instance was deleted, but its group membership and some registered shortcuts could not be updated. Check the library and shortcuts.";

struct Approval {
    token: DeleteConfirmation,
    path: PathBuf,
    directory: (u64, u64),
    config_hash: String,
    shortcuts: Vec<ShortcutRevision>,
}

struct Moved {
    original: PathBuf,
    destination: PathBuf,
    directory: (u64, u64),
}

impl Moved {
    fn trash(path: &Path) -> Result<Self, String> {
        let metadata = path.linked_snapshot().map_err(|e| e.to_string())?;
        let destination = move_to_trash(path)?;
        Ok(Self {
            original: path.to_owned(),
            destination,
            directory: identity(&metadata),
        })
    }

    fn restore(&self, destination: &Path) -> Result<(), String> {
        if self
            .destination
            .linked_snapshot()
            .ok()
            .as_ref()
            .map(identity)
            != Some(self.directory)
        {
            return Err("The trashed item has changed.".into());
        }
        let parent = destination.parent().ok_or("Invalid restore path.")?;
        if parent.canonicalize().ok().as_deref() != Some(parent) {
            return Err("The restore folder has changed.".into());
        }
        rename_exclusive(&self.destination, destination)
    }
}

struct Removed {
    instance: Moved,
    group: String,
    shortcuts: Vec<(Moved, ShortcutRevision)>,
}

#[derive(Default)]
pub(super) struct History {
    approval: Option<Approval>,
    removed: Vec<Removed>,
}

impl History {
    pub(super) fn can_undo(&self) -> bool {
        !self.removed.is_empty()
    }
}

impl Engine {
    pub fn instances_remove(&self, confirmation: Option<DeleteConfirmation>) -> Reply<Removal> {
        let _guard = self.library_mutation()?;
        let mut history = self.library.trash.lock().unwrap();
        let approval = history.approval.take();
        let id = self.editor_id()?;
        if let Some(token) = confirmation {
            let pending = approval
                .as_ref()
                .filter(|p| p.token == token)
                .ok_or(STALE)?;
            if self.instance(id).map_err(|_| STALE)? != pending.path {
                return Err(STALE.into());
            }
        }
        let instance = self.locked_instance(id)?;
        let shortcuts = self.owned_shortcuts(&instance.config)?;
        let mut update = self.group_update()?;
        let group = update.groups.group_of(id).to_owned();
        #[cfg(feature = "qa-fixtures")]
        if !shortcuts.is_empty() {
            self.hold_qa_operation("shortcut-cleanup")?;
        }
        if !instance.current() {
            return Err(STALE.into());
        }
        let path = &instance.path;
        let parent = path.parent().ok_or(STALE)?;
        let directory = identity(&instance.lock.snapshot().map_err(|_| STALE)?);
        let config = path.join("instance.cfg");
        let bytes = super::config_snapshot(&config)
            .map_err(|_| "The instance configuration could not be verified.")?;
        let source = std::str::from_utf8(&bytes).map_err(|_| STALE)?;
        if crate::storage::parse_config(source).map_err(|_| STALE)? != instance.config {
            return Err(STALE.into());
        }
        let hash = digest(&bytes);
        let writable = parent
            .snapshot()
            .is_ok_and(|m| crate::platform_fs::writable(&m));
        let revisions = || {
            shortcuts
                .iter()
                .map(|shortcut| shortcut.verified_revision())
                .collect::<Reply<Vec<_>>>()
                .map_err(|_| STALE)
        };
        self.check_dependents(id)?;
        if !shortcuts.is_empty() {
            self.check_shortcut_uuid(path, instance.config.get("uuid").ok_or(STALE)?)?;
        }
        let verify_source = || -> Reply<()> {
            if !instance.current() || super::config_snapshot(&config).map_err(|_| STALE)? != bytes {
                return Err(STALE.into());
            }
            Ok(())
        };
        let mut warning = None;
        if let Some(token) = confirmation {
            let pending = approval
                .filter(|pending| {
                    token == pending.token
                        && path == &pending.path
                        && pending.directory == directory
                        && pending.config_hash == hash
                })
                .ok_or(STALE)?;
            if pending.shortcuts != revisions()? {
                return Err(STALE.into());
            }
            if !writable {
                history.approval = Some(pending);
                return Err(READ_ONLY.into());
            }
            verify_source()?;
            fs::remove_dir_all(path).map_err(|_| "The instance could not be fully deleted. Check the instance folder before trying again.")?;
            for shortcut in shortcuts {
                if shortcut.remove().is_err() {
                    warning = Some(SHORTCUT_WARNING);
                }
            }
        } else {
            verify_source()?;
            let moved = writable.then(|| Moved::trash(path)).transpose();
            let Ok(Some(moved)) = moved else {
                if !instance.current() {
                    return Err("The instance could not be moved to the system Trash.".into());
                }
                let token = DeleteConfirmation(Uuid::new_v4());
                history.approval = Some(Approval {
                    token,
                    path: path.clone(),
                    directory,
                    config_hash: hash,
                    shortcuts: revisions()?,
                });
                return Ok(Removal::Confirm(token));
            };
            let mut removed = Removed {
                instance: moved,
                group: group.clone(),
                shortcuts: Vec::new(),
            };
            for shortcut in shortcuts {
                match shortcut
                    .verified_revision()
                    .and_then(|revision| Ok((Moved::trash(revision.path())?, revision)))
                {
                    Ok(item) => removed.shortcuts.push(item),
                    Err(_) => {
                        warning = Some(SHORTCUT_WARNING);
                    }
                }
            }
            if !removed.instance.destination.as_os_str().is_empty() {
                history.removed.push(removed);
            }
        }
        if !group.is_empty() {
            update.groups.assign(id, "");
            if update.save().is_err() {
                warning = Some(if warning.is_some() {
                    BOTH_WARNINGS
                } else {
                    GROUP_WARNING
                });
            }
        }
        self.changed();
        Ok(Removal::Removed { warning })
    }

    pub fn instances_undo_trash(&self, _: ()) -> Reply<bool> {
        let _guard = self.library_mutation()?;
        if self.library.creating.try_lock().is_err() {
            return Err("Wait for the current instance operation to finish.".into());
        }
        let mut history = self.library.trash.lock().unwrap();
        let item = history
            .removed
            .last()
            .ok_or("No instance is available to restore.")?;
        let roots = self.roots()?;
        let parent = item.instance.original.parent().ok_or(STALE)?;
        if !roots.iter().any(|root| root == parent) {
            return Ok(false);
        }
        let mut id = item
            .instance
            .original
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or(STALE)?
            .to_owned();
        while roots
            .iter()
            .any(|root| root.join(&id).linked_snapshot().is_ok())
        {
            if id.len() >= 255 {
                return Ok(false);
            }
            id.push('1');
        }
        let mut update = self.group_update()?;
        if item.instance.restore(&parent.join(&id)).is_err() {
            return Ok(false);
        }
        let item = history.removed.pop().unwrap();
        let mut restored = true;
        for (shortcut, revision) in item.shortcuts {
            restored &= revision.verify_at(&shortcut.destination).is_ok()
                && shortcut.restore(&shortcut.original).is_ok();
        }
        if !item.group.is_empty() && update.groups.group_of(&id) != item.group {
            if update.groups.group_of(&id).is_empty() {
                update.groups.assign(&id, &item.group);
                restored &= update.save().is_ok();
            } else {
                restored = false;
            }
        }
        self.changed();
        Ok(restored)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn undo_restores_only_unchanged_shortcuts_and_preserves_later_membership() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (engine, events) = Engine::open(root.join("data"), root.clone()).unwrap();
        let uuid = Uuid::new_v4().simple().to_string();
        let unchanged = root.join("Kept.app");
        let edited = root.join("Edited.app");
        let script = "Contents/MacOS/Run.command";
        let command = format!(
            "#!/bin/bash\nexec \"test\" \"--launch\" \"{uuid}\" \"--data\" \"{}\"\n",
            engine.data.display()
        );
        for app in [&unchanged, &edited] {
            fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
            fs::write(app.join(script), &command).unwrap();
        }
        let config = crate::Config::from([
            ("uuid".into(), uuid),
            (
                "shortcuts".into(),
                serde_json::json!([
                    {"name":"Kept","target":2,"filePath":unchanged},
                    {"name":"Edited","target":2,"filePath":edited}
                ])
                .to_string(),
            ),
        ]);
        let path = engine.data.join("instances/Seed");
        fs::create_dir(&path).unwrap();
        crate::write_config(&path.join("instance.cfg"), &config).unwrap();
        let relocate = |original: &Path, name: &str| {
            let destination = root.join(name);
            let directory = identity(&original.snapshot().unwrap());
            fs::rename(original, &destination).unwrap();
            Moved {
                original: original.into(),
                destination,
                directory,
            }
        };
        let shortcuts = engine
            .owned_shortcuts(&config)
            .unwrap()
            .into_iter()
            .enumerate()
            .map(|(idx, shortcut)| {
                let revision = shortcut.verified_revision().unwrap();
                (
                    relocate(revision.path(), &format!("trash-{idx}.app")),
                    revision,
                )
            })
            .collect();
        engine.library.trash.lock().unwrap().removed.push(Removed {
            instance: relocate(&path, "trash-instance"),
            group: "Original".into(),
            shortcuts,
        });
        let changed = root.join("trash-1.app").join(script);
        fs::write(&changed, command.replace("\"test\"", "\"else\"")).unwrap();
        let mut later = engine.group_update().unwrap();
        later.groups.assign("Seed", "Later");
        later.save().unwrap();
        let groups = engine.data.join("instgroups.json");
        let snapshot = fs::read(&groups).unwrap();
        assert!(!engine.instances_undo_trash(()).unwrap());
        assert!(path.join("instance.cfg").is_file());
        assert_eq!(fs::read_to_string(unchanged.join(script)).unwrap(), command);
        assert!(changed.is_file() && !edited.exists());
        assert_eq!(fs::read(&groups).unwrap(), snapshot);
        assert!(matches!(
            events.try_recv(),
            Ok(crate::Event::LibraryChanged)
        ));
        assert!(!engine.library.trash.lock().unwrap().can_undo());
    }

    #[test]
    fn undo_keeps_occupied_names_and_rejects_replaced_items() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let path = engine.data.join("instances/Seed");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("instance.cfg"), "name=Seed\n").unwrap();
        let trashed = root.join("in-trash");
        fs::rename(&path, &trashed).unwrap();
        let instance = Moved {
            original: path.clone(),
            destination: trashed.clone(),
            directory: identity(&trashed.snapshot().unwrap()),
        };
        engine.library.trash.lock().unwrap().removed.push(Removed {
            instance,
            group: "Original".into(),
            shortcuts: Vec::new(),
        });
        fs::create_dir(&path).unwrap();
        fs::write(path.join("instance.cfg"), "name=Replacement\n").unwrap();
        fs::rename(&trashed, root.join("hidden")).unwrap();
        fs::create_dir(&trashed).unwrap();
        assert!(!engine.instances_undo_trash(()).unwrap());
        fs::remove_dir(&trashed).unwrap();
        fs::rename(root.join("hidden"), &trashed).unwrap();
        assert!(engine.instances_undo_trash(()).unwrap());
        assert_eq!(
            fs::read_to_string(path.join("instance.cfg")).unwrap(),
            "name=Replacement\n"
        );
        assert_eq!(engine.read_groups().unwrap().group_of("Seed1"), "Original");
        assert!(engine.instances_undo_trash(()).is_err());
    }
}

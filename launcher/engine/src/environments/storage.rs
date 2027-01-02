use super::{Environment, valid_id};
use crate::platform_fs::Snapshot;
use crate::platform_fs::{mkdir_at, names, snapshot_at};
use crate::storage::documents::{Directory, Revision, Staged};
use std::{io, path::Path};

const CHANGED: &str = "The environment changed on disk. Reopen it and try again.";
const INVALID: &str = "Invalid environment file.";
const UNAVAILABLE: &str = "The environment directory is unavailable.";
const RECOVERY: &str = "An environment changed during recovery. Check its files before retrying.";
const BUSY: &str = "The environment folder is busy. Try again.";

fn directory(root: &Path) -> Result<Directory, String> {
    Directory::open(root, CHANGED, INVALID).map_err(|_| UNAVAILABLE.into())
}

fn writing(root: &Path) -> Result<Directory, String> {
    let folder = directory(root)?;
    #[cfg(unix)]
    folder.directory.try_lock().map_err(|_| BUSY)?;
    #[cfg(windows)]
    let folder = {
        let mut folder = folder;
        folder.guard =
            Some(crate::platform_fs::directory_lock(&folder.directory).map_err(|_| BUSY)?);
        folder
    };
    if !folder.current_directory() {
        return Err(UNAVAILABLE.into());
    }
    Ok(folder)
}

fn parse(contents: &Revision) -> Result<Environment, String> {
    Environment::parse(std::str::from_utf8(&contents.bytes).map_err(|_| INVALID)?)
}

enum Listing {
    Cards,
    Membership,
}

fn list(folder: &Directory, listing: Listing) -> Result<Vec<Environment>, String> {
    let mut result = Vec::new();
    for entry in names(&folder.directory, usize::MAX).map_err(|_| UNAVAILABLE)? {
        let Some(name) = entry.to_str() else {
            continue;
        };
        let Some(id) = name.strip_suffix(".json").filter(|id| valid_id(id)) else {
            continue;
        };
        let meta = match snapshot_at(&folder.directory, name) {
            Ok(meta) => meta,
            Err(_) if matches!(listing, Listing::Cards) => continue,
            Err(_) => return Err(CHANGED.into()),
        };
        if !meta.is_file() {
            continue;
        }
        let definition = match folder.read(name) {
            Ok(Some(contents)) => parse(&contents).ok(),
            Ok(None) if matches!(listing, Listing::Membership) => return Err(CHANGED.into()),
            Err(error) if matches!(listing, Listing::Membership) => return Err(error),
            _ => None,
        };
        match definition {
            Some(value) if value.id == id => result.push(value),
            _ => eprintln!("Skipped an unreadable environment definition."),
        }
    }
    if !folder.current_directory() {
        return Err(UNAVAILABLE.into());
    }
    result.sort_by_cached_key(|env| env.name.to_lowercase());
    Ok(result)
}

pub fn load(root: &Path) -> Result<Vec<Environment>, String> {
    if missing(root) {
        return Ok(Vec::new());
    }
    let folder = directory(root)?;
    #[cfg(unix)]
    folder.directory.try_lock_shared().map_err(|_| BUSY)?;
    #[cfg(windows)]
    let _guard = crate::platform_fs::directory_lock(&folder.directory).map_err(|_| BUSY)?;
    list(&folder, Listing::Cards)
}

fn missing(root: &Path) -> bool {
    root.linked_snapshot()
        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

pub fn create_definition(root: &Path, env: &Environment) -> Result<(), String> {
    let data = env.json()?;
    if missing(root) {
        let parent = directory(root.parent().ok_or(UNAVAILABLE)?)?;
        match mkdir_at(&parent.directory, root.file_name().ok_or(UNAVAILABLE)?) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e.to_string()),
            _ => {}
        }
    }
    let folder = writing(root)?;
    folder.publish(&format!("{}.json", env.id), None, data.as_bytes())?;
    Ok(())
}

pub fn export_definition(root: &Path, env: &Environment, path: &Path) -> Result<(), String> {
    const RESERVED: &str = "Choose a folder outside the saved environments.";
    const INVALID: &str = "Choose a file for the exported environment.";
    let parent = path
        .parent()
        .ok_or(INVALID)?
        .canonicalize()
        .map_err(|_| INVALID)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(INVALID)?;
    let dest = Directory::open(
        &parent,
        "The export destination changed. Try again.",
        INVALID,
    )?;
    let live = directory(root)?;
    let active = live.directory.snapshot().map_err(|_| UNAVAILABLE)?;
    if parent.ancestors().any(|p| {
        p.snapshot()
            .is_ok_and(|meta| crate::library::identity(&meta) == crate::library::identity(&active))
    }) {
        return Err(RESERVED.into());
    }
    let previous = dest.read(name)?;
    dest.publish(name, previous.as_ref(), env.export_json()?.as_bytes())?;
    Ok(())
}

pub struct Selection {
    directory: Directory,
    env: Environment,
    name: String,
    original: Revision,
}

impl Selection {
    pub fn capture(root: &Path, env: &Environment) -> Result<Self, String> {
        env.validate()?;
        let directory = directory(root)?;
        let name = format!("{}.json", env.id);
        let original = directory.read(&name)?.ok_or(CHANGED)?;
        if parse(&original)? != *env || !directory.current_directory() {
            return Err(CHANGED.into());
        }
        Ok(Self {
            directory,
            env: env.clone(),
            name,
            original,
        })
    }

    pub fn environment(&self) -> &Environment {
        &self.env
    }

    fn lock(&self) -> Result<Directory, String> {
        let directory = writing(&self.directory.root)?;
        if !self.directory.current_directory() {
            return Err(CHANGED.into());
        }
        directory.check(&self.name, Some(&self.original))?;
        Ok(directory)
    }

    pub fn delete(&self) -> Result<(), String> {
        self.lock()?.remove(&self.name, &self.original)
    }

    pub fn rename(&self, name: String) -> Result<(), String> {
        let directory = self.lock()?;
        let mut updated = self.env.clone();
        updated.name = name;
        directory.publish(&self.name, Some(&self.original), updated.json()?.as_bytes())?;
        Ok(())
    }
}

struct Edit<'a> {
    name: String,
    original: Revision,
    next: Staged<'a>,
    backup: Staged<'a>,
}

fn save_edits<'a>(
    folder: &Directory,
    changes: impl ExactSizeIterator<Item = (&'a Environment, Environment)>,
) -> Result<(), String> {
    let mut ready = Vec::with_capacity(changes.len());
    let mut ids = std::collections::HashSet::new();
    for (env, updated) in changes {
        env.validate()?;
        let name = format!("{}.json", env.id);
        let original = folder.read(&name)?.ok_or(CHANGED)?;
        if !ids.insert(&env.id) || updated.id != env.id || parse(&original)? != *env {
            return Err(CHANGED.into());
        }
        let next = folder.stage(updated.json()?.into_bytes())?;
        let backup = folder.stage(original.bytes.clone())?;
        ready.push(Edit {
            name,
            original,
            next,
            backup,
        });
    }
    publish(ready)
}

fn publish(ready: Vec<Edit<'_>>) -> Result<(), String> {
    let mut committed: Vec<(String, Revision, Staged<'_>)> = Vec::new();
    for edit in ready {
        match edit.next.publish(&edit.name, Some(&edit.original)) {
            Ok(saved) => committed.push((edit.name, saved, edit.backup)),
            Err(mut error) => {
                for (name, saved, backup) in committed.into_iter().rev() {
                    if backup.publish(&name, Some(&saved)).is_err() {
                        error = RECOVERY.into();
                    }
                }
                return Err(error);
            }
        }
    }
    Ok(())
}

pub fn save_definition(
    root: &Path,
    original: &Environment,
    updated: &Environment,
) -> Result<(), String> {
    let directory = writing(root)?;
    save_edits(&directory, std::iter::once((original, updated.clone())))
}

fn set_group(
    directory: &Directory,
    members: &[Environment],
    group: Option<&str>,
) -> Result<(), String> {
    save_edits(
        directory,
        members.iter().map(|member| {
            let mut updated = member.clone();
            updated.group = group.map(str::to_owned);
            (member, updated)
        }),
    )
}

pub fn save_memberships(
    root: &Path,
    members: &[Environment],
    group: Option<&str>,
) -> Result<(), String> {
    set_group(&writing(root)?, members, group)
}

pub fn change_group(
    root: &Path,
    members: &[Environment],
    old: &str,
    group: Option<&str>,
) -> Result<(), String> {
    if members.is_empty() && missing(root) {
        return Ok(());
    }
    let directory = writing(root)?;
    let actual = list(&directory, Listing::Membership)?
        .into_iter()
        .filter(|env| env.group.as_deref() == Some(old))
        .collect::<Vec<_>>();
    if actual.len() != members.len() || actual.iter().any(|env| !members.contains(env)) {
        return Err(CHANGED.into());
    }
    set_group(&directory, members, group)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::identity;
    use std::fs;

    #[test]
    fn membership_updates_reject_parallel_changes_and_unexpected_members() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let mut env = crate::environments::tests::example();
        env.group = Some("Old".into());
        create_definition(root, &env).unwrap();
        let selection = Selection::capture(root, &env).unwrap();
        let lock = writing(root).unwrap();
        assert_eq!(selection.delete().unwrap_err(), BUSY);
        assert_eq!(selection.rename("Changed".into()).unwrap_err(), BUSY);
        assert_eq!(change_group(root, &[], "Old", None).unwrap_err(), BUSY);
        drop(lock);
        assert_eq!(change_group(root, &[], "Old", None).unwrap_err(), CHANGED);
        let mut extra = env.duplicate();
        create_definition(root, &extra).unwrap();
        let one = std::slice::from_ref(&env);
        assert_eq!(
            change_group(root, one, "Old", Some("Changed")).unwrap_err(),
            CHANGED
        );
        let pair = [env.clone(), extra.clone()];
        assert_eq!(load(root).unwrap(), pair);
        change_group(root, &pair, "Old", Some("Changed")).unwrap();
        env.group = Some("Changed".into());
        extra.group = env.group.clone();
        assert!(selection.delete().is_err());
        assert_eq!(load(root).unwrap(), [env, extra]);
        change_group(root, &[], "Old", None).unwrap();
    }

    #[test]
    fn publication_rolls_back_prior_changes_but_preserves_external_replacements() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dir = writing(root).unwrap();
        for name in ["first", "second"] {
            dir.publish(name, None, b"before").unwrap();
        }
        let prepare = |name: &str| Edit {
            name: name.to_owned(),
            original: dir.read(name).unwrap().unwrap(),
            next: dir.stage(b"after".to_vec()).unwrap(),
            backup: dir.stage(b"before".to_vec()).unwrap(),
        };
        let edits = vec![prepare("first"), prepare("second")];
        let second = root.join("second");
        fs::remove_file(&second).unwrap();
        fs::write(&second, "before").unwrap();
        let replacement = identity(&second.snapshot().unwrap());
        assert_eq!(publish(edits).unwrap_err(), CHANGED);
        assert_eq!(identity(&second.snapshot().unwrap()), replacement);
        let first = root.join("first");
        assert_eq!(fs::read(&first).unwrap(), b"before");
        let edit = prepare("first");
        let published = edit.next.publish(&edit.name, Some(&edit.original)).unwrap();
        fs::remove_file(&first).unwrap();
        fs::write(&first, "after").unwrap();
        let replacement = identity(&first.snapshot().unwrap());
        assert_eq!(
            edit.backup
                .publish(&edit.name, Some(&published))
                .err()
                .unwrap(),
            CHANGED
        );
        assert_eq!(identity(&first.snapshot().unwrap()), replacement);
        assert_eq!(fs::read(&first).unwrap(), b"after");
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }
}

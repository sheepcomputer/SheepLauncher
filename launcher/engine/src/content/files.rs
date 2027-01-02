use super::{ContentListing, FileEdit, FileSelection};
use super::{
    INVALID, allowed, check_world, entry, names, picker_path, read_file, regular, rename_exclusive,
    revision, screenshot_revision, selected, valid_name, worlds,
};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{Engine, Reply, library::move_to_trash};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) mod publication;
use publication::Work;
use std::io::Write;

pub(super) fn tree_entries(path: &Path) -> Result<Vec<String>, String> {
    fs::read_dir(path)
        .map_err(|_| INVALID)?
        .map(|entry| {
            entry
                .map_err(|_| INVALID.to_owned())?
                .file_name()
                .into_string()
                .map_err(|_| INVALID.into())
        })
        .collect()
}

fn level_entry<'a>(world: &Path, entries: &'a [String]) -> Reply<&'a str> {
    if entries.iter().any(|name| name == "level.dat") {
        return Ok("level.dat");
    }
    let level = world
        .join("level.dat")
        .linked_snapshot()
        .map_err(|_| INVALID)?;
    entries
        .iter()
        .find(|name| {
            world
                .join(name)
                .linked_snapshot()
                .is_ok_and(|entry| entry.dev() == level.dev() && entry.ino() == level.ino())
        })
        .map(String::as_str)
        .ok_or_else(|| INVALID.into())
}

pub(super) fn copy(
    work: &mut Work,
    source: &Path,
    dest: &Path,
    depth: usize,
    level: Option<&[u8]>,
) -> Reply<()> {
    if depth >= 64 || dest.starts_with(source) {
        return Err(INVALID.into());
    }
    let before = source.linked_snapshot().map_err(|_| INVALID)?;
    if before.is_dir() {
        work.create_dir(dest)?;
        let entries = tree_entries(source)?;
        let edited = if depth == 0 && level.is_some() {
            Some(level_entry(source, &entries)?)
        } else {
            None
        };
        for name in &entries {
            if !crate::safe_name(name) {
                return Err(INVALID.into());
            }
            copy(
                work,
                &source.join(name),
                &dest.join(name),
                depth + 1,
                level.filter(|_| edited == Some(name.as_str())),
            )?;
        }
        if !source
            .linked_snapshot()
            .is_ok_and(|m| revision(&m) == revision(&before))
        {
            return Err(INVALID.into());
        }
        Ok(())
    } else {
        if !regular(&before) {
            return Err(INVALID.into());
        }
        let mut input = read_file(source, u64::MAX)?;
        work.write(dest, |output| {
            let bytes = if let Some(level) = level {
                output.write_all(level).map_err(|e| e.to_string())?;
                before.len()
            } else {
                std::io::copy(&mut input, output).map_err(|e| e.to_string())?
            };
            if bytes != before.len()
                || revision(&input.snapshot().map_err(|e| e.to_string())?) != revision(&before)
                || revision(&source.linked_snapshot().map_err(|_| INVALID)?) != revision(&before)
            {
                return Err(INVALID.into());
            }
            Ok(())
        })
    }
}

fn alternate(path: &Path, name: &str, section: &str) -> bool {
    if matches!(section, "worlds" | "screenshots") {
        return false;
    }
    let other = match name.strip_suffix(".disabled") {
        Some(enabled) => path.join(enabled),
        None => path.join(format!("{name}.disabled")),
    };
    !other
        .linked_snapshot()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

fn variant(path: &Path, name: &str, section: &str) -> bool {
    !path
        .join(name)
        .linked_snapshot()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        || alternate(path, name, section)
}

pub(super) fn add_paths(
    engine: &Engine,
    destination: &Path,
    section: &str,
    paths: &[&str],
    expected: Option<&str>,
) -> Reply<()> {
    let mut batch = publication::Batch::new(destination)?;
    for item in paths {
        let source =
            picker_path(item).map_err(|_| "The selected entry is not supported or is a link.")?;
        if destination.starts_with(&source) {
            return Err("Choose a local path outside its destination folder.".into());
        }
        let name = source.file_name().and_then(|n| n.to_str()).ok_or(INVALID)?;
        let info = source
            .linked_snapshot()
            .map_err(|_| "The selected entry is not supported or is a link.")?;
        if expected.is_some_and(|rev| rev != revision(&info)) {
            return Err("The resource changed. Open the file again before importing it.".into());
        }
        let zip =
            section == "worlds" && regular(&info) && name.to_ascii_lowercase().ends_with(".zip");
        if !zip && !allowed(section, name, &info) {
            return Err("The selected entry is not supported or is a link.".into());
        }
        let name = if zip { &name[..name.len() - 4] } else { name };
        if !valid_name(name) {
            return Err("The selected content does not have a valid name.".into());
        }
        if variant(destination, name, section) || variant(batch.path(), name, section) {
            return Err("The destination already contains content with this name.".into());
        }
        batch.prepare(name, |work, file| {
            if zip {
                worlds::import_zip(read_file(&source, u64::MAX)?, work, file)
            } else {
                copy(work, &source, file, 0, None).map_err(|_| {
                    "Could not copy the selected entry. The file may have changed or may be linked."
                })?;
                Ok(file.to_owned())
            }
        })?;
        if section == "worlds" && worlds::read_world(&batch.path().join(name)).is_err() {
            return Err("Choose a world folder or ZIP that contains a valid level.dat.".into());
        }
        if revision(&source.linked_snapshot().map_err(|_| INVALID)?) != revision(&info) {
            return Err("The resource changed. Open the file again before importing it.".into());
        }
    }
    batch.publish(section, || {
        #[cfg(feature = "qa-fixtures")]
        engine.hold_qa_operation("resource-added")?;
        if engine.stopping() {
            return Err("Installation cancelled while closing Sheep.".into());
        }
        Ok(())
    })
}

pub(super) fn list(location: &Path, section: &str) -> Reply<ContentListing> {
    let mut items = Vec::new();
    for name in names(location)? {
        let path = location.join(&name);
        let Ok(meta) = path.linked_snapshot() else {
            continue;
        };
        if !allowed(section, &name, &meta) {
            continue;
        }
        let mut item = entry(location, &name, &meta, false);
        if section == "screenshots" {
            let Ok(stamp) = screenshot_revision(&path, &meta) else {
                continue;
            };
            item.revision = stamp;
        }
        if section == "worlds" && worlds::describe(&path, &mut item).is_err() {
            continue;
        }
        items.push(item);
    }
    Ok(ContentListing {
        directory: location.to_owned(),
        items,
        ..Default::default()
    })
}

pub(super) fn edit(
    engine: &Engine,
    instance: &Path,
    location: &Path,
    section: &str,
    edit: FileEdit,
) -> Reply<Option<PathBuf>> {
    match edit {
        FileEdit::Add(paths) => {
            if !(1..=64).contains(&paths.len()) {
                return Err("Choose one or more local files or folders.".into());
            }
            let paths = paths
                .iter()
                .map(|path| path.to_str().ok_or(INVALID))
                .collect::<Result<Vec<_>, _>>()?;
            add_paths(engine, location, section, &paths, None)?;
        }
        FileEdit::TrashWorlds(selected_worlds) if section == "worlds" => {
            let ids = selected(selected_worlds.iter().map(|world| &world.id))?;
            trash(
                move_to_trash,
                location,
                section,
                ids.into_iter()
                    .zip(selected_worlds.iter().map(|world| world.identity.as_str())),
                false,
            )?;
        }
        FileEdit::TrashScreenshots {
            files,
            allow_permanent_delete,
        } if section == "screenshots" => {
            trash(
                move_to_trash,
                location,
                section,
                selected(files.iter().map(|file| &file.id))?
                    .into_iter()
                    .zip(files.iter().map(|file| file.revision.as_str())),
                allow_permanent_delete,
            )?;
        }
        FileEdit::World(world, action) if section == "worlds" => {
            return worlds::update(engine, instance, location, &world, action);
        }
        FileEdit::RenameScreenshot { file, name } if section == "screenshots" => {
            rename_screenshot(location, &file, &name)?
        }
        _ => return Err("This action is not supported for this content.".into()),
    }
    Ok(None)
}

const CHANGED: &str = "The selected screenshot changed. Refresh Screenshots and try again.";

fn trash<'a>(
    recycle: impl Fn(&Path) -> Reply<PathBuf>,
    location: &Path,
    section: &str,
    ids: impl Iterator<Item = (&'a str, &'a str)>,
    permanent: bool,
) -> Reply<()> {
    let mut files = Vec::new();
    for (id, identity) in ids {
        let path = location.join(id);
        let info = path.linked_snapshot().map_err(|_| INVALID)?;
        if section == "worlds" {
            check_world(&info, &identity)?;
        } else if screenshot_revision(&path, &info)? != identity {
            return Err(CHANGED.into());
        }
        if !allowed(section, id, &info)
            || (section == "worlds" && worlds::read_world(&path).is_err())
        {
            return Err(INVALID.into());
        }
        files.push((path, info, identity));
    }
    for (path, meta, identity) in files {
        let unchanged = || {
            path.linked_snapshot().is_ok_and(|current| {
                revision(&current) == revision(&meta)
                    && (section == "worlds"
                        || (regular(&current)
                            && screenshot_revision(&path, &current)
                                .is_ok_and(|stamp| stamp == identity)))
            })
        };
        if !unchanged() {
            return Err(INVALID.into());
        }
        if recycle(&path).is_err() {
            if !permanent || section != "screenshots" || !unchanged() {
                return Err("Could not move the selected content to the Trash.".into());
            }
            fs::remove_file(path).map_err(|_| "Could not remove the selected content.")?;
        }
    }
    Ok(())
}

fn rename_screenshot(location: &Path, file: &FileSelection, name: &str) -> Reply<()> {
    let id = &file.id;
    let error = "Choose a screenshot and enter a filename ending in .png, .jpg, or .jpeg.";
    let name = name.trim();
    if !super::screenshot(id) || !super::screenshot(name) {
        return Err(error.into());
    }
    let old = location.join(id);
    let target = location.join(name);
    let source = old.linked_snapshot().map_err(|_| error)?;
    if !regular(&source) {
        return Err(error.into());
    }
    if screenshot_revision(&old, &source)? != file.revision {
        return Err(CHANGED.into());
    }
    if let Ok(current) = target.linked_snapshot() {
        if current.dev() != source.dev() || current.ino() != source.ino() {
            return Err("A screenshot with this name already exists.".into());
        }
        fs::rename(old, target).map_err(|_| "Could not rename the screenshot.")?;
    } else {
        rename_exclusive(&old, &target).map_err(|_| "Could not rename the screenshot.")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_screenshot_edit_during_recycle_prevents_permanent_delete() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Shot.png");
        fs::write(&path, b"first").unwrap();
        let selected = screenshot_revision(&path, &path.linked_snapshot().unwrap()).unwrap();
        let result = trash(
            |file| {
                fs::write(file, b"later").unwrap();
                Err("Trash unavailable".into())
            },
            temp.path(),
            "screenshots",
            [("Shot.png", selected.as_str())].into_iter(),
            true,
        );
        assert!(result.is_err());
        assert_eq!(fs::read(path).unwrap(), b"later");
    }

    #[test]
    fn screenshot_fallback_needs_confirmation_and_unchanged_selection() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().canonicalize().unwrap().join("screenshots");
        fs::create_dir(&folder).unwrap();
        let first = folder.join("First.png");
        let second = folder.join("Second.jpeg");
        let other = folder.join("Other.png");
        fs::write(&first, b"first").unwrap();
        fs::write(&second, b"second").unwrap();
        fs::write(&other, b"other").unwrap();
        let selected =
            |path: &Path| screenshot_revision(path, &path.linked_snapshot().unwrap()).unwrap();
        let a = selected(&first);
        let b = selected(&second);
        let remove = |second_revision: &str, confirmed| {
            trash(
                |_| Err("Trash unavailable".into()),
                &folder,
                "screenshots",
                [("First.png", a.as_str()), ("Second.jpeg", second_revision)].into_iter(),
                confirmed,
            )
        };
        assert_eq!(
            remove(&b, false).unwrap_err(),
            "Could not move the selected content to the Trash."
        );
        assert_eq!(fs::read(&first).unwrap(), b"first");
        assert_eq!(fs::read(&second).unwrap(), b"second");
        fs::rename(&second, temp.path().join("original.jpeg")).unwrap();
        fs::write(&second, b"replacement").unwrap();
        assert_eq!(remove(&b, true).unwrap_err(), CHANGED);
        assert_eq!(fs::read(&first).unwrap(), b"first");
        assert_eq!(fs::read(&second).unwrap(), b"replacement");
        remove(&selected(&second), true).unwrap();
        assert!(!first.exists() && !second.exists());
        assert_eq!(fs::read(&other).unwrap(), b"other");
        assert_eq!(
            fs::read(temp.path().join("original.jpeg")).unwrap(),
            b"second"
        );
    }

    #[cfg(unix)]
    #[test]
    fn world_copy_fails_instead_of_omitting_unrepresentable_names() {
        use std::os::unix::ffi::OsStrExt;
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("source");
        fs::create_dir(&source).unwrap();
        let name = std::ffi::OsStr::from_bytes(b"region-\xff");
        if fs::write(source.join(name), b"synthetic").is_err() {
            return;
        }
        let mut batch = publication::Batch::new(folder.path()).unwrap();
        assert!(
            batch
                .prepare("target", |work, path| {
                    copy(work, &source, path, 0, None)?;
                    Ok(path.to_owned())
                })
                .is_err()
        );
    }
}

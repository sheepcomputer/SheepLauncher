use super::*;
use crate::downloads::tests::catalog;
#[cfg(unix)]
use crate::downloads::tests::{data_pack_replacement, download_target};
use crate::platform_fs::{MetadataExt, Snapshot};
use std::cell::Cell;

fn resource(name: &str) -> Resource {
    Resource {
        project: json!({"title":name}),
        version: json!({"project_id":name, "id":"one"}),
        file: json!({"filename":name}),
        hash: String::new(),
        hash_type: "sha512",
    }
}

fn staged<'a, const N: usize>(
    directory: &'a Directory,
    items: &'a [Resource; N],
) -> [Staged<'a>; N] {
    std::array::from_fn(|index| {
        let item = &items[index];
        Staged {
            item,
            name: item.filename(),
            verified: Prepared::fixture(directory, &index.to_string(), b"verified"),
        }
    })
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Edit,
    Replace,
    Remove,
    Duplicate,
    Disable,
    Index,
    Lock,
    Instance,
}

fn interrupt_batch(change: Change, replacing: bool, during_commit: bool) {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let mut target = catalog(&engine, "mod");
    let first = target.folder.join("first.jar");
    let second = target.folder.join("second.jar");
    let alternate = target.folder.join("first.jar.disabled");
    let index = target.folder.join(".index/lock.pw.toml");
    let metadata = r#"filename = "second.jar"
[download]
[update.modrinth]
mod-id = "fixture"
version = "old"
"#;
    let locked = "InstanceType=OneSix\nuuid=original\nSheepModUpdateLocks={\"second.jar\":true}\n";
    let source = replacing.then(|| {
        fs::write(&second, b"previous").unwrap();
        let file = engine
            .content_for("Seed", &crate::content::ContentFolder::Mods)
            .unwrap()
            .items[0]
            .file_selection();
        target.resource = Some(target.update_info("second.jar").unwrap());
        let source = Source {
            file,
            sha512: fingerprint(&second, false).unwrap().sha512,
        };
        target
            .selected_fingerprint(&source.file, Some(&source.sha512))
            .unwrap();
        source
    });
    let items = ["first.jar", "second.jar"].map(resource);
    let stage = Stage::create(&target.root).unwrap();
    let directory = stage.0.root.clone();
    let mut batch = staged(&stage.0, &items);
    let changed = Cell::new(false);
    let identity = Cell::new(0);
    let result = target.publish_files(&mut batch, source.as_ref(), &[], || {
        let reached = !during_commit || fs::read(&second).is_ok_and(|bytes| bytes == b"verified");
        if first.is_file() && reached && !changed.replace(true) {
            match change {
                Change::Edit => fs::write(&first, b"external").unwrap(),
                Change::Replace => {
                    let temp = target.root.join("replacement");
                    fs::copy(&first, &temp).unwrap();
                    fs::rename(temp, &first).unwrap();
                }
                Change::Remove => fs::remove_file(&first).unwrap(),
                Change::Lock => fs::write(target.root.join("instance.cfg"), locked).unwrap(),
                Change::Index => {
                    fs::create_dir(index.parent().unwrap()).unwrap();
                    fs::write(&index, metadata).unwrap();
                }
                Change::Disable => {
                    identity.set(first.snapshot().unwrap().ino());
                    fs::rename(&first, &alternate).unwrap();
                }
                Change::Duplicate => fs::write(&alternate, b"other writer").unwrap(),
                Change::Instance => fs::write(
                    target.root.join("instance.cfg"),
                    "InstanceType=OneSix\nuuid=changed\n",
                )
                .unwrap(),
            }
            if let Ok(metadata) = first.snapshot() {
                identity.set(metadata.ino());
            }
        }
        true
    });
    if !changed.get() {
        let outcome = match result.as_ref().map_err(String::as_str) {
            Ok(_) => "committed",
            Err(STAGE_CHANGED) => "staged file changed",
            Err(STAGE_FAILED) => "staging failed",
            Err(INSTANCE_CHANGED) => "instance changed",
            Err(error) if error.starts_with("The installed file first.jar") => "first file changed",
            Err(error) if error.starts_with("The installed file second.jar") => {
                "second file changed"
            }
            Err(error) if error.starts_with("The selected file changed") => "selected file changed",
            Err(error) if error.starts_with("The update metadata changed") => {
                "update metadata changed"
            }
            Err(error) if error.starts_with("Could not replace") => "replacement failed",
            Err(_) => "other error",
        };
        panic!(
            "Batch stopped before {change:?}, replacing={replacing}, final={during_commit}: {outcome}"
        );
    }
    let error = result.err().unwrap_or_else(|| {
        panic!("Batch committed after {change:?}, replacing={replacing}, final={during_commit}")
    });
    if matches!(change, Change::Index | Change::Lock) {
        assert_eq!(
            error,
            "The update metadata changed during download. Check for updates again."
        );
        if matches!(change, Change::Index) {
            assert_eq!(fs::read_to_string(index).unwrap(), metadata);
        } else {
            assert_eq!(
                fs::read_to_string(target.root.join("instance.cfg")).unwrap(),
                locked
            );
        }
    } else {
        assert!(
            error.contains("first.jar") || error == INSTANCE_CHANGED,
            "{error}"
        );
    }
    drop(batch);
    drop(stage);
    assert!(!directory.exists(), "{change:?}");
    if replacing {
        assert_eq!(fs::read(&second).unwrap(), b"previous");
        assert_eq!(second.snapshot().unwrap().nlink(), 1);
        let backups = target.root.join(".sheep-resource-backups");
        assert!(!backups.exists() || fs::read_dir(backups).unwrap().next().is_none());
    } else {
        assert!(!second.exists());
    }
    if matches!(change, Change::Edit | Change::Replace) {
        assert_eq!(first.snapshot().unwrap().ino(), identity.get());
        assert_eq!(first.snapshot().unwrap().nlink(), 1);
        let bytes = if matches!(change, Change::Edit) {
            b"external"
        } else {
            b"verified"
        };
        assert_eq!(fs::read(&first).unwrap(), bytes);
    } else {
        assert!(!first.exists());
    }
    if matches!(change, Change::Disable) {
        assert_eq!(alternate.snapshot().unwrap().ino(), identity.get());
        assert_eq!(alternate.snapshot().unwrap().nlink(), 1);
        assert_eq!(fs::read(&alternate).unwrap(), b"verified");
    }
    if matches!(change, Change::Duplicate) {
        assert_eq!(fs::read(alternate).unwrap(), b"other writer");
    }
}

#[test]
fn changed_first_download_aborts_without_a_second_collision() {
    for change in [
        Change::Edit,
        Change::Replace,
        Change::Remove,
        Change::Duplicate,
        Change::Disable,
    ] {
        interrupt_batch(change, false, false);
    }
}

#[test]
fn changed_dependency_does_not_replace_an_installed_root() {
    for change in [
        Change::Edit,
        Change::Replace,
        Change::Remove,
        Change::Duplicate,
        Change::Disable,
    ] {
        interrupt_batch(change, true, false);
    }
}

#[test]
fn instance_replacement_invalidates_an_in_progress_batch() {
    for replacing in [false, true] {
        interrupt_batch(Change::Instance, replacing, false);
    }
}

#[test]
fn final_validation_can_undo_the_last_link_or_restore_the_previous_root() {
    for replacing in [false, true] {
        for change in [
            Change::Edit,
            Change::Replace,
            Change::Remove,
            Change::Duplicate,
            Change::Disable,
            Change::Instance,
        ] {
            interrupt_batch(change, replacing, true);
        }
    }
}

#[test]
fn adding_an_index_during_exchange_keeps_the_previous_version() {
    interrupt_batch(Change::Index, true, true);
}

#[test]
fn locking_an_update_during_exchange_keeps_the_previous_version() {
    interrupt_batch(Change::Lock, true, true);
}

#[test]
fn changed_installed_dependencies_abort_without_deleting_existing_files() {
    for duplicate in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let mut target = catalog(&engine, "mod");
        target.metadata = false;
        let previous = target.folder.join("present.jar");
        let disabled = target.folder.join("present.jar.disabled");
        fs::write(&previous, b"present").unwrap();
        let required = RequiredFile::capture(&target.folder, "present.jar").unwrap();
        let first = target.folder.join("first.jar");
        let second = target.folder.join("second.jar");
        let items = ["first.jar", "second.jar"].map(resource);
        let stage = Stage::create(&target.root).unwrap();
        let mut batch = staged(&stage.0, &items);
        let changed = Cell::new(false);
        let error = target
            .publish_files(&mut batch, None, &[required], || {
                if first.exists() && !changed.replace(true) {
                    if duplicate {
                        fs::write(&disabled, b"user copy").unwrap();
                    } else {
                        let new = target.root.join("new");
                        fs::copy(&previous, &new).unwrap();
                        fs::rename(new, &previous).unwrap();
                    }
                }
                true
            })
            .unwrap_err();
        assert_eq!(error, DEPENDENCY_CHANGED);
        assert!(!first.exists() && !second.exists());
        assert_eq!(fs::read(&previous).unwrap(), b"present");
        if duplicate {
            assert_eq!(fs::read(disabled).unwrap(), b"user copy");
        }
    }
}

#[cfg(unix)]
#[test]
fn tracked_data_pack_replacement_restores_the_archive_on_a_late_index_failure() {
    use std::os::unix::fs::PermissionsExt;
    for change in ["swap", "malformed", "project", "read-only"] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let request = download_target(&engine, "datapacks");
        let folder = engine
            .data
            .join("instances/Seed/minecraft/saves/shared/packs");
        let name = "Local.zip";
        let archive = folder.join(name);
        let index = folder.join(".index/custom.pw.toml");
        fs::create_dir_all(index.parent().unwrap()).unwrap();
        fs::write(&archive, b"original").unwrap();
        let original = archive.snapshot().unwrap().ino();
        let version = if change == "malformed" {
            "123"
        } else {
            r#""old""#
        };
        let data = format!(
            r#"filename = "Local.zip"
[download]
[update.modrinth]
mod-id = "fixture"
version = {version}
"#
        );
        fs::write(&index, &data).unwrap();
        let (target, source) = data_pack_replacement(&engine, &request, &archive, None);
        let mut item = resource(name);
        item.project["slug"] = json!("fixture");
        item.version["project_id"] = json!(if change == "project" {
            "other"
        } else {
            "fixture"
        });
        let items = [item];
        let stage = Stage::create(&target.root).unwrap();
        let mut batch = staged(&stage.0, &items);
        let swapped = Cell::new(false);
        let metadata = index.parent().unwrap();
        let permissions = metadata.snapshot().unwrap().permissions();
        if change == "read-only" {
            fs::set_permissions(metadata, fs::Permissions::from_mode(0o500)).unwrap();
        }
        let error = target
            .publish_files(&mut batch, Some(&source), &[], || {
                if change == "swap" && !stage.0.root.join("0").exists() && !swapped.replace(true) {
                    fs::rename(&index, target.root.join("held")).unwrap();
                    fs::write(&index, &data).unwrap();
                }
                true
            })
            .unwrap_err();
        if change == "read-only" {
            fs::set_permissions(metadata, permissions).unwrap();
            assert_eq!(
                error,
                "Could not save the Packwiz index. Check folder permissions and free space. The original archive was restored."
            );
        }
        assert_eq!(swapped.get(), change == "swap");
        assert!(
            error.contains("metadata changed") || error.contains("Packwiz index"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(&index).unwrap(), data);
        assert_eq!(fs::read(&archive).unwrap(), b"original");
        assert_eq!(archive.snapshot().unwrap().ino(), original);
        assert_eq!(archive.snapshot().unwrap().nlink(), 1);
        assert_eq!(fs::read_dir(index.parent().unwrap()).unwrap().count(), 1);
        assert_eq!(
            fs::read_dir(target.root.join(".sheep-resource-backups"))
                .unwrap()
                .count(),
            0
        );
    }
}

#[test]
fn intact_update_preserves_the_old_archive_and_keeps_disabled_state() {
    for name in ["installed.jar", "installed.jar.disabled"] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let mut target = catalog(&engine, "mod");
        let dest = target.folder.join(name);
        fs::write(&dest, b"previous").unwrap();
        let index = target.folder.join(".index/installed.pw.toml");
        fs::create_dir(index.parent().unwrap()).unwrap();
        let metadata = r#"filename = "installed.jar"
[download]
[update.modrinth]
mod-id = "installed"
version = "old"
"#;
        fs::write(&index, metadata).unwrap();
        let info = target.update_info(name).unwrap();
        assert_eq!(info.index_file, "installed.pw.toml");
        target.resource = Some(info);
        let source = Source {
            file: engine
                .content_for("Seed", &crate::content::ContentFolder::Mods)
                .unwrap()
                .items[0]
                .file_selection(),
            sha512: fingerprint(&dest, false).unwrap().sha512,
        };
        let existing = target.folder.join("present.jar");
        fs::write(&existing, b"dependency").unwrap();
        let required = RequiredFile::capture(&target.folder, "present.jar").unwrap();
        let items = ["added.jar", name].map(resource);
        let stage = Stage::create(&target.root).unwrap();
        let folder = stage.0.root.clone();
        let mut batch = staged(&stage.0, &items);
        let backup = target
            .publish_files(&mut batch, Some(&source), &[required], || true)
            .unwrap()
            .unwrap();
        drop(batch);
        drop(stage);
        assert!(!folder.exists());
        let backup = target.root.join(backup);
        assert_eq!(fs::read(&backup).unwrap(), b"previous");
        assert_eq!(backup.snapshot().unwrap().nlink(), 1);
        assert_eq!(fs::read_to_string(index).unwrap(), metadata);
        assert_eq!(fs::read(existing).unwrap(), b"dependency");
        assert!(!alternate_exists(&target.folder, name));
        for item in items {
            let archive = target.folder.join(item.filename());
            assert_eq!(fs::read(&archive).unwrap(), b"verified");
            assert_eq!(archive.snapshot().unwrap().nlink(), 1);
        }
    }
}

#[test]
fn intact_batch_drops_staging_links_and_keeps_the_reviewed_files() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let target = catalog(&engine, "mod");
    let items = ["first.jar", "second.jar"].map(resource);
    let stage = Stage::create(&target.root).unwrap();
    let directory = stage.0.root.clone();
    let mut batch = staged(&stage.0, &items);
    assert_eq!(
        target
            .publish_files(&mut batch, None, &[], || true)
            .unwrap(),
        None
    );
    drop(batch);
    drop(stage);
    assert!(!directory.exists());
    for item in items {
        let path = target.folder.join(item.filename());
        assert_eq!(fs::read(&path).unwrap(), b"verified");
        assert_eq!(path.snapshot().unwrap().nlink(), 1);
    }
}

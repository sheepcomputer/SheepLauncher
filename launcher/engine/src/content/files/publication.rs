use super::{alternate, regular, revision, tree_entries, variant};
use crate::{
    Reply,
    archive::fs::Folder,
    library::{identity, matches_path},
    storage::documents::Directory,
};
use rustix::fs::{FileType, RenameFlags, renameat_with};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, Metadata},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const CHANGED: &str = "The content changed during installation. Some files were kept. Check the destination folder before trying again.";
const INSTALL: &str = "Could not install the selected content.";

mod work;
pub(in crate::content) use work::Work;

fn tree(
    folder: &Folder,
    root: &Path,
    depth: usize,
    visit: &mut dyn FnMut(&Path, &Metadata) -> Reply<()>,
) -> Reply<()> {
    if depth > 64 {
        return Err(CHANGED.into());
    }
    for name in folder.names()? {
        let path = root.join(&name);
        let meta = folder.metadata(&name).map_err(|_| CHANGED)?;
        match FileType::from_raw_mode(meta.st_mode) {
            FileType::Directory => {
                let child = folder.child(&name).map_err(|_| CHANGED)?;
                let file = File::from(child.0.try_clone().map_err(|_| CHANGED)?);
                visit(&path, &file.metadata().map_err(|_| CHANGED)?)?;
                tree(&child, &path, depth + 1, visit)?;
            }
            FileType::RegularFile => {
                let file = folder.file(&name).map_err(|_| CHANGED)?;
                visit(&path, &file.metadata().map_err(|_| CHANGED)?)?;
            }
            _ => return Err(CHANGED.into()),
        }
    }
    Ok(())
}

fn contents(file: &File, meta: &Metadata) -> Reply<Option<[u8; 32]>> {
    if regular(meta) {
        return Ok(None);
    }
    if !meta.is_dir() {
        return Err(CHANGED.into());
    }
    let mut hash = Sha256::new();
    let folder = Folder(file.try_clone().map_err(|_| CHANGED)?.into());
    tree(&folder, Path::new(""), 0, &mut |path, meta| {
        hash.update(path.as_os_str().as_encoded_bytes());
        hash.update([0]);
        hash.update(revision(meta));
        hash.update([0]);
        Ok(())
    })?;
    Ok(Some(hash.finalize().into()))
}

struct Entry {
    name: String,
    file: File,
    meta: Metadata,
    contents: Option<[u8; 32]>,
    published: bool,
}

impl Entry {
    fn current(&self, directory: &Directory, name: &str) -> bool {
        directory.current_directory()
            && matches_path(&self.file, &directory.root.join(name))
            && self
                .file
                .metadata()
                .is_ok_and(|m| revision(&m) == revision(&self.meta))
            && contents(&self.file, &self.meta).is_ok_and(|value| value == self.contents)
    }

    fn transfer(&mut self, from: &Directory, to: &Directory, source: Option<&str>) -> Reply<()> {
        let source = source.unwrap_or(&self.name);
        if !self.current(from, source) || !to.current_directory() {
            return Err(CHANGED.into());
        }
        renameat_with(
            &from.directory,
            source,
            &to.directory,
            &self.name,
            RenameFlags::NOREPLACE,
        )
        .map_err(|_| INSTALL)?;
        let meta = self.file.metadata().map_err(|_| CHANGED)?;
        if identity(&meta) != identity(&self.meta)
            || !matches_path(&self.file, &to.root.join(&self.name))
            || meta.len() != self.meta.len()
            || meta.mode() != self.meta.mode()
            || meta.nlink() != self.meta.nlink()
            || meta.mtime() != self.meta.mtime()
            || meta.mtime_nsec() != self.meta.mtime_nsec()
            || !to.current_directory()
        {
            return Err(CHANGED.into());
        }
        self.meta = meta;
        Ok(())
    }
}

pub(in crate::content) struct Batch {
    destination: Directory,
    stage: Directory,
    temp: tempfile::TempDir,
    entries: Vec<Entry>,
}

impl Batch {
    pub(in crate::content) fn new(path: &Path) -> Reply<Self> {
        let destination = Directory::open(path, CHANGED, INSTALL)?;
        let temp = tempfile::Builder::new()
            .prefix(".sheep-add-")
            .disable_cleanup(true)
            .tempdir_in(&destination.root)
            .map_err(|_| "Could not stage the selected content.")?;
        let stage = Directory::open(temp.path(), CHANGED, INSTALL)?;
        Ok(Self {
            destination,
            stage,
            temp,
            entries: Vec::new(),
        })
    }

    pub(in crate::content) fn path(&self) -> &Path {
        &self.stage.root
    }

    pub(in crate::content) fn prepare(
        &mut self,
        name: &str,
        build: impl FnOnce(&mut Work, &Path) -> Reply<PathBuf>,
    ) -> Reply<()> {
        if !self.destination.current_directory() || !self.stage.current_directory() {
            return Err(CHANGED.into());
        }
        let mut work = Work::new(self.path())?;
        let target = work.path().join(name);
        let built = build(&mut work, &target);
        if !work.intact() {
            return Err(CHANGED.into());
        }
        let path = built?;
        let (directory, file) = work.open(&path)?;
        let source = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(CHANGED)?;
        let meta = file.metadata().map_err(|_| CHANGED)?;
        let mut entry = Entry {
            name: name.to_owned(),
            contents: contents(&file, &meta)?,
            file,
            meta,
            published: false,
        };
        entry.transfer(&directory, &self.stage, Some(source))?;
        self.entries.push(entry);
        Ok(())
    }

    pub(in crate::content) fn publish(
        mut self,
        section: &str,
        after_first: impl FnOnce() -> Reply<()>,
    ) -> Reply<()> {
        let mut hook = Some(after_first);
        let result = self.entries.iter_mut().try_for_each(|entry| {
            if variant(&self.destination.root, &entry.name, section) {
                return Err(INSTALL.into());
            }
            entry.transfer(&self.stage, &self.destination, None)?;
            entry.published = true;
            if let Some(check) = hook.take() {
                check()?;
            }
            Ok(())
        });
        if result.is_ok()
            && self.entries.iter().all(|entry| {
                entry.current(&self.destination, &entry.name)
                    && !alternate(&self.destination.root, &entry.name, section)
            })
        {
            return Ok(());
        }
        let mut error = result.err().unwrap_or_else(|| CHANGED.to_owned());
        for entry in self
            .entries
            .iter_mut()
            .rev()
            .filter(|entry| entry.published)
        {
            if entry.transfer(&self.destination, &self.stage, None).is_ok() {
                entry.published = false;
            } else {
                error = CHANGED.into();
            }
        }
        Err(error)
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        if self.stage.current_directory()
            && tree_entries(self.path()).is_ok_and(|names| {
                names.iter().all(|name| {
                    self.entries.iter().any(|entry| {
                        !entry.published
                            && &entry.name == name
                            && entry.current(&self.stage, &entry.name)
                    })
                })
            })
        {
            self.temp.disable_cleanup(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write, os::unix::fs::symlink};

    fn prepare(root: &Path) -> Batch {
        let mut batch = Batch::new(root).unwrap();
        for name in ["A.zip", "B.zip"] {
            batch
                .prepare(name, |work, path| {
                    work.write(path, |file| {
                        file.write_all(name.as_bytes()).map_err(|e| e.to_string())
                    })?;
                    Ok(path.to_owned())
                })
                .unwrap();
        }
        batch
    }

    #[test]
    fn late_collision_or_cancellation_removes_only_the_prepared_copies() {
        for conflict in [None, Some("B.zip"), Some("B.zip.disabled")] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let batch = prepare(root);
            let result = batch.publish("resourcepacks", || {
                if let Some(name) = conflict {
                    fs::write(root.join(name), b"existing").unwrap();
                    Ok(())
                } else {
                    Err("cancelled".into())
                }
            });
            assert_eq!(
                result.unwrap_err(),
                if conflict.is_some() {
                    INSTALL
                } else {
                    "cancelled"
                }
            );
            assert_eq!(
                tree_entries(root).unwrap(),
                conflict.into_iter().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn an_opposite_variant_appearing_after_publication_aborts_the_batch() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let result = prepare(root).publish("resourcepacks", || {
            fs::write(root.join("A.zip.disabled"), b"external").unwrap();
            Ok(())
        });
        assert_eq!(result.unwrap_err(), CHANGED);
        assert_eq!(tree_entries(root).unwrap(), ["A.zip.disabled"]);
        assert_eq!(fs::read(root.join("A.zip.disabled")).unwrap(), b"external");
    }

    #[test]
    fn partial_copies_preserve_replacements_and_untracked_files() {
        for replaced in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let mut batch = Batch::new(dir.path()).unwrap();
            let mut foreign = PathBuf::new();
            let result = batch.prepare("World", |work, path| {
                let partial = path.join("level.dat");
                work.write(&partial, |file| {
                    file.write_all(b"same").map_err(|e| e.to_string())
                })?;
                foreign = if replaced {
                    partial
                } else {
                    path.join("external")
                };
                fs::write(path.join("incoming"), b"same").unwrap();
                fs::rename(path.join("incoming"), &foreign).unwrap();
                Err("invalid".into())
            });
            assert_eq!(result.unwrap_err(), CHANGED);
            drop(batch);
            assert_eq!(fs::read(foreign).unwrap(), b"same");
            assert!(!dir.path().join("World").exists());
        }
    }

    #[test]
    fn edited_or_replaced_first_copy_survives_a_conflict_on_the_second() {
        for replaced in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let first = root.join("A.zip");
            let expected = if replaced { b"A.zip" } else { b"other" };
            let mut owner = None;
            let result = prepare(root).publish("resourcepacks", || {
                if replaced {
                    fs::remove_file(&first).unwrap();
                }
                fs::write(&first, expected).unwrap();
                owner = Some(File::open(&first).unwrap());
                fs::write(root.join("B.zip"), b"existing").unwrap();
                Ok(())
            });
            assert_eq!(result.unwrap_err(), CHANGED);
            assert!(matches_path(&owner.unwrap(), &first));
            assert_eq!(fs::read(&first).unwrap(), expected);
            assert_eq!(fs::read(root.join("B.zip")).unwrap(), b"existing");
            assert_eq!(tree_entries(root).unwrap().len(), 2);
        }
    }

    #[test]
    fn a_swapped_staged_file_is_neither_published_nor_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let batch = prepare(root);
        let second = batch.path().join("B.zip");
        let result = batch.publish("resourcepacks", || {
            fs::remove_file(&second).unwrap();
            fs::write(&second, b"replacement").unwrap();
            Ok(())
        });
        assert_eq!(result.unwrap_err(), CHANGED);
        assert!(!root.join("A.zip").exists() && !root.join("B.zip").exists());
        assert_eq!(fs::read(second).unwrap(), b"replacement");
    }

    #[test]
    fn a_retargeted_directory_is_not_used_for_cleanup_or_publication() {
        for replace_stage in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("resources");
            fs::create_dir(&root).unwrap();
            let batch = prepare(&root);
            let path = if replace_stage { batch.path() } else { &root }.to_owned();
            let other = dir.path().join("other");
            fs::create_dir(&other).unwrap();
            fs::write(other.join("B.zip"), b"external").unwrap();
            fs::rename(&path, dir.path().join("moved")).unwrap();
            symlink(&other, &path).unwrap();
            assert_eq!(
                batch.publish("resourcepacks", || Ok(())).unwrap_err(),
                CHANGED
            );
            assert!(path.is_symlink());
            assert_eq!(tree_entries(&other).unwrap(), ["B.zip"]);
            assert_eq!(fs::read(other.join("B.zip")).unwrap(), b"external");
        }
    }

    #[test]
    fn changed_world_contents_survive_rollback_and_invalid_sources_leave_no_partial_copy() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut batch = Batch::new(root).unwrap();
        let failed = batch.prepare("partial", |work, path| {
            work.write(&path.join("partial"), |out| {
                out.write_all(b"partial").unwrap();
                Err("invalid".into())
            })?;
            unreachable!()
        });
        assert_eq!(failed.unwrap_err(), "invalid");
        assert!(tree_entries(batch.path()).unwrap().is_empty());
        batch
            .prepare("World", |work, path| {
                work.write(&path.join("region/region.dat"), |file| {
                    file.write_all(b"before").map_err(|e| e.to_string())
                })?;
                Ok(path.to_owned())
            })
            .unwrap();
        let data = root.join("World/region/region.dat");
        let result = batch.publish("worlds", || {
            fs::write(&data, b"edited").unwrap();
            Err("cancelled".into())
        });
        assert_eq!(result.unwrap_err(), CHANGED);
        assert_eq!(fs::read(&data).unwrap(), b"edited");
    }
}

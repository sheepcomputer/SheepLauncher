use crate::{
    Reply,
    storage::documents::{self, Revision},
};
use rustix::fs::{Dir, Mode, OFlags, RenameFlags, mkdirat, open, openat, renameat_with};
use rustix::io::Errno;
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

pub(super) struct Directory(documents::Directory);

const OPEN_ERROR: &str = "Could not open the skins folder without following links.";
const RESTORE_ERROR: &str =
    "Could not restore the original skin. Reopen the library to see the current files.";
const CLEANUP_ERROR: &str =
    "The library changed, but the original skin could not be removed. Check the skins folder.";

pub(super) fn absolute(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute()
        || path.as_os_str().as_encoded_bytes().contains(&0)
        || path.components().any(|p| p == Component::ParentDir)
    {
        return None;
    }
    let cleaned: PathBuf = path.components().collect();
    if cfg!(target_os = "macos") && (cleaned.starts_with("/tmp") || cleaned.starts_with("/var")) {
        return Some(Path::new("/private").join(cleaned.strip_prefix("/").ok()?));
    }
    Some(cleaned)
}

fn temporary_name() -> String {
    format!(".sheep-skin-{}", Uuid::new_v4().simple())
}

impl Directory {
    pub fn open(path: &Path, create: bool) -> Result<Self, String> {
        let open_directory = || {
            documents::Directory::open(path, super::CHANGED, OPEN_ERROR)
                .map(Self)
                .map_err(|_| OPEN_ERROR.to_owned())
        };
        match open_directory() {
            Err(_) if create => {}
            result => return result,
        }
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let error = OPEN_ERROR;
        let mut fd = open("/", flags, Mode::empty()).map_err(|_| error)?;
        for part in path.components() {
            let Component::Normal(name) = part else {
                continue;
            };
            fd = match openat(&fd, name, flags, Mode::empty()) {
                Err(Errno::NOENT) => {
                    match mkdirat(&fd, name, Mode::from_bits_truncate(0o700)) {
                        Ok(()) | Err(Errno::EXIST) => {}
                        Err(_) => return Err(error.into()),
                    }
                    openat(&fd, name, flags, Mode::empty()).map_err(|_| error)?
                }
                result => result.map_err(|_| error)?,
            };
        }
        open_directory()
    }

    pub fn filenames(&self) -> Result<Vec<String>, String> {
        let error = "Could not read the skins folder.";
        let mut names = Vec::new();
        for entry in Dir::read_from(&self.0.directory).map_err(|_| error)? {
            let entry = entry.map_err(|_| error)?;
            if let Ok(name) = entry.file_name().to_str()
                && super::skin_name(name).is_some()
            {
                names.push(name.to_owned());
            }
        }
        names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        Ok(names)
    }

    pub fn index(&self) -> Reply<Option<Revision>> {
        self.0.read_limited("index.json", super::MAX_INDEX)
    }

    pub fn skin(&self, name: &str) -> Option<Vec<u8>> {
        let bytes = self.0.read_limited(name, super::MAX_TEXTURE).ok()??.bytes;
        super::valid_skin(&bytes).then_some(bytes)
    }

    pub fn publish(
        &self,
        filename: &str,
        bytes: &[u8],
        expected: Option<&Revision>,
    ) -> Reply<Revision> {
        let staged = self.0.stage(bytes.to_vec())?;
        staged.sync_all()?;
        staged.publish(filename, expected)
    }

    pub fn remove_owned(&self, name: &str, file: &Revision) -> Reply<()> {
        self.0.remove(name, file)
    }

    fn move_file(&self, source: &str, target: &str) -> Result<(), Errno> {
        let dir = &self.0.directory;
        renameat_with(dir, source, dir, target, RenameFlags::NOREPLACE)
    }

    fn original_at(&self, name: &str, expected: &Revision) -> Option<Revision> {
        self.0
            .read_limited(name, super::MAX_TEXTURE)
            .ok()?
            .filter(|current| expected.matches(current))
    }

    fn restore(&self, pending: &str, original: &str, revision: &Revision) -> Reply<()> {
        if self.original_at(pending, revision).is_some() {
            self.move_file(pending, original)
                .map_err(|_| RESTORE_ERROR)?;
            self.original_at(original, revision).ok_or(RESTORE_ERROR)?;
        } else {
            self.publish(original, &revision.bytes, None)
                .map_err(|_| RESTORE_ERROR)?;
        }
        Ok(())
    }

    pub fn edit(
        &self,
        original: &str,
        destination: Option<&str>,
        png: &[u8],
        prepare: impl FnOnce() -> Reply<()>,
        save: impl FnOnce() -> Reply<()>,
    ) -> Reply<()> {
        let revision = self
            .0
            .read_limited(original, super::MAX_TEXTURE)?
            .filter(|current| current.bytes == png)
            .ok_or(super::CHANGED)?;
        let published = destination
            .map(|name| {
                self.publish(name, png, None)
                    .map(|file| (name, file))
                    .map_err(|_| "Could not rename this skin. Choose an unused name.")
            })
            .transpose()?;
        let pending = temporary_name();
        let staged = self.0.check(original, Some(&revision)).and_then(|_| {
            self.move_file(original, &pending).map_err(|_| {
                "Could not move the original skin. Check the skins folder and try again.".into()
            })
        });
        let result = if let Err(error) = staged {
            Err(error)
        } else {
            let commit = || {
                prepare()?;
                self.0.check(original, None)?;
                let held = self
                    .original_at(&pending, &revision)
                    .ok_or(super::CHANGED)?;
                if let Some((name, file)) = &published {
                    self.0.check(name, Some(file))?;
                }
                save()?;
                Ok(held)
            };
            match commit() {
                Ok(held) => {
                    if let Some((name, file)) = &published
                        && self.0.check(name, Some(file)).is_err()
                    {
                        self.restore(&pending, original, &revision)?;
                        return Err("The renamed file changed while its model was being saved. The original skin was restored. Reopen the library to check the model.".into());
                    }
                    return self
                        .remove_owned(&pending, &held)
                        .map_err(|_| CLEANUP_ERROR.into());
                }
                Err(error) => {
                    self.restore(&pending, original, &revision)?;
                    Err(error)
                }
            }
        };
        if let Some((name, file)) = published {
            self.remove_owned(name, &file).map_err(|_| super::CHANGED)?;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn skin() -> Vec<u8> {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(64, 64)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        png.into_inner()
    }

    fn pending(root: &Path) -> PathBuf {
        fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".sheep-skin-")
            })
            .unwrap()
    }

    #[test]
    fn changed_staged_or_renamed_skin_preserves_the_original_and_skips_the_index() {
        for change_staged in [false, true] {
            for replace in [false, true] {
                let root = tempfile::tempdir().unwrap();
                let dir = Directory::open(&absolute(root.path()).unwrap(), false).unwrap();
                let png = skin();
                dir.publish("before.png", &png, None).unwrap();
                let new = root.path().join("after.png");
                let changed = || {
                    if change_staged {
                        pending(root.path())
                    } else {
                        new.clone()
                    }
                };
                let external = if replace { png.as_slice() } else { b"external" };
                let result = dir.edit(
                    "before.png",
                    Some("after.png"),
                    &png,
                    || {
                        let path = changed();
                        if replace {
                            fs::remove_file(&path).unwrap();
                        }
                        fs::write(path, external).unwrap();
                        Ok(())
                    },
                    || panic!("model saved for a different file"),
                );
                assert!(result.is_err());
                assert_eq!(dir.skin("before.png").unwrap(), png);
                assert_eq!(fs::read(changed()).unwrap(), external);
                assert_eq!(new.exists(), !change_staged);
            }
        }
    }

    #[test]
    fn file_replacements_during_index_commit_are_preserved() {
        for change_staged in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let dir = Directory::open(&absolute(root.path()).unwrap(), false).unwrap();
            let png = skin();
            dir.publish("before.png", &png, None).unwrap();
            let changed = || {
                if change_staged {
                    pending(root.path())
                } else {
                    root.path().join("after.png")
                }
            };
            let result = dir.edit(
                "before.png",
                Some("after.png"),
                &png,
                || Ok(()),
                || {
                    let path = changed();
                    fs::remove_file(&path).unwrap();
                    fs::write(path, b"external").unwrap();
                    Ok(())
                },
            );
            assert!(result.is_err());
            assert_eq!(fs::read(changed()).unwrap(), b"external");
            assert_eq!(
                dir.skin(if change_staged {
                    "after.png"
                } else {
                    "before.png"
                })
                .unwrap(),
                png
            );
        }
    }

    #[test]
    fn stale_model_index_rolls_back_the_skin_rename() {
        let root = tempfile::tempdir().unwrap();
        let dir = Directory::open(&absolute(root.path()).unwrap(), false).unwrap();
        let png = skin();
        dir.publish("before.png", &png, None).unwrap();
        let index = br#"{"skins":[{"name":"before","model":"SLIM"}]}"#;
        dir.publish("index.json", index, None).unwrap();
        let save =
            super::super::model_update(&dir, "before", "after", super::super::SkinModel::Slim)
                .unwrap();
        let changed = br#"{"skins":[],"other":true}"#;
        let result = dir.edit(
            "before.png",
            Some("after.png"),
            &png,
            || {
                fs::write(root.path().join("index.json"), changed).unwrap();
                Ok(())
            },
            save,
        );
        assert!(result.is_err());
        assert_eq!(dir.skin("before.png").unwrap(), png);
        assert!(!root.path().join("after.png").exists());
        assert_eq!(dir.index().unwrap().unwrap().bytes, changed);
    }

    #[test]
    fn cleanup_failure_after_commit_keeps_the_new_skin() {
        let root = tempfile::tempdir().unwrap();
        let dir = Directory::open(&absolute(root.path()).unwrap(), false).unwrap();
        let png = skin();
        dir.publish("before.png", &png, None).unwrap();
        let result = dir.edit(
            "before.png",
            Some("after.png"),
            &png,
            || Ok(()),
            || {
                fs::remove_file(pending(root.path())).unwrap();
                Ok(())
            },
        );
        assert!(result.unwrap_err().contains("library changed"));
        assert_eq!(dir.skin("after.png").unwrap(), png);
    }

    #[test]
    fn rollback_does_not_unlink_an_external_replacement() {
        let root = tempfile::tempdir().unwrap();
        let dir = Directory::open(&absolute(root.path()).unwrap(), false).unwrap();
        let png = skin();
        dir.publish("before.png", &png, None).unwrap();
        let result = dir.edit(
            "before.png",
            Some("after.png"),
            &png,
            || Ok(()),
            || {
                fs::rename(root.path().join("after.png"), root.path().join("held")).unwrap();
                fs::write(root.path().join("after.png"), "external").unwrap();
                Err("index error".into())
            },
        );
        assert!(result.is_err());
        assert_eq!(dir.skin("before.png").unwrap(), png);
        assert_eq!(
            fs::read(root.path().join("after.png")).unwrap(),
            b"external"
        );
    }
}

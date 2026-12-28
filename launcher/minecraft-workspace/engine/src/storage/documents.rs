use crate::{Reply, library::identity};
use rustix::fs::{
    AtFlags, Mode, OFlags, RenameFlags, fstat, open, openat, renameat_with, statat, unlinkat,
};
use rustix::io::Errno;
use std::fs::{File, Metadata};
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

const LIMIT: usize = 16 * 1024 * 1024;

pub(crate) struct Revision {
    _file: File,
    metadata: Metadata,
    pub(crate) bytes: Vec<u8>,
}

impl Revision {
    pub(crate) fn owned_by_user(&self) -> bool {
        self.metadata.uid() == rustix::process::geteuid().as_raw()
    }

    pub(crate) fn matches(&self, other: &Self) -> bool {
        identity(&self.metadata) == identity(&other.metadata)
            && self.metadata.uid() == other.metadata.uid()
            && self.metadata.mode() == other.metadata.mode()
            && self.metadata.modified().ok() == other.metadata.modified().ok()
            && self.bytes == other.bytes
    }

    fn unchanged(&self, other: &Self) -> bool {
        self.matches(other)
            && self.metadata.ctime() == other.metadata.ctime()
            && self.metadata.ctime_nsec() == other.metadata.ctime_nsec()
    }
}

pub(crate) struct Directory {
    pub(crate) root: PathBuf,
    pub(crate) directory: File,
    stale: &'static str,
    invalid: &'static str,
}

pub(crate) struct Staged<'a> {
    directory: &'a Directory,
    name: String,
    file: File,
    bytes: Vec<u8>,
    complete: bool,
}

impl Staged<'_> {
    pub(crate) fn sync_all(&self) -> Reply<()> {
        self.file.sync_all().map_err(|error| error.to_string())
    }

    pub(crate) fn publish(self, target: &str, expected: Option<&Revision>) -> Reply<Revision> {
        self.directory
            .write(target, expected, &self.name, &self.file, &self.bytes)
    }
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        if self.complete {
            let Ok(Some(current)) = self.directory.read(&self.name) else {
                return;
            };
            if current.bytes != self.bytes {
                return;
            }
        }
        self.directory.remove_owned(&self.name, &self.file);
    }
}

impl Directory {
    fn directory(root: &Path) -> Reply<File> {
        if !root.is_absolute() || root.components().any(|p| matches!(p, Component::ParentDir)) {
            return Err("Invalid document folder.".into());
        }
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mut directory = open("/", flags, Mode::empty()).map_err(|e| e.to_string())?;
        for component in root.components() {
            if let Component::Normal(name) = component {
                directory =
                    openat(&directory, name, flags, Mode::empty()).map_err(|e| e.to_string())?;
            }
        }
        Ok(File::from(directory))
    }

    pub(crate) fn open(root: &Path, stale: &'static str, invalid: &'static str) -> Reply<Self> {
        let root = if cfg!(target_os = "macos")
            && (root.starts_with("/var") || root.starts_with("/tmp"))
        {
            Path::new("/private").join(root.strip_prefix("/").unwrap())
        } else {
            root.to_path_buf()
        };
        Ok(Self {
            directory: Self::directory(&root)?,
            root,
            stale,
            invalid,
        })
    }

    pub(crate) fn current_directory(&self) -> bool {
        Self::directory(&self.root)
            .and_then(|file| file.metadata().map_err(|e| e.to_string()))
            .ok()
            .zip(self.directory.metadata().ok())
            .is_some_and(|(current, original)| identity(&current) == identity(&original))
    }

    pub(crate) fn read(&self, name: &str) -> Reply<Option<Revision>> {
        self.read_limited(name, LIMIT)
    }

    pub(crate) fn read_limited(&self, name: &str, limit: usize) -> Reply<Option<Revision>> {
        let limit = limit.min(LIMIT);
        if !crate::safe_name(name) {
            return Err(self.invalid.into());
        }
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let mut file = match openat(&self.directory, name, flags, Mode::empty()) {
            Ok(fd) => File::from(fd),
            Err(Errno::NOENT) => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let metadata = file.metadata().map_err(|e| e.to_string())?;
        if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() > limit as u64 {
            return Err(self.invalid.into());
        }
        let mut bytes = Vec::new();
        (&mut file)
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 != metadata.len() {
            return Err(self.stale.into());
        }
        Ok(Some(Revision {
            _file: file,
            metadata,
            bytes,
        }))
    }

    pub(crate) fn check(&self, target: &str, expected: Option<&Revision>) -> Reply<()> {
        let current = self.read(target)?;
        let matches = match (expected, current) {
            (None, None) => true,
            (Some(expected), Some(current)) => expected.unchanged(&current),
            _ => false,
        };
        if !matches || !self.current_directory() {
            return Err(self.stale.into());
        }
        Ok(())
    }

    pub(crate) fn publish(
        &self,
        target: &str,
        expected: Option<&Revision>,
        bytes: &[u8],
    ) -> Reply<Revision> {
        self.stage(bytes.to_vec())?.publish(target, expected)
    }

    pub(crate) fn stage(&self, bytes: Vec<u8>) -> Reply<Staged<'_>> {
        if bytes.len() > LIMIT {
            return Err(self.invalid.into());
        }
        let name = format!(".sheep-document-{}", Uuid::new_v4().simple());
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let fd = openat(
            &self.directory,
            &name,
            flags,
            Mode::from_bits_truncate(0o600),
        )
        .map_err(|e| e.to_string())?;
        let mut staged = Staged {
            directory: self,
            name,
            file: File::from(fd),
            bytes,
            complete: false,
        };
        staged
            .file
            .write_all(&staged.bytes)
            .map_err(|e| e.to_string())?;
        staged.complete = true;
        Ok(staged)
    }

    fn remove_owned(&self, name: &str, file: &File) {
        if let (Ok(original), Ok(current)) = (
            fstat(file),
            statat(&self.directory, name, AtFlags::SYMLINK_NOFOLLOW),
        ) && original.st_dev == current.st_dev
            && original.st_ino == current.st_ino
            && current.st_nlink == 1
        {
            let _ = unlinkat(&self.directory, name, AtFlags::empty());
        }
    }

    fn write(
        &self,
        target: &str,
        expected: Option<&Revision>,
        name: &str,
        file: &File,
        bytes: &[u8],
    ) -> Reply<Revision> {
        let staged = file.metadata().map_err(|e| e.to_string())?;
        self.check(target, expected)?;
        let candidate = self.read(name)?.ok_or(self.stale)?;
        if identity(&staged) != identity(&candidate.metadata) || candidate.bytes != bytes {
            return Err(self.stale.into());
        }
        let rename = |flags| renameat_with(&self.directory, name, &self.directory, target, flags);
        let flags = if expected.is_some() {
            RenameFlags::EXCHANGE
        } else {
            RenameFlags::NOREPLACE
        };
        rename(flags).map_err(|e| e.to_string())?;
        let published = || {
            self.read(target).ok().flatten().filter(|current| {
                identity(&staged) == identity(&current.metadata) && current.bytes == bytes
            })
        };
        let displaced = expected.is_none_or(|old| {
            self.read(name)
                .ok()
                .flatten()
                .is_some_and(|current| old.matches(&current))
        });
        if let Some(current) = published()
            && displaced
            && self.current_directory()
            && (expected.is_none() || unlinkat(&self.directory, name, AtFlags::empty()).is_ok())
        {
            return Ok(current);
        }
        if published().is_some()
            && renameat_with(&self.directory, target, &self.directory, name, flags).is_ok()
        {
            return Err(self.stale.into());
        }
        Err(format!(
            "A file changed while saving. Check {target} and {name} before retrying."
        ))
    }

    pub(crate) fn remove(&self, target: &str, published: &Revision) -> Reply<()> {
        let name = format!(".sheep-document-{}", Uuid::new_v4().simple());
        self.check(target, Some(published))?;
        let rename = |from: &str, to: &str| {
            renameat_with(
                &self.directory,
                from,
                &self.directory,
                to,
                RenameFlags::NOREPLACE,
            )
        };
        rename(target, &name).map_err(|e| e.to_string())?;
        if self
            .read(&name)
            .ok()
            .flatten()
            .is_some_and(|current| published.matches(&current))
            && self.current_directory()
            && unlinkat(&self.directory, &name, AtFlags::empty()).is_ok()
        {
            return Ok(());
        }
        rename(&name, target).map_err(|_| format!("Check the preserved file {name}."))?;
        Err(self.stale.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn staged_documents_preserve_external_edits_and_replacements() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let directory = Directory::open(&root, "stale", "invalid").unwrap();
        let target = root.join("export.txt");
        fs::write(&target, b"original").unwrap();
        let original = directory.read("export.txt").unwrap().unwrap();
        for replace in [false, true] {
            let stage = directory.stage(b"preview".to_vec()).unwrap();
            let path = root.join(&stage.name);
            if replace {
                fs::remove_file(&path).unwrap();
                fs::write(&path, b"preview").unwrap();
            } else {
                fs::write(&path, b"changed").unwrap();
            }
            assert!(stage.publish("export.txt", Some(&original)).is_err());
            assert_eq!(fs::read(&target).unwrap(), b"original");
            let expected = if replace { b"preview" } else { b"changed" };
            assert_eq!(fs::read(path).unwrap(), expected);
        }
    }

    #[test]
    fn limited_document_reads_never_accept_a_prefix() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let directory = Directory::open(&root, "stale", "invalid").unwrap();
        fs::write(root.join("export.txt"), b"preview").unwrap();
        assert!(directory.read_limited("export.txt", 6).is_err());
        let read = directory.read_limited("export.txt", 7).unwrap().unwrap();
        assert_eq!(read.bytes, b"preview");
        fs::File::create(root.join("export.txt"))
            .unwrap()
            .set_len(LIMIT as u64 + 1)
            .unwrap();
        assert!(directory.read_limited("export.txt", usize::MAX).is_err());
    }
}

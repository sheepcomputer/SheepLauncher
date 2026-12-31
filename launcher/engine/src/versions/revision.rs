use super::*;
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{library::identity, metadata::MAX_METADATA};
use std::{collections::BTreeMap, io::ErrorKind};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stamp {
    Missing,
    Unavailable,
    File([u8; 32]),
}

impl Stamp {
    pub(super) fn read(path: &Path, limit: u64) -> Self {
        if path.parent().is_none_or(|parent| !safe_dir(parent)) {
            return Self::Unavailable;
        }
        match path.linked_snapshot() {
            Err(error) if error.kind() == ErrorKind::NotFound => return Self::Missing,
            Ok(meta) if meta.is_file() && meta.len() <= limit => {}
            _ => return Self::Unavailable,
        }
        Self::hash(path, limit).map_or(Self::Unavailable, Self::File)
    }

    fn hash(path: &Path, limit: u64) -> Option<[u8; 32]> {
        let mut file = read_file(path, limit).ok()?;
        let meta = file.snapshot().ok()?;
        let mut hash = Sha256::new();
        hash.update(meta.dev().to_le_bytes());
        hash.update(meta.ino().to_le_bytes());
        hash.update(meta.len().to_le_bytes());
        let mut remaining = meta.len();
        let mut buffer = [0; 65536];
        loop {
            let count = file.read(&mut buffer).ok()?;
            if count == 0 {
                break;
            }
            remaining = remaining.checked_sub(count as u64)?;
            hash.update(&buffer[..count]);
        }
        let after = path.linked_snapshot().ok()?;
        (remaining == 0
            && after.is_file()
            && identity(&after) == identity(&meta)
            && after.len() == meta.len()
            && after.ctime() == meta.ctime()
            && after.ctime_nsec() == meta.ctime_nsec())
        .then(|| hash.finalize().into())
    }
}

pub(crate) struct OverrideRevisions<'a> {
    engine: &'a Engine,
    root: &'a Path,
    cancelled: &'a dyn Fn() -> bool,
    originals: BTreeMap<String, (PathBuf, Stamp)>,
}

impl<'a> OverrideRevisions<'a> {
    pub(crate) fn capture(
        engine: &'a Engine,
        root: &'a Path,
        rows: &[Value],
        cancelled: &'a dyn Fn() -> bool,
    ) -> Reply<Self> {
        let mut revisions = Self {
            engine,
            root,
            cancelled,
            originals: BTreeMap::new(),
        };
        revisions.observe(rows)?;
        Ok(revisions)
    }

    fn check_cancelled(&self) -> Reply<()> {
        if (self.cancelled)() || self.engine.stopping() {
            return Err("Aborted".into());
        }
        Ok(())
    }

    pub(crate) fn observe(&mut self, rows: &[Value]) -> Reply<()> {
        for row in rows {
            let uid = text(&row["uid"]);
            if self.originals.contains_key(uid) {
                continue;
            }
            self.check_cancelled()?;
            let path = self
                .engine
                .linked_path(self.root, &format!("patches/{uid}.json"))?;
            let stamp = Stamp::read(&path, MAX_METADATA);
            if stamp == Stamp::Unavailable {
                return Err(format!("Cannot read the {uid} override."));
            }
            self.originals.insert(uid.to_owned(), (path, stamp));
        }
        Ok(())
    }

    pub(crate) fn has_override(&self, uid: &str) -> bool {
        matches!(self.originals.get(uid), Some((_, Stamp::File(_))))
    }

    pub(crate) fn current(&self) -> Reply<bool> {
        for (uid, (path, original)) in &self.originals {
            self.check_cancelled()?;
            let resolved = self
                .engine
                .linked_path(self.root, &format!("patches/{uid}.json"));
            if resolved.as_ref().ok() != Some(path) || Stamp::read(path, MAX_METADATA) != *original
            {
                return Ok(false);
            }
        }
        self.check_cancelled()?;
        Ok(true)
    }
}

#[derive(Default)]
pub(super) struct Files(BTreeMap<PathBuf, (u64, Stamp)>);

impl Files {
    pub(super) fn capture(root: &Path, rows: &[Value]) -> Self {
        let mut files = BTreeMap::new();
        let mut record = |path: PathBuf, limit| {
            let stamp = Stamp::read(&path, limit);
            files.insert(path, (limit, stamp));
        };
        for row in rows {
            let uid = text(&row["uid"]);
            if !uid_valid(uid) {
                continue;
            }
            record(root.join("patches").join(format!("{uid}.json")), MAX_PATCH);
            if let Some(token) = uid
                .strip_prefix("custom.jarmod.")
                .filter(|s| Uuid::parse_str(s).is_ok())
            {
                record(
                    root.join("jarmods").join(format!("{token}.jar")),
                    imports::MAX_JAR,
                );
            }
        }
        record(root.join("libraries/customjar-1.jar"), imports::MAX_JAR);
        Self(files)
    }

    pub(super) fn revision(&self, pack: &str) -> String {
        let mut hash = Sha256::new();
        hash.update(pack.as_bytes());
        for (path, (_, stamp)) in &self.0 {
            hash.update(path.as_os_str().as_encoded_bytes());
            hash.update([0]);
            match stamp {
                Stamp::Missing => hash.update([0]),
                Stamp::Unavailable => hash.update([1]),
                Stamp::File(value) => {
                    hash.update([2]);
                    hash.update(value);
                }
            }
        }
        hex::encode(hash.finalize())
    }

    pub(super) fn patches_current(&self, root: &Path) -> bool {
        let patches = root.join("patches");
        self.0.iter().all(|(path, &(limit, stamp))| {
            path.parent() != Some(patches.as_path()) || Stamp::read(path, limit) == stamp
        })
    }

    pub(super) fn present(&self, path: &Path) -> Result<bool, String> {
        let &(limit, stamp) = self.0.get(path).ok_or(CHANGED)?;
        if stamp == Stamp::Unavailable || Stamp::read(path, limit) != stamp {
            return Err(CHANGED.into());
        }
        Ok(stamp != Stamp::Missing)
    }

    pub(super) fn matches_backup(&self, path: &Path, backup: &Path) -> bool {
        self.0.get(path).is_some_and(|&(limit, stamp)| {
            matches!(stamp, Stamp::File(_)) && Stamp::read(backup, limit) == stamp
        })
    }
}

use super::*;
use crate::library::identity;
use std::{collections::BTreeMap, io::ErrorKind, os::unix::fs::MetadataExt};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stamp {
    Missing,
    Unavailable,
    File([u8; 32]),
}

impl Stamp {
    fn read(path: &Path, limit: u64) -> Self {
        if path.parent().is_none_or(|parent| !safe_dir(parent)) {
            return Self::Unavailable;
        }
        match path.symlink_metadata() {
            Err(error) if error.kind() == ErrorKind::NotFound => return Self::Missing,
            Ok(meta) if meta.is_file() && meta.len() <= limit => {}
            _ => return Self::Unavailable,
        }
        Self::hash(path, limit).map_or(Self::Unavailable, Self::File)
    }

    fn hash(path: &Path, limit: u64) -> Option<[u8; 32]> {
        let mut file = read_file(path, limit).ok()?;
        let meta = file.metadata().ok()?;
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
        let after = path.symlink_metadata().ok()?;
        (remaining == 0
            && after.is_file()
            && identity(&after) == identity(&meta)
            && after.len() == meta.len()
            && after.ctime() == meta.ctime()
            && after.ctime_nsec() == meta.ctime_nsec())
        .then(|| hash.finalize().into())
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

use super::{
    CHANGED, Directory, File, Folder, INSTALL, Metadata, Path, PathBuf, Reply, identity, regular,
    revision, tree,
};
use std::{collections::BTreeMap, path::Component};

#[derive(PartialEq)]
enum Created {
    Directory((u64, u64)),
    File(String),
}

impl Created {
    fn stamp(meta: &Metadata) -> Reply<Self> {
        if meta.is_dir() {
            Ok(Self::Directory(identity(meta)))
        } else if regular(meta) {
            Ok(Self::File(revision(meta)))
        } else {
            Err(CHANGED.into())
        }
    }
}

pub(in crate::content) struct Work {
    temp: tempfile::TempDir,
    directory: Directory,
    created: BTreeMap<PathBuf, Created>,
}

impl Work {
    pub(super) fn new(root: &Path) -> Reply<Self> {
        let temp = tempfile::Builder::new()
            .disable_cleanup(true)
            .tempdir_in(root)
            .map_err(|_| INSTALL)?;
        let directory = Directory::open(temp.path(), CHANGED, INSTALL)?;
        Ok(Self {
            temp,
            directory,
            created: BTreeMap::new(),
        })
    }

    pub(in crate::content) fn path(&self) -> &Path {
        &self.directory.root
    }

    fn root(&self) -> Reply<Folder> {
        Ok(Folder(
            self.directory
                .directory
                .try_clone()
                .map_err(|_| CHANGED)?
                .into(),
        ))
    }

    pub(in crate::content) fn create_dir(&mut self, path: &Path) -> Reply<Folder> {
        let mut folder = self.root()?;
        let mut current = self.path().to_owned();
        for part in path
            .strip_prefix(self.path())
            .map_err(|_| CHANGED)?
            .components()
        {
            let Component::Normal(name) = part else {
                return Err(CHANGED.into());
            };
            let name = name
                .to_str()
                .filter(|value| crate::safe_name(value))
                .ok_or(CHANGED)?;
            current.push(name);
            let expected = self.created.get(&current);
            folder = if expected.is_some() {
                folder.child(name).map_err(|_| CHANGED)?
            } else {
                folder.create(name).map_err(|_| INSTALL)?
            };
            let file = File::from(folder.0.try_clone().map_err(|_| CHANGED)?);
            let stamp = Created::stamp(&file.metadata().map_err(|_| CHANGED)?)?;
            if let Some(expected) = expected {
                if expected != &stamp {
                    return Err(CHANGED.into());
                }
            } else {
                self.created.insert(current.clone(), stamp);
            }
        }
        Ok(folder)
    }

    pub(in crate::content) fn write(
        &mut self,
        path: &Path,
        fill: impl FnOnce(&mut File) -> Reply<()>,
    ) -> Reply<()> {
        let parent = self.create_dir(path.parent().ok_or(CHANGED)?)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| crate::safe_name(n))
            .ok_or(CHANGED)?;
        let mut file = parent.output(name, 0o600).map_err(|_| INSTALL)?;
        let result = fill(&mut file);
        let stamp = Created::stamp(&file.metadata().map_err(|_| CHANGED)?)?;
        self.created.insert(path.to_owned(), stamp);
        result
    }

    pub(super) fn open(&self, path: &Path) -> Reply<(Directory, File)> {
        let stamp = self.created.get(path).ok_or(CHANGED)?;
        let parent = Directory::open(path.parent().ok_or(CHANGED)?, CHANGED, INSTALL)?;
        let file = match stamp {
            Created::Directory(_) => File::from(Folder::open(path).map_err(|_| CHANGED)?.0),
            Created::File(_) => crate::library::read_file(path, u64::MAX)?,
        };
        if &Created::stamp(&file.metadata().map_err(|_| CHANGED)?)? != stamp {
            return Err(CHANGED.into());
        }
        Ok((parent, file))
    }

    fn count_owned(&self) -> Reply<usize> {
        if !self.directory.current_directory() {
            return Err(CHANGED.into());
        }
        let mut count = 0;
        tree(&self.root()?, self.path(), 0, &mut |path, meta| {
            if self.created.get(path) != Some(&Created::stamp(meta)?) {
                return Err(CHANGED.into());
            }
            count += 1;
            Ok(())
        })?;
        Ok(count)
    }

    pub(super) fn intact(&self) -> bool {
        self.count_owned() == Ok(self.created.len())
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        if self.count_owned().is_ok() {
            self.temp.disable_cleanup(false);
        }
    }
}

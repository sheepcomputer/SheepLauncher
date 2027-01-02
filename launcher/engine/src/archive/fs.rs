use crate::platform_fs::{self, EntryMetadata};
use crate::platform_fs::{MetadataExt, Snapshot};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

pub(crate) fn copy_regular(
    mut input: File,
    output: &mut impl Write,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    // A Windows writer can change bytes without advancing either timestamp.
    // Keep other readers working but exclude writes until the handle closes.
    #[cfg(windows)]
    input
        .try_lock_shared()
        .map_err(|_| "The source file is in use.")?;
    let before = input.snapshot().map_err(|e| e.to_string())?;
    if !before.is_file() || before.nlink() != 1 {
        return Err("Expected a regular, unlinked file.".into());
    }
    let mut remaining = before.len();
    let mut buffer = [0; 64 * 1024];
    while remaining != 0 {
        if cancel() {
            return Err("Aborted".into());
        }
        let limit = remaining.min(buffer.len() as u64) as usize;
        input
            .read_exact(&mut buffer[..limit])
            .map_err(|e| e.to_string())?;
        output
            .write_all(&buffer[..limit])
            .map_err(|e| e.to_string())?;
        remaining -= limit as u64;
    }
    let after = input.snapshot().map_err(|e| e.to_string())?;
    if before.len() != after.len()
        || before.ctime() != after.ctime()
        || before.ctime_nsec() != after.ctime_nsec()
        || before.mtime() != after.mtime()
        || before.mtime_nsec() != after.mtime_nsec()
    {
        return Err("The source file changed during copying.".into());
    }
    Ok(())
}

pub(crate) struct Folder(pub File);

impl Folder {
    pub fn open(path: &Path) -> io::Result<Self> {
        platform_fs::open_directory(path).map(Self)
    }

    pub fn child(&self, name: &str) -> io::Result<Self> {
        platform_fs::directory_at(&self.0, name).map(Self)
    }

    pub fn create(&self, name: &str) -> io::Result<Self> {
        platform_fs::mkdir_at(&self.0, name)?;
        self.child(name)
    }

    pub fn names(&self) -> Result<Vec<String>, String> {
        let error = "Could not read an instance folder.";
        let mut names = Vec::new();
        for entry in platform_fs::names(&self.0, super::MAX_ENTRIES + 1).map_err(|_| error)? {
            let name = entry
                .to_str()
                .ok_or("An instance filename cannot be represented on this system.")?;
            if !matches!(name, "." | "..") {
                names.push(name.to_owned());
            }
            if names.len() > super::MAX_ENTRIES {
                return Err("The selected instance has too many files to export.".into());
            }
        }
        names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        Ok(names)
    }

    pub fn metadata(&self, name: &str) -> io::Result<EntryMetadata> {
        platform_fs::snapshot_at(&self.0, name)
    }

    pub fn file(&self, name: &str) -> io::Result<File> {
        let file = platform_fs::read_at(&self.0, name)?;
        let meta = file.snapshot()?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    }

    pub fn output(&self, name: &str, mode: u32) -> io::Result<File> {
        platform_fs::create_at(&self.0, name, mode, false)
    }

    pub fn read(&self, name: &str, limit: usize) -> Option<Vec<u8>> {
        let file = self.file(name).ok()?;
        let mut data = Vec::new();
        file.take(limit as u64 + 1).read_to_end(&mut data).ok()?;
        (data.len() <= limit).then_some(data)
    }
}

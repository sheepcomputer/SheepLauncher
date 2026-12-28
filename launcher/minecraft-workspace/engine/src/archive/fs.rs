use rustix::fs::{AtFlags, Dir, Mode, OFlags, mkdirat, open, openat, statat};
use rustix::io::Errno;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const DIR: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
const READ: OFlags = OFlags::RDONLY
    .union(OFlags::NONBLOCK)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
const WRITE: OFlags = OFlags::WRONLY
    .union(OFlags::CREATE)
    .union(OFlags::EXCL)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

pub(crate) fn copy_regular(
    mut input: File,
    output: &mut impl Write,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    let before = input.metadata().map_err(|e| e.to_string())?;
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
    let after = input.metadata().map_err(|e| e.to_string())?;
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

pub(crate) struct Folder(pub OwnedFd);

impl Folder {
    pub fn open(path: &Path) -> Result<Self, Errno> {
        open(path, DIR, Mode::empty()).map(Self)
    }

    pub fn child(&self, name: &str) -> Result<Self, Errno> {
        openat(&self.0, name, DIR, Mode::empty()).map(Self)
    }

    pub fn create(&self, name: &str) -> Result<Self, Errno> {
        mkdirat(&self.0, name, Mode::from_bits_truncate(0o700))?;
        self.child(name)
    }

    pub fn names(&self) -> Result<Vec<String>, String> {
        let error = "Could not read an instance folder.";
        let mut names = Vec::new();
        for entry in Dir::read_from(&self.0).map_err(|_| error)? {
            let entry = entry.map_err(|_| error)?;
            let name = entry
                .file_name()
                .to_str()
                .map_err(|_| "An instance filename cannot be represented on this system.")?;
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

    pub fn metadata(&self, name: &str) -> Result<rustix::fs::Stat, Errno> {
        statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW)
    }

    pub fn file(&self, name: &str) -> Result<File, Errno> {
        let file = File::from(openat(&self.0, name, READ, Mode::empty())?);
        let meta = file.metadata().map_err(|_| Errno::IO)?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Err(Errno::INVAL);
        }
        Ok(file)
    }

    pub fn output(&self, name: &str, mode: u32) -> Result<File, Errno> {
        openat(&self.0, name, WRITE, Mode::from_bits_truncate(mode as _)).map(File::from)
    }

    pub fn read(&self, name: &str, limit: usize) -> Option<Vec<u8>> {
        let file = self.file(name).ok()?;
        let mut data = Vec::new();
        file.take(limit as u64 + 1).read_to_end(&mut data).ok()?;
        (data.len() <= limit).then_some(data)
    }
}

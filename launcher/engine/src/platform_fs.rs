//! Filesystem operations used for identity checks and guarded publication.
use std::{
    fs::{self, File},
    io,
    path::Path,
};

#[cfg(unix)]
pub use std::{fs::Metadata, os::unix::fs::MetadataExt};
#[cfg(windows)]
pub use windows::{Metadata, MetadataExt};

pub(crate) trait Snapshot {
    fn snapshot(&self) -> io::Result<Metadata>;
    fn linked_snapshot(&self) -> io::Result<Metadata> {
        self.snapshot()
    }
}

impl Snapshot for File {
    fn snapshot(&self) -> io::Result<Metadata> {
        #[cfg(unix)]
        return self.metadata();
        #[cfg(windows)]
        windows::snapshot(self)
    }
}

impl Snapshot for Path {
    fn snapshot(&self) -> io::Result<Metadata> {
        #[cfg(unix)]
        return self.metadata();
        #[cfg(windows)]
        windows::attributes(self, false)?.snapshot()
    }

    fn linked_snapshot(&self) -> io::Result<Metadata> {
        #[cfg(unix)]
        return self.symlink_metadata();
        #[cfg(windows)]
        windows::attributes(self, true)?.snapshot()
    }
}

pub(crate) fn open_read(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
    }
    #[cfg(windows)]
    windows::regular(path, false)
}

#[allow(dead_code)]
pub(crate) fn open_write(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        File::options()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
    }
    #[cfg(windows)]
    windows::regular(path, true)
}

pub(crate) fn open_directory(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(path)
    }
    #[cfg(windows)]
    windows::directory(path)
}

pub(crate) fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(windows)]
    {
        path.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    }
}

pub(crate) fn rename_exclusive(source: &Path, target: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE).map_err(Into::into)
    }
    #[cfg(windows)]
    windows::rename_exclusive(source, target)
}

pub(crate) fn exchange(source: &Path, target: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, source, CWD, target, RenameFlags::EXCHANGE).map_err(Into::into)
    }
    #[cfg(windows)]
    windows::exchange(source, target)
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        ffi::OsString,
        os::windows::{
            ffi::{OsStrExt, OsStringExt},
            fs::OpenOptionsExt,
            io::AsRawHandle,
        },
    };
    use windows_sys::Win32::Storage::FileSystem::*;

    #[derive(Clone, Debug)]
    pub struct Metadata {
        inner: fs::Metadata,
        volume: u64,
        index: u64,
        links: u64,
        modified: i64,
        changed: i64,
        attributes: u32,
    }

    impl Metadata {
        pub fn is_dir(&self) -> bool {
            self.attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 && self.inner.is_dir()
        }
        pub fn is_file(&self) -> bool {
            self.attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 && self.inner.is_file()
        }
        pub fn is_symlink(&self) -> bool {
            self.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        }
        pub fn len(&self) -> u64 {
            self.inner.len()
        }
        pub fn modified(&self) -> io::Result<std::time::SystemTime> {
            self.inner.modified()
        }
        pub fn permissions(&self) -> fs::Permissions {
            self.inner.permissions()
        }
    }

    pub trait MetadataExt {
        fn dev(&self) -> u64;
        fn ino(&self) -> u64;
        fn nlink(&self) -> u64;
        fn mtime(&self) -> i64;
        fn mtime_nsec(&self) -> i64;
        fn ctime(&self) -> i64;
        fn ctime_nsec(&self) -> i64;
        fn mode(&self) -> u32;
    }

    impl MetadataExt for Metadata {
        fn dev(&self) -> u64 {
            self.volume
        }
        fn ino(&self) -> u64 {
            self.index
        }
        fn nlink(&self) -> u64 {
            self.links
        }
        fn mtime(&self) -> i64 {
            self.modified.div_euclid(10_000_000) - 11_644_473_600
        }
        fn mtime_nsec(&self) -> i64 {
            self.modified.rem_euclid(10_000_000) * 100
        }
        fn ctime(&self) -> i64 {
            self.changed.div_euclid(10_000_000) - 11_644_473_600
        }
        fn ctime_nsec(&self) -> i64 {
            self.changed.rem_euclid(10_000_000) * 100
        }
        fn mode(&self) -> u32 {
            self.attributes
        }
    }

    pub(super) fn snapshot(file: &File) -> io::Result<Metadata> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let mut basic = FILE_BASIC_INFO::default();
        let handle = file.as_raw_handle();
        // Both calls write into correctly sized structures for this live handle.
        if unsafe { GetFileInformationByHandle(handle, &mut info) } == 0
            || unsafe {
                GetFileInformationByHandleEx(
                    handle,
                    FileBasicInfo,
                    (&mut basic as *mut FILE_BASIC_INFO).cast(),
                    size_of::<FILE_BASIC_INFO>() as u32,
                )
            } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        if index == 0 || info.nNumberOfLinks == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Missing filesystem identity",
            ));
        }
        Ok(Metadata {
            inner: file.metadata()?,
            volume: info.dwVolumeSerialNumber.into(),
            index,
            links: info.nNumberOfLinks.into(),
            modified: basic.LastWriteTime,
            changed: basic.ChangeTime,
            attributes: basic.FileAttributes,
        })
    }

    pub(super) fn attributes(path: &Path, nofollow: bool) -> io::Result<File> {
        let flags = FILE_FLAG_BACKUP_SEMANTICS
            | if nofollow {
                FILE_FLAG_OPEN_REPARSE_POINT
            } else {
                0
            };
        File::options()
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(flags)
            .open(path)
    }

    pub(super) fn regular(path: &Path, write: bool) -> io::Result<File> {
        let _parent = pin(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let file = File::options()
            .read(!write)
            .write(write)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        if !file.snapshot()?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    }

    pub(super) fn directory(path: &Path) -> io::Result<File> {
        let file = File::options()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        if !file.snapshot()?.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        Ok(file)
    }

    pub(super) struct PinnedPath {
        path: std::path::PathBuf,
        _pins: Vec<File>,
    }

    impl AsRef<Path> for PinnedPath {
        fn as_ref(&self) -> &Path {
            &self.path
        }
    }

    impl std::ops::Deref for PinnedPath {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.path
        }
    }

    pub(super) fn pin(path: &Path) -> io::Result<PinnedPath> {
        if !path.is_absolute()
            || path
                .components()
                .any(|part| part == std::path::Component::ParentDir)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // Reopen from the volume root, denying deletion of each ancestor
        // until the operation finishes. A reparse point aborts the traversal.
        let mut pins = Vec::new();
        for ancestor in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
            let file = File::options()
                .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
                .open(ancestor)?;
            if !file.snapshot()?.is_dir() {
                return Err(io::ErrorKind::NotADirectory.into());
            }
            pins.push(file);
        }
        Ok(PinnedPath {
            path: path.to_owned(),
            _pins: pins,
        })
    }

    pub(super) fn child(parent: &File, name: &Path) -> io::Result<PinnedPath> {
        if !matches!(
            name.components().next(),
            Some(std::path::Component::Normal(_))
        ) || name.components().count() != 1
            || name.as_os_str().encode_wide().any(|c| c == b':' as u16)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut buffer = vec![0; 32768];
        // The buffer length is in UTF-16 code units, including space for the terminator.
        let len = unsafe {
            GetFinalPathNameByHandleW(
                parent.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                0,
            )
        } as usize;
        if len == 0 || len >= buffer.len() {
            return Err(io::Error::last_os_error());
        }
        let mut path = pin(Path::new(&OsString::from_wide(&buffer[..len])))?;
        if crate::library::identity(&parent.snapshot()?)
            != crate::library::identity(&path.linked_snapshot()?)
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        path.path.push(name);
        Ok(path)
    }

    pub(super) fn rename_exclusive(source: &Path, target: &Path) -> io::Result<()> {
        use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
        let _source_parent = pin(source.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let _target_parent = pin(target.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let wide = |path: &Path| {
            path.as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<_>>()
        };
        let source = wide(source);
        let target = wide(target);
        if source[..source.len() - 1].contains(&0) || target[..target.len() - 1].contains(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // No flags means no replacement and no cross-volume copy.
        if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn exchange(source: &Path, target: &Path) -> io::Result<()> {
        exchange_with(source, target, rename_exclusive)
    }

    fn exchange_with(
        source: &Path,
        target: &Path,
        move_entry: impl Fn(&Path, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let _source_parent = pin(source.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let _target_parent = pin(target.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        // Windows has no atomic rename exchange. Keep the displaced entry under
        // a unique name and never overwrite a concurrently created destination.
        let hold =
            target.with_file_name(format!(".sheep-exchange-{}", uuid::Uuid::new_v4().simple()));
        let original = crate::library::identity(&target.linked_snapshot()?);
        let replacement = crate::library::identity(&source.linked_snapshot()?);
        let matches = |path: &Path, expected| {
            path.linked_snapshot()
                .is_ok_and(|meta| crate::library::identity(&meta) == expected)
        };
        let preserved =
            || io::Error::other(format!("Check the preserved entry {}", hold.display()));
        let restore_original = || {
            if matches(&hold, original) && move_entry(&hold, target).is_ok() {
                Ok(())
            } else {
                Err(preserved())
            }
        };
        move_entry(target, &hold)?;
        if !matches(&hold, original) || !matches(source, replacement) {
            restore_original()?;
            return Err(io::ErrorKind::InvalidData.into());
        }
        if let Err(error) = move_entry(source, target) {
            restore_original()?;
            return Err(error);
        }
        if !matches(target, replacement)
            || !matches(&hold, original)
            || move_entry(&hold, source).is_err()
        {
            if matches(target, replacement) && move_entry(target, source).is_ok() {
                restore_original()?;
                return Err(io::ErrorKind::InvalidData.into());
            }
            return Err(preserved());
        }
        Ok(())
    }
    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn private_file_rejects_read_access_for_everyone() {
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join("synthetic");
            drop(crate::platform_fs::create_user_file(&path).unwrap());
            let is_private = || crate::platform_fs::private_owner(&File::open(&path).unwrap());
            assert!(is_private());
            // Use a SID so the test works with localized Windows group names.
            let status = std::process::Command::new("icacls.exe")
                .arg(&path)
                .args(["/grant", "*S-1-1-0:R"])
                .output()
                .unwrap()
                .status;
            assert!(status.success());
            assert!(!is_private());
        }

        #[test]
        fn pin_blocks_directory_rename_until_released() {
            let root = tempfile::tempdir().unwrap();
            let original = root.path().join("original");
            let renamed = root.path().join("renamed");
            fs::create_dir(&original).unwrap();
            let pin = pin(&original).unwrap();
            assert!(fs::rename(&original, &renamed).is_err());
            drop(pin);
            fs::rename(&original, &renamed).unwrap();
        }

        #[test]
        fn failed_exchange_restores_both_entries() {
            for fail_at in [2, 3] {
                let root = tempfile::tempdir().unwrap();
                let source = root.path().join("staged");
                let target = root.path().join("current");
                fs::write(&source, b"next").unwrap();
                fs::write(&target, b"previous").unwrap();
                let step = std::cell::Cell::new(0);
                let result = exchange_with(&source, &target, |from, to| {
                    step.set(step.get() + 1);
                    if step.get() == fail_at {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                    rename_exclusive(from, to)
                });
                assert!(result.is_err());
                assert_eq!(fs::read(&source).unwrap(), b"next");
                assert_eq!(fs::read(&target).unwrap(), b"previous");
                assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
            }
        }

        #[test]
        fn missing_stage_after_first_move_restores_target() {
            let root = tempfile::tempdir().unwrap();
            let source = root.path().join("staged");
            let target = root.path().join("current");
            fs::write(&source, b"next").unwrap();
            fs::write(&target, b"previous").unwrap();
            let result = exchange_with(&source, &target, |from, to| {
                rename_exclusive(from, to)?;
                if from == target {
                    fs::remove_file(&source)?;
                }
                Ok(())
            });
            assert!(result.is_err());
            assert_eq!(fs::read(&target).unwrap(), b"previous");
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        }
    }
}

pub(crate) fn rename_at(
    from: &File,
    source: impl AsRef<Path>,
    to: &File,
    target: impl AsRef<Path>,
    exchange: bool,
) -> io::Result<()> {
    #[cfg(unix)]
    {
        use rustix::fs::{RenameFlags, renameat_with};
        let flags = if exchange {
            RenameFlags::EXCHANGE
        } else {
            RenameFlags::NOREPLACE
        };
        renameat_with(from, source.as_ref(), to, target.as_ref(), flags).map_err(Into::into)
    }
    #[cfg(windows)]
    {
        let source = windows::child(from, source.as_ref())?;
        let target = windows::child(to, target.as_ref())?;
        if exchange {
            windows::exchange(&source, &target)
        } else {
            windows::rename_exclusive(&source, &target)
        }
    }
}

pub(crate) fn unlink_at(directory: &File, name: impl AsRef<Path>) -> io::Result<()> {
    #[cfg(unix)]
    return rustix::fs::unlinkat(directory, name.as_ref(), rustix::fs::AtFlags::empty())
        .map_err(Into::into);
    #[cfg(windows)]
    fs::remove_file(windows::child(directory, name.as_ref())?)
}

pub(crate) fn link_at(
    from: &File,
    source: impl AsRef<Path>,
    to: &File,
    target: impl AsRef<Path>,
) -> io::Result<()> {
    #[cfg(unix)]
    return rustix::fs::linkat(
        from,
        source.as_ref(),
        to,
        target.as_ref(),
        rustix::fs::AtFlags::empty(),
    )
    .map_err(Into::into);
    #[cfg(windows)]
    fs::hard_link(
        windows::child(from, source.as_ref())?,
        windows::child(to, target.as_ref())?,
    )
}

pub(crate) fn read_at(directory: &File, name: impl AsRef<Path>) -> io::Result<File> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, openat};
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        openat(directory, name.as_ref(), flags, Mode::empty())
            .map(File::from)
            .map_err(Into::into)
    }
    #[cfg(windows)]
    open_read(&windows::child(directory, name.as_ref())?)
}

pub(crate) fn create_at(
    directory: &File,
    name: impl AsRef<Path>,
    mode: u32,
    read: bool,
) -> io::Result<File> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, openat};
        let flags = if read { OFlags::RDWR } else { OFlags::WRONLY };
        let flags = flags | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        openat(
            directory,
            name.as_ref(),
            flags,
            Mode::from_bits_truncate(mode as _),
        )
        .map(File::from)
        .map_err(Into::into)
    }
    #[cfg(windows)]
    {
        let _ = mode;
        File::options()
            .read(read)
            .write(true)
            .create_new(true)
            .open(windows::child(directory, name.as_ref())?)
    }
}

pub(crate) fn directory_at(directory: &File, name: impl AsRef<Path>) -> io::Result<File> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, openat};
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        openat(directory, name.as_ref(), flags, Mode::empty())
            .map(File::from)
            .map_err(Into::into)
    }
    #[cfg(windows)]
    open_directory(&windows::child(directory, name.as_ref())?)
}

pub(crate) fn mkdir_at(directory: &File, name: impl AsRef<Path>) -> io::Result<()> {
    #[cfg(unix)]
    return rustix::fs::mkdirat(directory, name.as_ref(), rustix::fs::Mode::RWXU)
        .map_err(Into::into);
    #[cfg(windows)]
    fs::create_dir(windows::child(directory, name.as_ref())?)
}

#[cfg(unix)]
pub(crate) struct EntryMetadata(rustix::fs::Stat);

#[cfg(unix)]
// The widths and signedness of stat fields vary across Unix targets.
#[allow(clippy::unnecessary_cast)]
impl EntryMetadata {
    pub(crate) fn is_dir(&self) -> bool {
        rustix::fs::FileType::from_raw_mode(self.0.st_mode) == rustix::fs::FileType::Directory
    }

    pub(crate) fn is_file(&self) -> bool {
        rustix::fs::FileType::from_raw_mode(self.0.st_mode) == rustix::fs::FileType::RegularFile
    }

    pub(crate) fn dev(&self) -> u64 {
        self.0.st_dev as u64
    }
    pub(crate) fn ino(&self) -> u64 {
        self.0.st_ino as u64
    }
    pub(crate) fn nlink(&self) -> u64 {
        self.0.st_nlink as u64
    }
    pub(crate) fn len(&self) -> u64 {
        self.0.st_size as u64
    }
    pub(crate) fn ctime(&self) -> i64 {
        self.0.st_ctime as i64
    }
    pub(crate) fn ctime_nsec(&self) -> i64 {
        self.0.st_ctime_nsec as i64
    }
    pub(crate) fn mtime(&self) -> i64 {
        self.0.st_mtime as i64
    }
    pub(crate) fn mtime_nsec(&self) -> i64 {
        self.0.st_mtime_nsec as i64
    }
}

#[cfg(windows)]
pub(crate) type EntryMetadata = Metadata;

pub(crate) fn snapshot_at(directory: &File, name: impl AsRef<Path>) -> io::Result<EntryMetadata> {
    #[cfg(unix)]
    return rustix::fs::statat(
        directory,
        name.as_ref(),
        rustix::fs::AtFlags::SYMLINK_NOFOLLOW,
    )
    .map(EntryMetadata)
    .map_err(Into::into);
    #[cfg(windows)]
    windows::child(directory, name.as_ref())?.linked_snapshot()
}

pub(crate) fn names(directory: &File, limit: usize) -> io::Result<Vec<std::ffi::OsString>> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        rustix::fs::Dir::read_from(directory)?
            .filter_map(|entry| match entry {
                Ok(entry) if matches!(entry.file_name().to_bytes(), b"." | b"..") => None,
                Ok(entry) => Some(Ok(std::ffi::OsStr::from_bytes(
                    entry.file_name().to_bytes(),
                )
                .to_owned())),
                Err(error) => Some(Err(error.into())),
            })
            .take(limit)
            .collect()
    }
    #[cfg(windows)]
    {
        let path = windows::child(directory, Path::new("placeholder"))?;
        fs::read_dir(path.parent().unwrap())?
            .take(limit)
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect()
    }
}

pub(crate) fn open_tree(path: &Path, create: bool) -> io::Result<File> {
    use std::path::Component;
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut ancestors = path.ancestors().collect::<Vec<_>>().into_iter().rev();
    let mut parent = open_directory(ancestors.next().ok_or(io::ErrorKind::InvalidInput)?)?;
    for child in ancestors {
        let name = child.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        parent = match directory_at(&parent, name) {
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                match mkdir_at(&parent, name) {
                    Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                        return Err(error);
                    }
                    _ => {}
                }
                directory_at(&parent, name)?
            }
            result => result?,
        };
    }
    Ok(parent)
}

#[cfg(windows)]
pub(crate) fn pin_directory(path: &Path) -> io::Result<impl AsRef<Path>> {
    windows::pin(path)
}

pub(crate) fn private_directory() -> fs::DirBuilder {
    #[allow(unused_mut)]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
}

pub(crate) fn private_file() -> fs::OpenOptions {
    #[allow(unused_mut)]
    let mut options = File::options();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

pub(crate) fn symlink(source: impl AsRef<Path>, target: impl AsRef<Path>) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(source, target);
    #[cfg(windows)]
    {
        if source.as_ref().is_dir() {
            std::os::windows::fs::symlink_dir(source, target)
        } else {
            std::os::windows::fs::symlink_file(source, target)
        }
    }
}

pub(crate) fn writable(meta: &Metadata) -> bool {
    #[cfg(unix)]
    return meta.mode() & 0o222 != 0;
    #[cfg(windows)]
    {
        !meta.permissions().readonly()
    }
}

pub(crate) fn readable(meta: &Metadata) -> bool {
    #[cfg(unix)]
    return meta.mode() & 0o444 != 0;
    #[cfg(windows)]
    {
        let _ = meta;
        true
    }
}

#[cfg(unix)]
pub(crate) fn private_owner(file: &File) -> bool {
    file.snapshot().is_ok_and(|meta| {
        meta.uid() == rustix::process::geteuid().as_raw() && meta.mode() & 0o077 == 0
    })
}

#[cfg(windows)]
pub(crate) use security::{create_user_file, owned_by_user, owner, private_owner};

#[cfg(windows)]
pub(crate) mod security {
    use super::*;
    use std::{
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        ptr::null_mut,
    };
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::{
            Authorization::{GetSecurityInfo, SE_FILE_OBJECT, SE_KERNEL_OBJECT, SE_OBJECT_TYPE},
            *,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    fn with_user_sid<T>(use_sid: impl FnOnce(PSID) -> io::Result<T>) -> io::Result<T> {
        let mut raw = null_mut();
        // OpenProcessToken returns an owned handle on success.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut storage = [0usize; 64];
        let mut length = 0;
        // The aligned buffer holds TOKEN_USER and its SID throughout the callback.
        unsafe {
            if GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                storage.as_mut_ptr().cast(),
                size_of_val(&storage) as u32,
                &mut length,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            use_sid((*storage.as_ptr().cast::<TOKEN_USER>()).User.Sid)
        }
    }

    /// Derive a local endpoint from the account and physical frontend lock.
    /// A Windows exclusive file lock also prevents reading a rendezvous file.
    pub fn frontend_pipe_name(lock: &File) -> io::Result<String> {
        use sha2::{Digest, Sha256};

        let metadata = lock.snapshot()?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        with_user_sid(|sid| {
            // The SID belongs to the live token buffer for this callback.
            let bytes =
                unsafe { std::slice::from_raw_parts(sid.cast::<u8>(), GetLengthSid(sid) as usize) };
            let mut digest = Sha256::new();
            digest.update(bytes);
            digest.update(metadata.dev().to_le_bytes());
            digest.update(metadata.ino().to_le_bytes());
            Ok(format!(
                r"\\.\pipe\SheepLauncher-{}",
                hex::encode(digest.finalize())
            ))
        })
    }

    pub fn create_frontend_pipe(
        name: &str,
        first: bool,
        instances: u32,
        limit: u32,
    ) -> io::Result<File> {
        use windows_sys::Win32::{
            Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE},
            Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
            System::Pipes::*,
        };

        let name: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
        with_user_sid(|sid| {
            // The ACL and descriptor stay on the stack until CreateNamedPipeW
            // copies them. Only this account gets access to the local pipe.
            unsafe {
                let mut storage = [0u32; 64];
                let acl = storage.as_mut_ptr().cast::<ACL>();
                let mut descriptor = SECURITY_DESCRIPTOR::default();
                let ptr = std::ptr::from_mut(&mut descriptor).cast();
                if InitializeAcl(acl, size_of_val(&storage) as u32, ACL_REVISION) == 0
                    || AddAccessAllowedAce(acl, ACL_REVISION, GENERIC_READ | GENERIC_WRITE, sid)
                        == 0
                    || InitializeSecurityDescriptor(ptr, 1) == 0
                    || SetSecurityDescriptorOwner(ptr, sid, 0) == 0
                    || SetSecurityDescriptorDacl(ptr, 1, acl, 0) == 0
                {
                    return Err(io::Error::last_os_error());
                }
                let attributes = SECURITY_ATTRIBUTES {
                    nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: ptr,
                    bInheritHandle: 0,
                };
                let flags = if first {
                    FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    0
                };
                let handle = CreateNamedPipeW(
                    name.as_ptr(),
                    PIPE_ACCESS_DUPLEX | flags,
                    PIPE_TYPE_MESSAGE
                        | PIPE_READMODE_MESSAGE
                        | PIPE_NOWAIT
                        | PIPE_REJECT_REMOTE_CLIENTS,
                    instances,
                    2,
                    limit,
                    100,
                    &attributes,
                );
                if handle == INVALID_HANDLE_VALUE {
                    return Err(io::Error::last_os_error());
                }
                Ok(File::from_raw_handle(handle))
            }
        })
    }

    pub fn open_frontend_pipe(name: &str) -> io::Result<File> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::{
            Storage::FileSystem::{SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT},
            System::Pipes::{PIPE_NOWAIT, PIPE_READMODE_MESSAGE, SetNamedPipeHandleState},
        };

        let pipe = File::options()
            .read(true)
            .write(true)
            .share_mode(0)
            .security_qos_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
            .open(name)?;
        // Named pipes are kernel objects. SE_FILE_OBJECT fails with
        // ERROR_INVALID_PARAMETER on Windows even for a private endpoint.
        if !Descriptor::read_object(&pipe, true, SE_KERNEL_OBJECT)
            .is_some_and(|info| info.private())
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // Keep the client read bounded even if the GUI stops processing work.
        let mode = PIPE_NOWAIT | PIPE_READMODE_MESSAGE;
        if unsafe { SetNamedPipeHandleState(pipe.as_raw_handle(), &mode, null_mut(), null_mut()) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(pipe)
    }

    // Elevated tokens can default to Administrators as owner. Set the account
    // owner at creation and let the caller check the inherited ACL before writing.
    pub(crate) fn create_user_file(path: &Path) -> io::Result<File> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE},
            Storage::FileSystem::{
                CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ,
            },
        };
        let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
        if name.contains(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        name.push(0);
        with_user_sid(|sid| {
            // The descriptor references the live token buffer only during CreateFileW.
            unsafe {
                let mut descriptor = SECURITY_DESCRIPTOR::default();
                let ptr = std::ptr::from_mut(&mut descriptor).cast();
                if InitializeSecurityDescriptor(ptr, 1) == 0
                    || SetSecurityDescriptorOwner(ptr, sid, 0) == 0
                {
                    return Err(io::Error::last_os_error());
                }
                let attributes = SECURITY_ATTRIBUTES {
                    nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: ptr,
                    bInheritHandle: 0,
                };
                let handle = CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_DELETE,
                    &attributes,
                    CREATE_NEW,
                    FILE_ATTRIBUTE_NORMAL,
                    null_mut(),
                );
                if handle == INVALID_HANDLE_VALUE {
                    return Err(io::Error::last_os_error());
                }
                Ok(File::from_raw_handle(handle))
            }
        })
    }

    struct Descriptor {
        descriptor: PSECURITY_DESCRIPTOR,
        owner: PSID,
        acl: *mut ACL,
    }

    impl Drop for Descriptor {
        fn drop(&mut self) {
            // GetSecurityInfo allocates the descriptor and owns both pointers within it.
            unsafe {
                LocalFree(self.descriptor);
            }
        }
    }

    impl Descriptor {
        fn read(file: &File, private: bool) -> Option<Self> {
            Self::read_object(file, private, SE_FILE_OBJECT)
        }

        fn read_object(file: &File, private: bool, object_type: SE_OBJECT_TYPE) -> Option<Self> {
            let mut descriptor = null_mut();
            let mut owner = null_mut();
            let mut acl = null_mut();
            let flags = OWNER_SECURITY_INFORMATION
                | if private {
                    DACL_SECURITY_INFORMATION
                } else {
                    0
                };
            // The returned owner and ACL live as long as the descriptor allocation.
            if unsafe {
                GetSecurityInfo(
                    file.as_raw_handle(),
                    object_type,
                    flags,
                    &mut owner,
                    null_mut(),
                    &mut acl,
                    null_mut(),
                    &mut descriptor,
                )
            } != 0
            {
                return None;
            }
            let info = Self {
                descriptor,
                owner,
                acl,
            };
            (!info.owner.is_null()).then_some(info)
        }

        fn owned_by_user(&self) -> bool {
            with_user_sid(|sid| Ok(unsafe { EqualSid(self.owner, sid) != 0 })).unwrap_or(false)
        }

        fn private(&self) -> bool {
            if self.acl.is_null() || !self.owned_by_user() {
                return false;
            }
            // Only ordinary allow entries for the current user, SYSTEM and local
            // administrators can provide access to credentials.
            unsafe {
                for index in 0..u32::from((*self.acl).AceCount) {
                    let mut entry = null_mut();
                    if GetAce(self.acl, index, &mut entry) == 0 {
                        return false;
                    }
                    let header = &*entry.cast::<ACE_HEADER>();
                    if header.AceType == 1 {
                        continue;
                    }
                    if header.AceType != 0
                        || usize::from(header.AceSize) < size_of::<ACCESS_ALLOWED_ACE>()
                    {
                        return false;
                    }
                    let sid =
                        std::ptr::addr_of_mut!((*entry.cast::<ACCESS_ALLOWED_ACE>()).SidStart)
                            .cast();
                    if EqualSid(sid, self.owner) == 0
                        && IsWellKnownSid(sid, WinLocalSystemSid) == 0
                        && IsWellKnownSid(sid, WinBuiltinAdministratorsSid) == 0
                    {
                        return false;
                    }
                }
            }
            true
        }
    }

    pub(crate) fn owned_by_user(file: &File) -> bool {
        Descriptor::read(file, false).is_some_and(|info| info.owned_by_user())
    }

    pub(crate) fn private_owner(file: &File) -> bool {
        Descriptor::read(file, true).is_some_and(|info| info.private())
    }

    pub(crate) fn owner(file: &File) -> Option<Vec<u8>> {
        let info = Descriptor::read(file, false)?;
        // The owner SID is valid for the descriptor lifetime. Copy it before
        // freeing the descriptor so later changes cannot rewrite this snapshot.
        unsafe {
            let length = GetLengthSid(info.owner);
            if length == 0 {
                return None;
            }
            Some(std::slice::from_raw_parts(info.owner.cast::<u8>(), length as usize).to_vec())
        }
    }
}

#[cfg(windows)]
pub(crate) fn directory_lock(file: &File) -> io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
    };
    let info = file.snapshot()?;
    let name = format!("Local\\SheepLauncher-{}-{}", info.dev(), info.ino())
        .encode_utf16()
        .chain([0])
        .collect::<Vec<_>>();
    // Exclusivity comes from the named object's lifetime, so the lock can
    // move across threads without requiring thread-affine mutex ownership.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let status = unsafe { GetLastError() };
    if handle.is_null() {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let owned = unsafe { OwnedHandle::from_raw_handle(handle) };
    if status == ERROR_ALREADY_EXISTS {
        return Err(io::ErrorKind::WouldBlock.into());
    }
    Ok(owned)
}

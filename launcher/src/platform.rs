#[cfg(not(windows))]
#[path = "macos.rs"]
mod macos;
#[cfg(not(windows))]
pub use macos::*;

#[cfg(windows)]
#[path = "windows.rs"]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg_attr(windows, allow(dead_code))]
pub struct TabTarget {
    #[cfg(not(windows))]
    pub fullscreen: bool,
    #[cfg(not(windows))]
    pub window_id: u32,
    #[cfg(not(windows))]
    pub top_inset: f64,
    pub width: u32,
    pub height: u32,
    #[cfg(not(windows))]
    pub selection_path: std::path::PathBuf,
}

use crate::keybindings::{GroupAction, InstanceAction, PaneAction};

#[derive(Clone, Copy)]
#[cfg_attr(windows, allow(dead_code))]
pub enum GameShortcut {
    Settings,
    Palette,
    NewTab,
    RenameTab,
    CloseTab,
    NextTab,
    PreviousTab,
    FocusTabBar,
    Pane(PaneAction),
    Group(GroupAction),
    Instance(InstanceAction),
}

pub fn executable(path: &std::path::Path) -> std::io::Result<bool> {
    let metadata = path.metadata()?;
    if !metadata.is_file() {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Ok(metadata.permissions().mode() & 0o111 != 0)
    }
    #[cfg(windows)]
    {
        Ok(path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")))
    }
}

pub fn open_file(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        let file = options.open(path)?;
        let metadata = file.metadata()?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        return Ok(file);
    }
    #[cfg(unix)]
    options.open(path)
}

#[cfg(unix)]
pub fn open_folder(path: &std::path::Path) -> std::io::Result<()> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg(path)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("Finder couldn’t open this folder."))
    }
}

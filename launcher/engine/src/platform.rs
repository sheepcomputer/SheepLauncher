#[cfg(windows)]
pub fn lock_preferences_directory(
    path: &std::path::Path,
) -> std::io::Result<impl AsRef<std::path::Path>> {
    struct Guard<P> {
        folder: P,
        _lock: std::os::windows::io::OwnedHandle,
    }
    impl<P: AsRef<std::path::Path>> AsRef<std::path::Path> for Guard<P> {
        fn as_ref(&self) -> &std::path::Path {
            self.folder.as_ref()
        }
    }
    let folder = crate::platform_fs::pin_directory(path)?;
    let directory = crate::platform_fs::open_directory(path)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    loop {
        match crate::platform_fs::directory_lock(&directory) {
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            guard => {
                return Ok(Guard {
                    folder,
                    _lock: guard?,
                });
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatingSystem {
    MacOs,
    Windows,
    Linux,
    Other,
}

impl OperatingSystem {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other
        }
    }

    pub const fn minecraft_name(self) -> &'static str {
        match self {
            Self::MacOs => "osx",
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::Other => "unknown",
        }
    }
}

#[cfg(windows)]
pub use crate::platform_fs::security::{
    create_frontend_pipe, frontend_pipe_name, open_frontend_pipe,
};

#[cfg(test)]
mod tests {
    use super::OperatingSystem::*;

    #[test]
    fn minecraft_os_names_do_not_alias_linux() {
        assert_eq!(MacOs.minecraft_name(), "osx");
        assert_eq!(Windows.minecraft_name(), "windows");
        assert_eq!(Linux.minecraft_name(), "linux");
        assert_eq!(Other.minecraft_name(), "unknown");
        #[cfg(windows)]
        assert_eq!(super::OperatingSystem::current(), Windows);
    }
}

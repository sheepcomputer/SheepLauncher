//! Host OS identifiers used in Mojang manifests. JVM architecture is selected separately.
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

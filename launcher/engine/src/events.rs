pub enum Event {
    LibraryChanged,
    Import(ImportProgress),
    Launch(LaunchEvent),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportProgress {
    pub id: String,
    pub percent: u64,
    pub can_cancel: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountRecovery {
    SignIn,
    Reauthenticate { account_id: String },
}

#[derive(Debug, PartialEq, Eq)]
pub struct LaunchEvent {
    pub id: String,
    pub state: LaunchState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogLevel {
    Launcher,
    Trace,
    Debug,
    Info,
    Message,
    Warning,
    Error,
    Fatal,
    #[default]
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DownloadFailure {
    pub file: String,
    pub url: String,
    pub reason: String,
    pub error_code: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchChoice {
    Cancel,
    Continue,
    ContinueWithoutProfiler,
}

pub struct LaunchResponse {
    pub launch_id: String,
    pub prompt_id: String,
    pub choice: LaunchChoice,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LaunchIdentity {
    pub profile_id: String,
    pub username: String,
}

#[cfg(windows)]
#[derive(Debug)]
pub struct GameProcess(pub(crate) std::os::windows::io::OwnedHandle);

#[cfg(windows)]
impl std::os::windows::io::AsRawHandle for GameProcess {
    fn as_raw_handle(&self) -> std::os::windows::io::RawHandle {
        self.0.as_raw_handle()
    }
}

#[cfg(windows)]
impl PartialEq for GameProcess {
    fn eq(&self, other: &Self) -> bool {
        std::os::windows::io::AsRawHandle::as_raw_handle(self)
            == std::os::windows::io::AsRawHandle::as_raw_handle(other)
    }
}

#[cfg(windows)]
impl Eq for GameProcess {}

#[derive(Debug, PartialEq, Eq)]
pub enum LaunchState {
    Progress(LaunchProgress),
    Log {
        message: String,
        level: LogLevel,
    },
    Started {
        pid: u32,
        #[cfg(windows)]
        process: Option<GameProcess>,
        identity: Option<LaunchIdentity>,
        hide_launcher: bool,
    },
    ProfilerWait {
        prompt_id: String,
        name: String,
        message: String,
    },
    MemoryPressure {
        prompt_id: String,
        message: String,
    },
    DownloadFailure {
        prompt_id: String,
        failures: Vec<DownloadFailure>,
    },
    Exited {
        quit_after_game_stop: bool,
        exit_code: Option<i32>,
        account_recovery: Option<AccountRecovery>,
        error: Option<String>,
        download_failures: Vec<DownloadFailure>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchProgress {
    pub status: ProgressStatus,
    pub subtasks: Vec<LaunchSubtask>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSubtask {
    pub id: String,
    pub status: ProgressStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressStatus {
    pub message: String,
    pub details: String,
    pub current: Option<i64>,
    pub total: Option<i64>,
}

impl ProgressStatus {
    pub fn range(&self) -> Option<(i64, i64)> {
        let (current, total) = (self.current?, self.total?);
        (current >= 0 && total > 0).then_some((current.min(total), total))
    }
}

impl From<&str> for LogLevel {
    fn from(level: &str) -> Self {
        match level {
            "LAUNCHER" => Self::Launcher,
            "TRACE" => Self::Trace,
            "DEBUG" => Self::Debug,
            "INFO" => Self::Info,
            "MESSAGE" => Self::Message,
            "WARNING" | "WARN" => Self::Warning,
            "ERROR" | "CRITICAL" => Self::Error,
            "FATAL" => Self::Fatal,
            _ => Self::Unknown,
        }
    }
}

impl LaunchState {
    pub(crate) fn aborted() -> Self {
        Self::Exited {
            quit_after_game_stop: false,
            exit_code: Some(-1),
            error: Some("Aborted".into()),
            account_recovery: None,
            download_failures: Vec::new(),
        }
    }

    pub(crate) fn progress(message: String, current: i64, total: i64) -> Self {
        Self::Progress(LaunchProgress {
            status: ProgressStatus {
                message,
                details: String::new(),
                current: Some(current),
                total: Some(total),
            },
            subtasks: Vec::new(),
        })
    }
}

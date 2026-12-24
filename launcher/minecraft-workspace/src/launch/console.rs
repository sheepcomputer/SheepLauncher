use crate::backend::LogLevel;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_LINE: usize = 32 * 1024;
const MAX_INSTANCES: usize = 24;
const OVERFLOW: &str =
    "[The console limit was reached. Minecraft is still writing to its log files.]\n";

#[derive(Clone, Copy)]
struct Limits {
    lines: usize,
    stop_on_overflow: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            lines: 100_000,
            stop_on_overflow: true,
        }
    }
}

impl Limits {
    fn from_config(config: &str) -> Self {
        let defaults = Self::default();
        Self {
            lines: crate::client::setting(config, "ConsoleMaxLines")
                .and_then(|lines| lines.parse().ok())
                .filter(|lines| (10_000..=1_000_000).contains(lines))
                .unwrap_or(defaults.lines),
            stop_on_overflow: crate::client::setting(config, "ConsoleOverflowStop")
                .map_or(defaults.stop_on_overflow, |value| {
                    !value.eq_ignore_ascii_case("false") && value != "0"
                }),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Display {
    pub wrap: bool,
    pub colors: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            wrap: true,
            colors: true,
        }
    }
}

#[derive(Default)]
struct Log {
    lines: VecDeque<(String, LogLevel)>,
    bytes: usize,
    revision: u64,
    launch_revision: u64,
    cleared: bool,
    paused: bool,
    limits: Limits,
    stopped: bool,
}

type Buffer = Arc<Mutex<Log>>;
static LOGS: LazyLock<Mutex<VecDeque<(PathBuf, Buffer)>>> =
    LazyLock::new(|| Mutex::new(VecDeque::new()));
static REVISION: AtomicU64 = AtomicU64::new(1);

fn open(instance: &Path) -> Buffer {
    let mut logs = LOGS.lock().unwrap();
    let log = logs
        .iter()
        .position(|(path, _)| path == instance)
        .and_then(|index| logs.remove(index))
        .unwrap_or_else(|| (instance.to_owned(), Arc::new(Mutex::new(Log::default()))));
    let buffer = Arc::clone(&log.1);
    logs.push_back(log);
    if logs.len() > MAX_INSTANCES {
        logs.pop_front();
    }
    buffer
}

pub(crate) fn begin(instance: &Path, editor_open: bool) {
    let buffer = open(instance);
    let mut log = buffer.lock().unwrap();
    let revision = REVISION.fetch_add(1, Ordering::Relaxed);
    *log = Log {
        paused: editor_open && log.paused,
        revision,
        launch_revision: revision,
        ..Log::default()
    };
}

pub(crate) fn set_limits(instance: &Path, config: &str) {
    open(instance).lock().unwrap().limits = Limits::from_config(config);
}

static DISPLAY: LazyLock<Mutex<Display>> = LazyLock::new(|| Mutex::new(Display::default()));

pub(crate) fn display() -> Display {
    *DISPLAY.lock().unwrap()
}

pub(crate) fn configure_display(config: &str) {
    let enabled = |key| crate::client::setting(config, key).is_none_or(|value| value != "false");
    *DISPLAY.lock().unwrap() = Display {
        wrap: enabled("ConsoleWrapLines"),
        colors: enabled("ConsoleColors"),
    };
}

pub(crate) fn set_paused(instance: &Path, paused: bool) {
    let buffer = open(instance);
    let mut log = buffer.lock().unwrap();
    if log.paused != paused {
        log.paused = paused;
        log.revision = REVISION.fetch_add(1, Ordering::Relaxed);
    }
}

pub(crate) fn backend_line(instance: &Path, message: &str, level: LogLevel) {
    let buffer = open(instance);
    let mut log = buffer.lock().unwrap();
    for line in message.lines() {
        append(&mut log, line, level);
    }
}

pub(crate) fn report(instance: &Path, message: &str) {
    let message = format!("[Launcher] {message}");
    backend_line(instance, &message, LogLevel::Launcher);
}

fn append(log: &mut Log, line: &str, mut level: LogLevel) {
    if log.paused || log.stopped {
        return;
    }
    let mut line = if line.len() > MAX_LINE {
        level = LogLevel::Warning;
        "[An overlong console line was omitted.]\n".into()
    } else {
        line.to_owned()
    };
    if !line.ends_with('\n') {
        line.push('\n');
    }
    let max_lines = log.limits.lines;
    if log.limits.stop_on_overflow
        && (log.lines.len() + 1 >= max_lines || log.bytes + line.len() + OVERFLOW.len() > MAX_BYTES)
    {
        line = OVERFLOW.to_owned();
        level = LogLevel::Warning;
        log.stopped = true;
    }
    log.bytes += line.len();
    log.lines.push_back((line, level));
    while log.bytes > MAX_BYTES || log.lines.len() > max_lines {
        if let Some((old, _)) = log.lines.pop_front() {
            log.bytes -= old.len();
        }
    }
    log.revision = REVISION.fetch_add(1, Ordering::Relaxed);
}

fn buffer(instance: &Path) -> Option<Buffer> {
    LOGS.lock()
        .unwrap()
        .iter()
        .find_map(|(path, log)| (path == instance).then(|| Arc::clone(log)))
}

pub(crate) struct Snapshot {
    pub revision: u64,
    pub launch_revision: u64,
    pub text: String,
    pub levels: Vec<LogLevel>,
    pub show_saved_log: bool,
    pub paused: bool,
}

pub(crate) fn snapshot_changed(instance: &Path, previous: Option<u64>) -> Option<Snapshot> {
    let buffer = buffer(instance)?;
    let log = buffer.lock().unwrap();
    if previous == Some(log.revision) {
        return None;
    }
    let mut text = String::with_capacity(log.bytes);
    let mut levels = Vec::with_capacity(log.lines.len());
    for (line, level) in &log.lines {
        text.push_str(line);
        levels.push(*level);
    }
    Some(Snapshot {
        revision: log.revision,
        launch_revision: log.launch_revision,
        text,
        levels,
        show_saved_log: log.launch_revision == 0 && !log.cleared && log.lines.is_empty(),
        paused: log.paused,
    })
}

pub(crate) fn clear(instance: &Path, launch_revision: u64) -> bool {
    let buffer = open(instance);
    let mut log = buffer.lock().unwrap();
    if log.launch_revision != launch_revision {
        return false;
    }
    log.lines.clear();
    log.bytes = 0;
    log.stopped = false;
    log.cleared = true;
    log.revision = REVISION.fetch_add(1, Ordering::Relaxed);
    true
}

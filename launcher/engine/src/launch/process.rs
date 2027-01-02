use super::*;
use crate::{
    metadata::Profile,
    platform_fs::{MetadataExt, Snapshot, open_directory, open_write},
    runtime::Java,
};
#[cfg(unix)]
use std::os::unix::{
    io::AsRawFd,
    process::{CommandExt, ExitStatusExt},
};
#[cfg(windows)]
mod windows;
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
};
#[cfg(windows)]
pub(crate) use windows::ProcessGroup;

const MAX_OUTPUT_LINE: usize = 1024 * 1024;
const OMITTED: &str = "[An overlong console line was omitted.]";

#[derive(Default)]
struct Output {
    line: Vec<u8>,
    discarding: bool,
    logs: super::logs::Stream,
}

impl Output {
    fn emit(&mut self, log: &mut impl FnMut(&str, &str)) {
        self.line.retain(|byte| *byte != b'\r');
        let line = String::from_utf8_lossy(&self.line);
        self.logs.push(line.trim_end_matches('\n'), log);
        self.line.clear();
    }

    fn drain(
        &mut self,
        pipe: &mut Option<impl Read>,
        log: &mut impl FnMut(&str, &str),
    ) -> Result<usize, String> {
        let Some(reader) = pipe.as_mut() else {
            return Ok(0);
        };
        let mut bytes = [0u8; 16384];
        match reader.read(&mut bytes) {
            Ok(0) => {
                *pipe = None;
                self.finish(log);
                Ok(0)
            }
            Ok(size) => {
                for part in bytes[..size].split_inclusive(|byte| *byte == b'\n') {
                    let ended = part.ends_with(b"\n");
                    if !self.discarding {
                        if self.line.len() + part.len() > MAX_OUTPUT_LINE {
                            self.line.clear();
                            self.logs.flush(&mut *log);
                            log("WARNING", OMITTED);
                            self.discarding = true;
                        } else {
                            self.line.extend_from_slice(part);
                        }
                    }
                    if ended {
                        if !self.discarding {
                            self.emit(log);
                        }
                        self.discarding = false;
                    }
                }
                Ok(size)
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) =>
            {
                Ok(0)
            }
            Err(e) => Err(e.to_string()),
        }
    }

    fn finish(&mut self, log: &mut impl FnMut(&str, &str)) {
        if !self.line.is_empty() {
            self.emit(log);
        }
        self.logs.flush(log);
    }
}

struct Running(Child, Output, Output, #[cfg(windows)] ProcessGroup);

struct Client {
    pid: u32,
    _profiler: Option<Running>,
}

#[cfg(unix)]
fn nonblocking(pipe: &impl std::os::fd::AsFd) -> Result<(), String> {
    use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
    let flags = fcntl_getfl(pipe).map_err(|e| e.to_string())?;
    fcntl_setfl(pipe, flags | OFlags::NONBLOCK).map_err(|e| e.to_string())
}

impl Running {
    fn spawn(mut cmd: Command, log: bool, stdin: bool) -> Result<Self, String> {
        #[cfg(unix)]
        cmd.process_group(0);
        #[cfg(windows)]
        let group = ProcessGroup::new(&mut cmd)?;
        if stdin {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }
        if log {
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        } else {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
        let process = Self(
            cmd.spawn().map_err(|error| match error.raw_os_error() {
                Some(code) => std::io::Error::from_raw_os_error(code).to_string(),
                None => error.kind().to_string(),
            })?,
            Output::default(),
            Output::default(),
            #[cfg(windows)]
            group,
        );
        #[cfg(windows)]
        {
            let mut process = process;
            process.3.assign(&mut process.0)?;
            Ok(process)
        }
        #[cfg(unix)]
        {
            if let Some(input) = &process.0.stdin {
                nonblocking(input)?;
            }
            if let Some(output) = &process.0.stdout {
                nonblocking(output)?;
            }
            if let Some(error) = &process.0.stderr {
                nonblocking(error)?;
            }
            Ok(process)
        }
    }

    fn drain(&mut self, mut log: impl FnMut(&str, &str)) -> Result<usize, String> {
        #[cfg(unix)]
        let (stdout, stderr) = (
            self.1.drain(&mut self.0.stdout, &mut log)?,
            self.2.drain(&mut self.0.stderr, &mut log)?,
        );
        #[cfg(windows)]
        let (stdout, stderr) = (
            windows::drain(&mut self.1, &mut self.0.stdout, &mut log)?,
            windows::drain(&mut self.2, &mut self.0.stderr, &mut log)?,
        );
        Ok(stdout + stderr)
    }

    fn finish(&mut self, mut log: impl FnMut(&str, &str)) -> Result<(), String> {
        let mut remaining = 4_usize * 1024 * 1024;
        while remaining > 0 {
            let bytes = self.drain(&mut log)?;
            if bytes == 0 {
                break;
            }
            remaining = remaining.saturating_sub(bytes);
        }
        self.1.finish(&mut log);
        self.2.finish(&mut log);
        Ok(())
    }

    #[cfg(unix)]
    fn poll(&self, writing: bool) {
        let mut fds = [
            libc::pollfd {
                fd: self.0.stdout.as_ref().map_or(-1, AsRawFd::as_raw_fd),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: self.0.stderr.as_ref().map_or(-1, AsRawFd::as_raw_fd),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: if writing {
                    self.0.stdin.as_ref().map_or(-1, AsRawFd::as_raw_fd)
                } else {
                    -1
                },
                events: libc::POLLOUT,
                revents: 0,
            },
        ];
        unsafe {
            libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 30);
        }
    }

    #[cfg(windows)]
    fn poll(&self, _: bool) {
        std::thread::sleep(Duration::from_millis(30));
    }

    #[cfg(unix)]
    fn write(
        &mut self,
        bytes: &[u8],
        cancelled: &dyn Fn() -> bool,
        mut log: impl FnMut(&str, &str),
    ) -> io::Result<()> {
        let mut pending = bytes;
        while !pending.is_empty() {
            if cancelled() {
                return Err(io::Error::other("Aborted"));
            }
            self.drain(&mut log).map_err(io::Error::other)?;
            if self.0.try_wait()?.is_some() {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "Game crashed."));
            }
            let input = self
                .0
                .stdin
                .as_mut()
                .ok_or_else(|| io::Error::other("Game input is unavailable."))?;
            match input.write(pending) {
                Ok(0) => return Err(io::Error::other("Game input closed.")),
                Ok(count) => pending = &pending[count..],
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.poll(true),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn game_pid(
        &mut self,
        executable: &Path,
        runtime_home: Option<&Path>,
        wrapped: bool,
        cancelled: &dyn Fn() -> bool,
        log: impl FnMut(&str, &str),
    ) -> Result<u32, String> {
        let direct = self.0.id();
        if !wrapped || !cfg!(any(target_os = "macos", windows)) {
            return Ok(direct);
        }
        let selected = executable.snapshot().map_err(|e| e.to_string())?;
        let mut identities = vec![crate::library::identity(&selected)];
        if let Some(home) = runtime_home {
            let jdk = home.parent().filter(|_| home.ends_with("jre"));
            for root in std::iter::once(home).chain(jdk) {
                if let Ok(info) = root
                    .join(if cfg!(windows) {
                        "bin/java.exe"
                    } else {
                        "bin/java"
                    })
                    .snapshot()
                    && info.is_file()
                {
                    let id = crate::library::identity(&info);
                    if !identities.contains(&id) {
                        identities.push(id);
                    }
                }
            }
        }
        #[cfg(windows)]
        let group = self.3.handle();
        self.wait_for_wrapper(cancelled, log, || {
            #[cfg(windows)]
            return windows::matching_java(group, direct, &identities);
            #[cfg(unix)]
            matching_java(direct, &identities)
        })
    }

    fn wait_for_wrapper(
        &mut self,
        cancelled: &dyn Fn() -> bool,
        mut log: impl FnMut(&str, &str),
        java_pid: impl Fn() -> Option<u32>,
    ) -> Result<u32, String> {
        let start = Instant::now();
        loop {
            if cancelled() {
                return Err("Aborted".into());
            }
            self.drain(&mut log)?;
            if self.0.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Ok(self.0.id());
            }
            if let Some(pid) = java_pid() {
                return Ok(pid);
            }
            if start.elapsed() >= Duration::from_secs(60) {
                return Err("The wrapper did not start the selected Java executable.".into());
            }
            self.poll(false);
        }
    }

    fn terminate(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = rustix::process::Pid::from_raw(self.0.id() as i32) {
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
        }
        #[cfg(windows)]
        if !self.3.terminate() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

#[cfg(target_os = "macos")]
fn matching_java(direct: u32, identities: &[(u64, u64)]) -> Option<u32> {
    use std::{ffi::CStr, os::unix::ffi::OsStrExt};
    let matches = |pid: i32| {
        let mut bytes = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let count =
            unsafe { libc::proc_pidpath(pid, bytes.as_mut_ptr().cast(), bytes.len() as u32) };
        if count <= 0 {
            return false;
        }
        let Ok(name) = CStr::from_bytes_until_nul(&bytes) else {
            return false;
        };
        let path = Path::new(std::ffi::OsStr::from_bytes(name.to_bytes()));
        path.snapshot()
            .is_ok_and(|m| identities.contains(&crate::library::identity(&m)))
    };
    if matches(direct as i32) {
        return Some(direct);
    }
    let mut children = [0i32; 256];
    let count = unsafe {
        libc::proc_listpgrppids(
            direct as i32,
            children.as_mut_ptr().cast(),
            std::mem::size_of_val(&children) as i32,
        )
    };
    if count <= 0 || count as usize >= children.len() {
        return None;
    }
    let mut found = None;
    for &pid in children.iter().take(count as usize) {
        if pid <= 1 || !matches(pid) || !in_game_tree(pid, direct) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(pid as u32);
    }
    found
}

#[cfg(target_os = "macos")]
fn in_game_tree(mut pid: i32, direct: u32) -> bool {
    for _ in 0..64 {
        if pid <= 1 {
            return false;
        }
        let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        if unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                info.as_mut_ptr().cast(),
                size,
            )
        } != size
        {
            return false;
        }
        let info = unsafe { info.assume_init() };
        if info.pbi_pgid != direct {
            return false;
        }
        if info.pbi_ppid == direct {
            return true;
        }
        pid = info.pbi_ppid as i32;
    }
    false
}

#[cfg(all(unix, not(target_os = "macos")))]
fn matching_java(_: u32, _: &[(u64, u64)]) -> Option<u32> {
    None
}

impl Drop for Running {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            self.terminate();
        }
    }
}

fn fullscreen(path: &Path, key: &str, enable: bool) -> Result<bool, String> {
    if !path.exists() {
        return Ok(false);
    }
    let bytes = crate::library::config_snapshot(path)?;
    let (old, new) = if enable {
        ("false", "true")
    } else {
        ("true", "false")
    };
    let pattern = regex::bytes::Regex::new(&format!(
        r"(?im)^([ \t]*{key}[ \t]*[:=][ \t]*){old}([ \t]*(?:[!#][^\r\n]*)?\r?)$"
    ))
    .map_err(|e| e.to_string())?;
    let replaced = pattern.replace_all(&bytes, format!("${{1}}{new}${{2}}").as_bytes());
    if bytes == replaced {
        return Ok(false);
    }
    if path.snapshot().is_ok_and(|m| m.nlink() > 1) {
        let mut file = open_write(path).map_err(|e| e.to_string())?;
        if !file.metadata().is_ok_and(|m| m.is_file())
            || !crate::library::matches_path(&file, path)
            || crate::library::config_snapshot(path)? != bytes
        {
            return Err("The window preferences changed during launch.".into());
        }
        file.write_all(&replaced).map_err(|e| e.to_string())?;
        file.set_len(replaced.len() as u64)
            .map_err(|e| e.to_string())?;
    } else {
        crate::write_atomic(path, &replaced)?;
    }
    Ok(true)
}

pub(super) struct Preferences(Vec<(File, PathBuf, &'static str)>);

impl Preferences {
    pub(super) fn prepare(
        engine: &Engine,
        game: &Path,
        game_fullscreen: bool,
    ) -> Result<Self, String> {
        let mut prefs = Self(Vec::new());
        for (file, key) in [
            ("options.txt", "fullscreen"),
            ("config/fullscreenfix.properties", "startInFullscreen"),
        ] {
            let path = engine.game_path(game, file)?;
            if !path.exists() {
                continue;
            }
            if game_fullscreen {
                crate::library::config_snapshot(&path)
                    .map_err(|_| format!("Could not read fullscreen preferences in {file}."))?;
                continue;
            }
            let parent = open_directory(path.parent().ok_or("Invalid preferences path.")?)
                .map_err(|e| e.to_string())?;
            if fullscreen(&path, key, false)
                .map_err(|_| format!("Could not apply windowed mode in {file}."))?
            {
                prefs.0.push((parent, path, key));
            }
        }
        Ok(prefs)
    }

    fn restore(&mut self, mut warning: impl FnMut(&str)) {
        for (directory, path, key) in self.0.drain(..) {
            if !path
                .parent()
                .is_some_and(|parent| crate::library::matches_path(&directory, parent))
                || !path.symlink_metadata().is_ok_and(|info| info.is_file())
                || fullscreen(&path, key, true).is_err()
            {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                warning(&format!(
                    "Could not restore the fullscreen preference in {file}."
                ));
            }
        }
    }
}

impl Drop for Preferences {
    fn drop(&mut self) {
        self.restore(|_| {});
    }
}

impl Job {
    fn wait(&self, process: &mut Running, game: bool) -> Result<i32, String> {
        let mut close = None;
        let mut marker = None;
        let mut exit = None;
        let mut last_output = Instant::now();
        loop {
            if process.drain(|level, message| self.log(level, message))? != 0 {
                last_output = Instant::now();
            }
            if exit.is_none()
                && let Some(status) = process.0.try_wait().map_err(|e| e.to_string())?
            {
                last_output = Instant::now();
                exit = Some((status, last_output));
            }
            let closing = game && self.session.closing.load(Ordering::Acquire);
            if exit.is_none() && (self.cancelled() || closing) {
                if close.is_none()
                    && game
                    && let Some(path) = &self.params.tab_selection
                    && path.is_absolute()
                    && path.is_file()
                {
                    let requested =
                        PathBuf::from(format!("{}.close-{}", path.display(), process.0.id()));
                    if File::create_new(&requested).is_ok() {
                        marker = Some(requested);
                        close = Some(Instant::now());
                    }
                }
                #[cfg(windows)]
                if game
                    && close.is_none()
                    && !(closing && self.cancelled())
                    && process.3.request_close()
                {
                    close = Some(Instant::now());
                }
                if close.is_none_or(|time| time.elapsed() >= Duration::from_secs(20))
                    || (closing && self.cancelled())
                {
                    self.session.stop();
                    process.terminate();
                }
            }
            if let Some((status, time)) = exit
                && ((process.0.stdout.is_none() && process.0.stderr.is_none())
                    || last_output.elapsed() >= Duration::from_millis(500)
                    || time.elapsed() >= Duration::from_secs(2))
            {
                if let Some(path) = marker {
                    let _ = fs::remove_file(path);
                }
                #[cfg(windows)]
                let stopped_descendants =
                    game && process.3.reap_descendants().map_err(|e| e.to_string())?;
                process.finish(|level, message| self.log(level, message))?;
                if game || flag(&self.settings, "LogPrePostOutput") {
                    #[cfg(unix)]
                    let killed = status.signal() == Some(libc::SIGKILL);
                    #[cfg(windows)]
                    let killed = status.code() == Some(windows::TERMINATED);
                    if self.cancelled() && killed {
                        self.log("ERROR", "Process was killed by user.");
                    } else if let Some(code) = status.code() {
                        self.log("LAUNCHER", &format!("Process exited with code {code}."));
                    } else {
                        self.log("LAUNCHER", "Process crashed.");
                    }
                }
                #[cfg(windows)]
                if stopped_descendants {
                    self.log("ERROR", "The game process exited while child processes were still running. Sheep stopped them.");
                    if status.success() {
                        return Ok(windows::TERMINATED);
                    }
                }
                return Ok(status.code().unwrap_or(-1));
            }
            process.poll(false);
        }
    }

    fn custom(
        &mut self,
        key: &str,
        phase: &str,
        java: &Path,
        args: &[String],
    ) -> Result<(), String> {
        let command = setting(&self.settings, key);
        if command.is_empty() {
            return Ok(());
        }
        if self.cancelled() {
            return Err("Aborted".into());
        }
        self.current_config()?;
        self.progress(&format!("Running {phase} command"), 0, -1);
        let display = self.command_display(command, java);
        self.log("LAUNCHER", &format!("Running {phase} command: {display}"));
        let Some(process) = self.command(command, java, args) else {
            self.failure_level = LogLevel::Fatal;
            return Err(format!("{phase} command is empty, skipping."));
        };
        let capture = flag(&self.settings, "LogPrePostOutput");
        let mut child = Running::spawn(process, capture, false).map_err(|reason| {
            if capture {
                self.log("FATAL", &format!("The process failed to start: {reason}"));
            }
            self.failure_level = LogLevel::Fatal;
            format!("{phase} command failed with code -1.")
        })?;
        let code = self.wait(&mut child, false)?;
        if code != 0 {
            self.failure_level = LogLevel::Fatal;
            return Err(format!("{phase} command failed with code {code}."));
        }
        self.current_config()?;
        self.log("LAUNCHER", &format!("{phase} command ran successfully."));
        Ok(())
    }

    pub(super) fn update_minecraft_version(&self) -> Result<(), String> {
        if !self.account.network_offline && flag(&self.settings, "UseLatestMinecraftVersion") {
            self.engine.update_latest_minecraft_cancellable(
                &self.path,
                setting(&self.settings, "UseLatestMinecraftVersionType") == "release",
                &|| self.cancelled(),
                |error| self.component_failure(error),
            )?;
        }
        Ok(())
    }

    fn launch_manifest(&self) -> Result<Vec<u8>, String> {
        self.current_config()?;
        let bytes = crate::library::config_snapshot(&self.path.join("mmc-pack.json")).map_err(
            |_| "Instance update failed because: Could not read the instance’s component profile.",
        )?;
        self.current_config()?;
        Ok(bytes)
    }

    fn component_failure(&self, error: String) -> String {
        let detail = error.to_ascii_lowercase();
        let category = if self.account.network_offline {
            "Component failure: offline"
        } else if detail.contains("certificate") || detail.contains("tls") {
            "Component failure: tls"
        } else if detail.contains("timed out") || detail.contains("timeout") {
            "Component failure: timeout"
        } else if detail.starts_with("http ") {
            "Component failure: http"
        } else if detail.contains("lookup") || detail.contains("resolve host") {
            "Component failure: dns"
        } else if detail.contains("checksum") {
            "Component failure: checksum"
        } else if detail.contains("permission") || detail.contains("os error") {
            "Component failure: filesystem"
        } else if detail.contains("invalid") || detail.contains("parse") {
            "Component failure: format"
        } else {
            "Component failure: resolution"
        };
        self.engine.log_at(LogLevel::Error, category);
        if let Some(reason) =
            error.strip_prefix("Could not read the instance’s component profile. ")
        {
            format!("Instance update failed because: Couldn't parse file: {reason}")
        } else {
            format!("Instance update failed because: {error}")
        }
    }

    pub(super) fn profile(&mut self) -> Result<(Profile, Java), String> {
        self.engine.launch_failure = Some(Arc::default());
        let result = self.resolve_profile();
        if result.is_err()
            && !self.cancelled()
            && let Some(mut failure) = self.engine.take_launch_failure()
        {
            self.censor_download_failure(&mut failure);
            self.failures.push(failure);
        }
        self.engine.launch_failure = None;
        result
    }

    fn resolve_profile(&self) -> Result<(Profile, Java), String> {
        if self.cancelled() {
            return Err("Aborted".into());
        }
        self.current_config()?;
        self.engine.log("Launch phase: components");
        self.progress("Resolving components…", 0, -1);
        self.update_minecraft_version()?;
        self.engine.take_launch_failure();
        let profile = self
            .engine
            .profile_cancellable(&self.path, self.account.network_offline, &|| {
                self.cancelled()
            })
            .map_err(|error| self.component_failure(error))?;
        let current = text(&profile.minecraft["version"]);
        if matches!(self.params.mode, LaunchMode::Demo(_)) && !supports_demo(current) {
            return Err("This instance's Minecraft version does not support demo mode.".into());
        }
        self.engine.log("Launch phase: java");
        self.progress("Checking Java version…", 0, -1);
        let java = self.engine.launch_java(
            &self.settings,
            &profile,
            crate::runtime::java::Selection {
                override_path: self
                    .params
                    .java_path
                    .as_deref()
                    .and_then(Path::to_str)
                    .unwrap_or_default(),
                preferred_path: self.params.preferred_java_path.as_deref(),
                offline: self.account.network_offline,
                report: &|level, message| self.log(level, message),
            },
            &|| self.cancelled(),
        )?;
        self.log(
            "LAUNCHER",
            &format!(
                "Java path is:\n  {}\nJava is version {}, using {} ({}) architecture, from {}",
                java.path.display(),
                java.version,
                if java.is_64bit() { "64" } else { "32" },
                java.arch,
                java.vendor
            ),
        );
        Ok((profile, java))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn pressure_level(&self) -> Option<u32> {
        #[cfg(feature = "qa-fixtures")]
        if let Some(level @ (b'1' | b'2' | b'4')) =
            self.engine.qa_instance_flag(&self.path, "pressure")
        {
            return Some((level - b'0').into());
        }
        let mut level = 0u32;
        let mut size = std::mem::size_of_val(&level);
        let status = unsafe {
            libc::sysctlbyname(
                c"kern.memorystatus_vm_pressure_level".as_ptr(),
                (&mut level as *mut u32).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (status == 0).then_some(level)
    }

    fn check_memory(&mut self) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        if let Some(level) = self.pressure_level() {
            return self.memory_pressure(level);
        }
        Ok(())
    }

    #[cfg(any(target_os = "macos", test))]
    pub(super) fn memory_pressure(&mut self, level: u32) -> Result<(), String> {
        let message = match level {
            2 => {
                "The system is under increased memory pressure.
This may lead to lag or slowdowns.
If possible, close other applications before continuing.

Launch anyway?"
            }
            4 => {
                "Your system is under critical memory pressure.
This may lead to severe slowdowns, crashes or system instability.
It is recommended to close other applications or restart your system.

Launch anyway?"
            }
            _ => return Ok(()),
        };
        let warning = "The system is under high memory pressure";
        if flag(&self.settings, "LowMemWarning")
            && self.prompt(PromptKind::Memory, |prompt_id| {
                LaunchState::MemoryPressure {
                    prompt_id,
                    message: message.into(),
                }
            })? == LaunchChoice::Cancel
        {
            self.failure_level = LogLevel::Fatal;
            return Err(warning.into());
        }
        self.log("WARNING", warning);
        Ok(())
    }

    fn profiler(&self, game: &mut Running, pid: u32) -> Result<Option<Running>, String> {
        let key = setting(&self.settings, "Profiler");
        if !matches!(key, "jvisualvm" | "jprofiler") {
            return Ok(None);
        }
        let name = if key == "jvisualvm" {
            "VisualVM"
        } else {
            "JProfiler"
        };
        let args = self.engine.profiler_command(key, pid)?;
        let mut cmd = Command::new(args.first().ok_or("Invalid profiler command.")?);
        cmd.args(&args[1..]);
        let mut child=Running::spawn(cmd,false,false).map_err(|_|format!("Couldn't start {name}: The profiler process could not be started. Check its installation in Settings."))?;
        let message = if key == "jvisualvm" {
            "VisualVM started".to_owned()
        } else {
            format!("JProfiler port: {}", args.last().unwrap())
        };
        let (sender, receiver) = mpsc::channel();
        let id = uuid::Uuid::new_v4().to_string();
        *self.session.prompt.lock().unwrap() = Some(Prompt {
            id: id.clone(),
            kind: PromptKind::Profiler,
            response: sender,
        });
        self.event(LaunchState::ProfilerWait {
            prompt_id: id,
            name: name.into(),
            message,
        });
        loop {
            if self.cancelled() {
                return Err("Aborted".into());
            }
            if let Some(status) = child.0.try_wait().map_err(|e| e.to_string())?
                && !status.success()
            {
                return Err(format!(
                    "Couldn't start {name}: The profiler process exited unsuccessfully."
                ));
            }
            game.drain(|level, message| self.log(level, message))?;
            if game.0.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Err("Game crashed.".into());
            }
            match receiver.recv_timeout(Duration::from_millis(40)) {
                Ok(LaunchChoice::ContinueWithoutProfiler) => {
                    let path = self.path.join("instance.cfg");
                    let mut settings = self.current_config()?;
                    settings.remove("Profiler");
                    crate::write_config(&path, &settings)?;
                    break;
                }
                Ok(LaunchChoice::Continue) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                _ => return Err("Aborted".into()),
            }
        }
        Ok(Some(child))
    }

    pub(super) fn start_playtime(&self, started: Instant) -> Result<(), String> {
        let mut playtime = self.session.playtime.lock().unwrap();
        let directory = self.lock.snapshot().map_err(|e| e.to_string())?;
        let mut cfg = self.current_config()?;
        cfg.insert(
            "lastLaunchTime".into(),
            (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000).to_string(),
        );
        crate::write_config(&self.path.join("instance.cfg"), &cfg)?;
        *playtime = Some(ActivePlaytime {
            started,
            directory_identity: crate::library::identity(&directory),
            game: self.game.clone(),
        });
        self.engine.changed();
        Ok(())
    }

    pub(super) fn finish_playtime(&self) -> Result<(), String> {
        let mut playtime = self.session.playtime.lock().unwrap();
        let Some(active) = playtime.take() else {
            return Ok(());
        };
        let elapsed = active.started.elapsed().as_secs();
        let mut cfg = self.current_config()?;
        let played = crate::settings::number(&cfg, "totalTimePlayed");
        cfg.insert(
            "totalTimePlayed".into(),
            played.saturating_add(elapsed).to_string(),
        );
        cfg.insert("lastTimePlayed".into(), elapsed.to_string());
        crate::write_config(&self.path.join("instance.cfg"), &cfg)?;
        self.engine.changed();
        Ok(())
    }

    fn finish_failed_start(&mut self, game: &mut Running) {
        #[cfg(unix)]
        if let Some(input) = &mut game.0.stdin {
            let _ = input.write(b"abort\n");
        }
        #[cfg(windows)]
        if let Some(mut input) = game.0.stdin.take() {
            let _ = std::thread::Builder::new().spawn(move || input.write_all(b"abort\n"));
        }
        drop(game.0.stdin.take());
        let start = Instant::now();
        while !self.cancelled() && start.elapsed() < Duration::from_millis(250) {
            if game.0.try_wait().is_ok_and(|status| status.is_some()) {
                break;
            }
            if game
                .drain(|level, message| self.log(level, message))
                .is_err()
            {
                break;
            }
            game.poll(false);
        }
        if !game.0.try_wait().is_ok_and(|status| status.is_some()) {
            game.terminate();
        }
        if let Ok(code) = self.wait(game, true) {
            self.exit_code = code;
        }
    }

    fn bootstrap(
        &self,
        game: &mut Running,
        java: &Java,
        script: &str,
    ) -> Result<Option<Client>, String> {
        let wrapped = !setting(&self.settings, "WrapperCommand").trim().is_empty();
        let profiled = matches!(
            setting(&self.settings, "Profiler"),
            "jvisualvm" | "jprofiler"
        );
        let wrapper_exit = || {
            if profiled {
                Err("The wrapper exited before starting Java for the profiler.".to_owned())
            } else {
                Ok(None)
            }
        };
        let write = |game: &mut Running, bytes: &[u8]| {
            game.write(bytes, &|| self.cancelled(), |level, message| {
                self.log(level, message)
            })
        };
        let release = |game: &mut Running| -> io::Result<()> {
            self.current_config().map_err(io::Error::other)?;
            options::check_world(&self.engine, &self.game, &self.params)
                .map_err(io::Error::other)?;
            write(game, b"launch\n")?;
            drop(game.0.stdin.take());
            Ok(())
        };
        if wrapped {
            if game.0.try_wait().map_err(|e| e.to_string())?.is_some() {
                return wrapper_exit();
            }
            let input = write(game, script.as_bytes())
                .and_then(|()| if profiled { Ok(()) } else { release(game) });
            if let Err(error) = input {
                if error.kind() != io::ErrorKind::BrokenPipe {
                    return Err(error.to_string());
                }
                drop(game.0.stdin.take());
                if profiled || !cfg!(any(target_os = "macos", windows)) {
                    game.wait_for_wrapper(
                        &|| self.cancelled(),
                        |level, message| self.log(level, message),
                        || None,
                    )?;
                    return wrapper_exit();
                }
            }
        }
        let pid = game.game_pid(
            &java.path,
            java.runtime_home.as_deref(),
            wrapped,
            &|| self.cancelled(),
            |level, message| self.log(level, message),
        )?;
        if wrapped && game.0.try_wait().map_err(|e| e.to_string())?.is_some() {
            return wrapper_exit();
        }
        self.log("LAUNCHER", &format!("Minecraft process ID: {pid}"));
        if !wrapped {
            write(game, script.as_bytes()).map_err(|e| e.to_string())?;
        }
        let profiler = self.profiler(game, pid)?;
        if self.cancelled() {
            return Err("Aborted".into());
        }
        if !wrapped || profiled {
            release(game).map_err(|e| e.to_string())?;
        }
        self.start_playtime(Instant::now())?;
        Ok(Some(Client {
            pid,
            _profiler: profiler,
        }))
    }

    fn run_game(
        &mut self,
        java: &Java,
        cmd: Command,
        args: &[String],
        script: &str,
        fullscreen: bool,
    ) -> Result<(), String> {
        let mut prefs = Preferences::prepare(&self.engine, &self.game, fullscreen)?;
        let result = self
            .run_client(java, cmd, args, script)
            .and_then(|()| self.custom("PostExitCommand", "Post-Launch", &java.path, args));
        prefs.restore(|message| self.log("WARNING", message));
        result
    }

    fn run_client(
        &mut self,
        java: &Java,
        cmd: Command,
        args: &[String],
        script: &str,
    ) -> Result<(), String> {
        self.log(
            "LAUNCHER",
            &format!("Java arguments:\n  {}", args.join(" ")),
        );
        if self.cancelled() {
            return Err("Aborted".into());
        }
        self.current_config()?;
        options::check_world(&self.engine, &self.game, &self.params)?;
        self.engine.log("Launch phase: spawn");
        let mut game = Running::spawn(cmd, true, true).map_err(|e| {
            self.failure_level = LogLevel::Fatal;
            format!("Could not launch Minecraft: {e}")
        })?;
        #[cfg(windows)]
        {
            game.3.reap_on_drop = true;
        }
        let client = match self.bootstrap(&mut game, java, script) {
            Ok(Some(client)) => client,
            Ok(None) => {
                self.exit_code = self.wait(&mut game, true)?;
                return if self.exit_code == 0 {
                    Ok(())
                } else {
                    Err("Game crashed.".into())
                };
            }
            Err(error) => {
                self.finish_failed_start(&mut game);
                return Err(error);
            }
        };
        self.session.process_started.store(true, Ordering::Release);
        self.engine.log("Launch phase: game");
        #[cfg(windows)]
        let process = {
            use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
            use windows_sys::Win32::System::{
                JobObjects::IsProcessInJob,
                Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE},
            };
            let handle = unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                    0,
                    client.pid,
                )
            };
            if handle.is_null() {
                None
            } else {
                let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
                let mut member = 0;
                (unsafe { IsProcessInJob(handle.as_raw_handle(), game.3.handle(), &mut member) }
                    != 0
                    && member != 0)
                    .then_some(crate::GameProcess(handle))
            }
        };
        #[cfg(windows)]
        if let Some(client_process) = &process {
            game.3.track_game(client_process);
        }
        self.event(LaunchState::Started {
            pid: client.pid,
            #[cfg(windows)]
            process,
            identity: (!matches!(self.params.mode, LaunchMode::Demo(_))
                && !self.account.name.trim().is_empty())
            .then(|| crate::LaunchIdentity {
                profile_id: self.account.id.clone(),
                username: self.account.name.clone(),
            }),
            hide_launcher: flag(&self.settings, "CloseAfterLaunch") && !self.params.show_window,
        });
        let status = self.wait(&mut game, true);
        self.finish_playtime()?;
        self.exit_code = status?;
        if self.exit_code != 0 {
            return Err("Game crashed.".into());
        }
        Ok(())
    }

    pub(super) fn save_game_icon(&self) -> Result<(), String> {
        let target = crate::metadata::files::child(&self.game, "icon.png")?;
        let config = self.current_config()?;
        let image = self.engine.icon_image(setting(&config, "iconKey"))?;
        let mut png = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        crate::write_atomic(&target, png.get_ref())
    }

    pub(super) fn execute(&mut self) -> Result<(), String> {
        #[cfg(feature = "qa-fixtures")]
        self.engine.hold_qa_operation("launch-settings")?;
        if self.cancelled() {
            return Err("Aborted".into());
        }
        self.reload_launch_settings()?;
        let mode = if matches!(self.params.mode, LaunchMode::Demo(_)) {
            "demo"
        } else if self.account.offline {
            "offline"
        } else {
            "online"
        };
        self.log(
            "LAUNCHER",
            &format!(
                "Launched instance in {mode} mode\nMinecraft folder is:\n  {}",
                self.game.display()
            ),
        );
        self.progress("Preparing Minecraft", 0, -1);
        self.game.create()?;
        self.current_config()?;
        fs::create_dir_all(self.engine.game_path(&self.game, "server-resource-packs")?)
            .map_err(|e| e.to_string())?;
        if self.save_game_icon().is_err() {
            self.engine
                .log_at(LogLevel::Warning, "Could not save the game icon");
        }
        self.resolve_server()?;
        let configured = self
            .params
            .java_path
            .as_deref()
            .or_else(|| {
                crate::runtime::java::preferred_path(
                    &self.settings,
                    self.params.preferred_java_path.as_deref(),
                )
            })
            .and_then(Path::to_str)
            .unwrap_or_else(|| setting(&self.settings, "JavaPath"));
        let path = self
            .engine
            .resolve_java(configured)
            .unwrap_or_else(|| PathBuf::from(configured));
        self.custom(
            "PreLoadCommand",
            "Pre-Load",
            &path,
            &self.pre_load_java_args(),
        )?;
        let (mut profile, mut java) = self.profile()?;
        if !setting(&self.settings, "PreLaunchCommand").is_empty() {
            let original = self.launch_manifest()?;
            self.custom(
                "PreLaunchCommand",
                "Pre-Launch",
                &java.path,
                &self.pre_launch_java_args(&profile, &java)?,
            )?;
            if self.launch_manifest()? != original {
                (profile, java) = self.profile()?;
            }
        }
        self.current_config()?;
        self.engine.log("Launch phase: downloads");
        let mut artifacts = self.prepare_files(&profile, &java)?;
        if self.cancelled() {
            return Err("Aborted".into());
        }
        self.engine.log("Launch phase: natives");
        self.check_memory()?;
        self.current_config()?;
        let _cleanup = artifacts.extract(self, &java, &|| self.cancelled())?;
        let args = self.java_args(&profile, &java, &artifacts);
        let script = self.launch_script(&profile, &artifacts)?;
        if self.cancelled() {
            return Err("Aborted".into());
        }
        self.log("LAUNCHER", "Components:");
        for (index, component) in profile.components.iter().enumerate() {
            if self.cancelled() {
                return Err("Aborted".into());
            }
            self.log(
                "LAUNCHER",
                &format!(
                    "  {}) {} ({}) {}",
                    index + 1,
                    text(&component["name"]),
                    text(&component["uid"]),
                    text(&component["version"])
                ),
            );
        }
        self.log_launch_info(&profile, &artifacts)?;
        self.current_config()?;
        let cmd = self
            .game_command(&java, &artifacts, &args)
            .inspect_err(|_| self.failure_level = LogLevel::Fatal)?;
        self.run_game(&java, cmd, &args, &script, self.game_fullscreen(&artifacts))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn wrapper(script: &str) -> (tempfile::TempDir, Running) {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().canonicalize().unwrap().join("wrapper.sh");
        fs::write(&path, script).unwrap();
        let mut cmd = Command::new("/bin/sh");
        cmd.arg(path).arg("/bin/sleep");
        let child = Running::spawn(cmd, false, false).unwrap();
        (temp, child)
    }

    #[test]
    fn launch_file_checks_refuse_links_pipes_and_oversized_replacements() {
        let (_temp, job, _) = super::super::tests::fixture();
        let original = job.path.join("original");
        fs::write(&original, b"fullscreen:true\n").unwrap();
        let manifest = job.path.join("mmc-pack.json");
        fs::write(&manifest, b"original").unwrap();
        assert_eq!(job.launch_manifest().unwrap(), b"original");
        fs::remove_file(&manifest).unwrap();
        for file in [manifest.clone(), job.game.join("options.txt")] {
            let refused = || {
                if file == manifest {
                    assert!(
                        job.launch_manifest()
                            .unwrap_err()
                            .contains("component profile")
                    );
                } else {
                    assert!(Preferences::prepare(&job.engine, &job.game, true).is_err());
                    assert!(
                        matches!(Preferences::prepare(&job.engine, &job.game, false),
                        Err(error) if error == "Could not apply windowed mode in options.txt."
                            || error.contains("symbolic link"))
                    );
                }
            };
            std::os::unix::fs::symlink(&original, &file).unwrap();
            refused();
            assert_eq!(fs::read(&original).unwrap(), b"fullscreen:true\n");
            fs::remove_file(&file).unwrap();
            assert!(
                Command::new("mkfifo")
                    .arg(&file)
                    .status()
                    .unwrap()
                    .success()
            );
            refused();
            fs::remove_file(&file).unwrap();
            File::create(&file)
                .unwrap()
                .set_len(16 * 1024 * 1024 + 1)
                .unwrap();
            refused();
            fs::remove_file(&file).unwrap();
        }
        let prefs = job.game.join("options.txt");
        fs::hard_link(&original, &prefs).unwrap();
        let restore = Preferences::prepare(&job.engine, &job.game, false).unwrap();
        assert_eq!(fs::read(&original).unwrap(), b"fullscreen:false\n");
        drop(restore);
        assert_eq!(fs::read(&original).unwrap(), b"fullscreen:true\n");
    }

    #[test]
    fn wrapper_reports_java_child_and_keeps_the_direct_owner() {
        let (_temp, mut game) = wrapper("\"$1\" 30 &\nwait \"$!\"\n");
        let direct = game.0.id();
        let pid = game
            .game_pid(Path::new("/bin/sleep"), None, true, &|| false, |_, _| {})
            .unwrap();
        assert_ne!(pid, direct);
        assert_eq!(unsafe { libc::getpgid(pid as i32) }, direct as i32);
        assert_eq!(game.0.id(), direct);
        assert!(game.0.try_wait().unwrap().is_none());
    }

    #[test]
    fn delayed_nested_wrapper_reports_the_game_group_descendant() {
        let (_temp, mut game) = wrapper(
            r#"set -eu
            /usr/bin/perl -e 'select undef,undef,undef,1.3'
            /bin/sh -c '"$1" 30 & wait "$!"' wrapper "$1" &
            wait "$!"
        "#,
        );
        let direct = game.0.id();
        let start = Instant::now();
        let pid = game
            .game_pid(
                Path::new("/bin/sleep"),
                None,
                true,
                &|| start.elapsed() > Duration::from_secs(6),
                |_, _| {},
            )
            .unwrap();
        assert_ne!(pid, direct);
        assert!(in_game_tree(pid as i32, direct));
        assert_eq!(unsafe { libc::getpgid(pid as i32) }, direct as i32);
        let mut children = [0i32; 8];
        let count = unsafe {
            libc::proc_listchildpids(
                direct as i32,
                children.as_mut_ptr().cast(),
                std::mem::size_of_val(&children) as i32,
            )
        };
        assert!(count > 0);
        assert!(!children.contains(&(pid as i32)));
    }

    #[test]
    fn ambiguous_siblings_are_never_chosen_as_the_game() {
        let (_temp, game) = wrapper(r#""$1" 30 & "$1" 30 & wait"#);
        let direct = game.0.id();
        let target = fs::metadata("/bin/sleep").unwrap();
        let identity = (target.dev(), target.ino());
        let start = Instant::now();
        loop {
            let mut children = [0i32; 8];
            let count = unsafe {
                libc::proc_listchildpids(
                    direct as i32,
                    children.as_mut_ptr().cast(),
                    std::mem::size_of_val(&children) as i32,
                )
            };
            if count >= 2 {
                std::thread::sleep(Duration::from_millis(50));
                assert_eq!(matching_java(direct, &[identity]), None);
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn wrapped_java_shim_reports_the_runtime_that_passed_the_probe() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("JDK with spaces");
        fs::create_dir_all(home.join("bin")).unwrap();
        symlink("/bin/sleep", home.join("bin/java")).unwrap();
        let shim = temp.path().join("java-shim");
        fs::write(&shim, "#!/bin/sh\nexec \"$1/bin/java\" 30\n").unwrap();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o700)).unwrap();
        for nested in [false, true] {
            let mut cmd = Command::new(if nested { "/bin/sh" } else { "/usr/bin/env" });
            if nested {
                cmd.args(["-c", r#""$1" "$2" & wait "$!""#, "wrapper"]);
            }
            cmd.arg(&shim).arg(&home);
            let mut game = Running::spawn(cmd, true, false).unwrap();
            let start = Instant::now();
            let pid = game
                .game_pid(
                    &shim,
                    Some(&home),
                    true,
                    &|| start.elapsed() > Duration::from_secs(3),
                    |_, _| {},
                )
                .unwrap();
            assert_eq!(pid != game.0.id(), nested);
            let expected = fs::metadata("/bin/sleep").unwrap();
            assert_eq!(
                matching_java(game.0.id(), &[(expected.dev(), expected.ino())]),
                Some(pid)
            );
        }
    }

    #[test]
    fn exec_wrapper_uses_the_direct_pid() {
        let (_temp, mut game) = wrapper("exec \"$1\" 30\n");
        let direct = game.0.id();
        let pid = game
            .game_pid(Path::new("/bin/sleep"), None, true, &|| false, |_, _| {})
            .unwrap();
        assert_eq!(pid, direct);
        let metadata = fs::metadata("/bin/sleep").unwrap();
        assert_eq!(
            matching_java(direct, &[(metadata.dev(), metadata.ino())]),
            Some(direct)
        );
    }

    #[test]
    fn wrapper_exit_and_cancellation_do_not_wait_for_java() {
        let (_temp, mut game) = wrapper("exit 0\n");
        let direct = game.0.id();
        let pid = game
            .game_pid(Path::new("/bin/sleep"), None, true, &|| false, |_, _| {})
            .unwrap();
        assert_eq!(pid, direct);
        assert!(game.0.try_wait().unwrap().unwrap().success());
        let (_temp, mut game) = wrapper("exec \"$1\" 30\n");
        assert_eq!(
            game.game_pid(Path::new("/bin/sleep"), None, true, &|| true, |_, _| {})
                .unwrap_err(),
            "Aborted"
        );
    }
}

#[cfg(all(test, unix))]
mod lifecycle_tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn hook_logging_respects_output_settings_and_displays_only_safe_expansions() {
        for (key, phase) in [
            ("PreLoadCommand", "Pre-Load"),
            ("PreLaunchCommand", "Pre-Launch"),
            ("PostExitCommand", "Post-Launch"),
        ] {
            for capture in [true, false] {
                let (_temp, mut job, events) = super::super::tests::fixture();
                job.settings
                    .insert("LogPrePostOutput".into(), capture.to_string());
                job.settings.insert("name".into(), "Test Pack".into());
                job.settings.insert(
                    "Env".into(),
                    r#"{"QA_VALUE":"private-fixture","INST_DIR":"other-directory"}"#.into(),
                );
                job.settings.insert(key.into(),
                    r#"/bin/sh hook.sh "${INST_NAME}" $INST_ID $INST_DIR $QA_VALUE $INST_JAVA_ARGS"#.into());
                fs::write(
                    job.game.join("hook.sh"),
                    r#"set -eu
                    test "$1" = 'Test Pack'
                    test "$2" = Seed
                    test "$3" = other-directory
                    test "$4" = private-fixture
                    test "$5" = -Dtest=private-option
                    printf 'line one\n'
                    printf 'NOTICE: starting\n' >&2
                    touch complete
                "#,
                )
                .unwrap();
                job.custom(
                    key,
                    phase,
                    Path::new("java"),
                    &["-Dtest=private-option".into()],
                )
                .unwrap();
                assert!(job.game.join("complete").is_file());
                let output = messages(&events);
                assert_eq!(output.len(), if capture { 5 } else { 2 });
                assert_eq!(
                    output[0],
                    (
                        LogLevel::Launcher,
                        format!(
                            "Running {phase} command: /bin/sh hook.sh Test Pack Seed $INST_DIR $QA_VALUE $INST_JAVA_ARGS"
                        )
                    )
                );
                if capture {
                    for text in ["line one", "NOTICE: starting"] {
                        assert!(output.contains(&(LogLevel::Unknown, text.into())));
                    }
                    assert_eq!(
                        output[3],
                        (LogLevel::Launcher, "Process exited with code 0.".into())
                    );
                }
                assert_eq!(
                    output.last().unwrap().1,
                    format!("{phase} command ran successfully.")
                );
            }
        }
    }

    fn messages(events: &async_channel::Receiver<crate::Event>) -> Vec<(LogLevel, String)> {
        std::iter::from_fn(|| events.try_recv().ok())
            .filter_map(|event| match event {
                crate::Event::Launch(event) => match event.state {
                    LaunchState::Log { level, message } => Some((level, message)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    #[test]
    fn hook_launch_failures_report_the_system_reason_only_when_capture_is_enabled() {
        for capture in [true, false] {
            for errno in [libc::ENOENT, libc::EACCES] {
                let (_temp, mut job, events) = super::super::tests::fixture();
                if errno == libc::EACCES {
                    fs::write(job.game.join("hook"), "#!/bin/sh\nexit 0\n").unwrap();
                }
                job.settings
                    .insert("LogPrePostOutput".into(), capture.to_string());
                job.settings
                    .insert("PreLaunchCommand".into(), "./hook".into());
                assert_eq!(
                    job.custom("PreLaunchCommand", "Pre-Launch", Path::new("java"), &[])
                        .unwrap_err(),
                    "Pre-Launch command failed with code -1."
                );
                assert_eq!(job.failure_level, LogLevel::Fatal);
                let mut expected = vec![(
                    LogLevel::Launcher,
                    "Running Pre-Launch command: ./hook".to_owned(),
                )];
                if capture {
                    let reason = std::io::Error::from_raw_os_error(errno);
                    expected.push((
                        LogLevel::Fatal,
                        format!("The process failed to start: {reason}"),
                    ));
                }
                assert_eq!(messages(&events), expected);
            }
        }
    }

    #[test]
    fn stop_reports_a_normal_exit_for_a_cooperative_client_and_an_error_for_a_kill() {
        for cooperative in [true, false] {
            let (_temp, mut job, events) = super::super::tests::fixture();
            let selection = job.game.join("selection");
            let mut cmd = Command::new("/bin/sh");
            cmd.arg("-c");
            if cooperative {
                fs::write(&selection, "").unwrap();
                job.params.tab_selection = Some(selection.clone());
                cmd.arg(r#"while ! test -f "$1.close-$$"; do /bin/sleep 0.01; done; printf 'closing\n'; exit 0"#)
                    .arg("fixture")
                    .arg(&selection);
            } else {
                cmd.arg("exec /bin/sleep 60");
            }
            let mut game = Running::spawn(cmd, true, false).unwrap();
            let marker = PathBuf::from(format!("{}.close-{}", selection.display(), game.0.id()));
            job.session.stop();
            assert_eq!(
                job.wait(&mut game, true).unwrap(),
                if cooperative { 0 } else { -1 }
            );
            assert!(!marker.exists());
            assert!(job.cancelled());
            assert!(game.0.try_wait().unwrap().is_some());
            let expected = if cooperative {
                vec![
                    (LogLevel::Unknown, "closing".to_owned()),
                    (LogLevel::Launcher, "Process exited with code 0.".to_owned()),
                ]
            } else {
                vec![(LogLevel::Error, "Process was killed by user.".to_owned())]
            };
            assert_eq!(messages(&events), expected);
        }
    }

    #[test]
    fn empty_unavailable_and_unsuccessful_commands_are_fatal_even_without_output() {
        for (command, expected) in [
            ("   ", "Pre-Load command is empty, skipping."),
            ("./missing-tool", "Pre-Load command failed with code -1."),
            (
                "/bin/sh -c 'exit 73'",
                "Pre-Load command failed with code 73.",
            ),
        ] {
            let (_temp, mut job, events) = super::super::tests::fixture();
            job.settings
                .insert("LogPrePostOutput".into(), "false".into());
            job.settings.insert("PreLoadCommand".into(), command.into());
            assert_eq!(
                job.custom("PreLoadCommand", "Pre-Load", Path::new("java"), &[])
                    .unwrap_err(),
                expected
            );
            assert_eq!(job.failure_level, LogLevel::Fatal);
            while let Ok(crate::Event::Launch(event)) = events.try_recv() {
                if let LaunchState::Log { message, .. } = event.state {
                    assert!(message.starts_with("Running Pre-Load command: "));
                }
            }
        }
    }

    fn wrapper_java() -> Java {
        Java {
            path: PathBuf::from("/usr/bin/false"),
            version: "17".into(),
            arch: "aarch64".into(),
            vendor: "Fixture".into(),
            runtime_home: None,
            warnings: String::new(),
        }
    }

    #[test]
    fn closed_wrapper_input_keeps_the_exit_status_and_runs_post_exit_only_on_success() {
        let script = "fixture\n".repeat(131072);
        for (end, code) in [("exit 0", 0), ("exit 71", 71), ("kill -TERM $$", -1)] {
            let (_temp, mut job, events) = super::super::tests::fixture();
            job.settings
                .insert("WrapperCommand".into(), "/bin/sh".into());
            job.settings
                .insert("PostExitCommand".into(), "/bin/sh after.sh".into());
            fs::write(job.game.join("after.sh"), "echo post >> observed\n").unwrap();
            let mut cmd = Command::new("/bin/sh");
            cmd.arg("-c").arg(format!(
                "exec 0<&-; /bin/sleep 0.1; printf 'wrapper done\\n'; {end}"
            ));
            let result = job.run_game(&wrapper_java(), cmd, &[], &script, false);
            assert_eq!(job.exit_code, code);
            let output = messages(&events);
            assert!(output.iter().any(|(_, line)| line == "wrapper done"));
            assert!(
                !output
                    .iter()
                    .any(|(_, line)| line.starts_with("Minecraft process ID:"))
            );
            let post = job.game.join("observed");
            if code == 0 {
                result.unwrap();
                assert_eq!(fs::read_to_string(&post).unwrap(), "post\n");
            } else {
                assert_eq!(result.unwrap_err(), "Game crashed.");
                assert!(!post.exists());
            }
            let cfg = crate::storage::read_config(&job.path.join("instance.cfg")).unwrap();
            assert!(!cfg.contains_key("lastLaunchTime"));
        }
    }

    #[test]
    fn closed_input_only_allows_an_unprofiled_wrapper_to_finish_and_remains_cancellable() {
        for (wrapped, profiled, cancel) in [
            (true, false, false),
            (true, false, true),
            (false, false, false),
            (true, true, false),
            (true, true, true),
        ] {
            let (_temp, mut job, _) = super::super::tests::fixture();
            if wrapped {
                job.settings
                    .insert("WrapperCommand".into(), "/bin/sh".into());
            }
            if profiled {
                job.settings.insert("Profiler".into(), "jprofiler".into());
            }
            let mut cmd = Command::new("/bin/sh");
            cmd.args([
                "-c",
                "exec 0<&-; echo closed; exec /bin/sleep \"$1\"",
                "fixture",
                if wrapped && !cancel { "0.3" } else { "10" },
            ]);
            let mut game = Running::spawn(cmd, true, true).unwrap();
            let start = Instant::now();
            let mut ready = false;
            while !ready {
                assert!(start.elapsed() < Duration::from_secs(5));
                game.poll(false);
                game.drain(|_, message| ready |= message == "closed")
                    .unwrap();
            }
            let stop = cancel.then(|| {
                let session = job.session.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(90));
                    session.stop();
                })
            });
            let script = if wrapped && !profiled {
                ""
            } else {
                "fixture\n"
            };
            let result = job.bootstrap(&mut game, &wrapper_java(), script);
            if let Some(stop) = stop {
                stop.join().unwrap();
                assert!(matches!(result, Err(ref message) if message == "Aborted"));
                assert!(start.elapsed() < Duration::from_secs(4));
            } else if wrapped && !profiled {
                assert!(matches!(result, Ok(None)));
                assert_eq!(job.wait(&mut game, true).unwrap(), 0);
                continue;
            } else if profiled {
                assert!(
                    matches!(result, Err(message) if message == "The wrapper exited before starting Java for the profiler.")
                );
                assert_eq!(job.wait(&mut game, true).unwrap(), 0);
                continue;
            } else {
                assert!(result.is_err());
                assert!(game.0.try_wait().unwrap().is_none());
            }
            job.finish_failed_start(&mut game);
            assert!(game.0.try_wait().unwrap().is_some());
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn closed_wrapper_input_still_discovers_the_selected_executable() {
        for (command, direct) in [
            ("exec 0<&-; exec /bin/sleep 1", true),
            ("exec 0<&-; /bin/sleep 1 & wait", false),
        ] {
            let (_temp, mut job, _events) = super::super::tests::fixture();
            job.settings
                .insert("WrapperCommand".into(), "/bin/sh".into());
            let mut java = wrapper_java();
            java.path = PathBuf::from("/bin/sleep");
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", command]);
            let mut game = Running::spawn(cmd, true, true).unwrap();
            let client = job
                .bootstrap(&mut game, &java, &"fixture\n".repeat(131072))
                .unwrap()
                .expect("The selected executable is still running");
            assert_eq!(client.pid == game.0.id(), direct);
            assert!(game.0.try_wait().unwrap().is_none());
            assert_eq!(job.wait(&mut game, true).unwrap(), 0);
        }
    }

    #[test]
    fn profiled_wrapper_exit_before_java_never_runs_a_post_command() {
        for script_fits in [false, true] {
            if script_fits && !cfg!(target_os = "macos") {
                continue;
            }
            let (_temp, mut job, events) = super::super::tests::fixture();
            job.settings.insert("Profiler".into(), "jvisualvm".into());
            job.settings
                .insert("WrapperCommand".into(), "/bin/sh".into());
            job.settings
                .insert("PostExitCommand".into(), "/usr/bin/touch post".into());
            let mut cmd = Command::new("/bin/sh");
            let script = if script_fits {
                cmd.args(["-c", "read -r word && test \"$word\" = fixture"]);
                "fixture\n".to_owned()
            } else {
                cmd.args(["-c", "exec 0<&-; /bin/sleep 0.1; exit 0"]);
                "fixture\n".repeat(131072)
            };
            let error = job
                .run_game(&wrapper_java(), cmd, &[], &script, false)
                .unwrap_err();
            assert_eq!(
                error,
                "The wrapper exited before starting Java for the profiler."
            );
            assert_eq!(job.exit_code, 0);
            assert!(!job.game.join("post").exists());
            assert!(!job.session.process_started.load(Ordering::Acquire));
            let output = messages(&events);
            assert!(
                !output
                    .iter()
                    .any(|(_, line)| line.starts_with("Minecraft process ID:"))
            );
        }
    }

    #[test]
    fn a_reaped_wrapper_cannot_satisfy_a_profiled_launch() {
        for profiler in ["jvisualvm", "jprofiler"] {
            let (_temp, mut job, _) = super::super::tests::fixture();
            job.settings
                .insert("WrapperCommand".into(), "/bin/sh".into());
            job.settings.insert("Profiler".into(), profiler.into());
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", "exit 0"]);
            let mut game = Running::spawn(cmd, true, true).unwrap();
            assert!(game.0.wait().unwrap().success());
            let result = job.bootstrap(&mut game, &wrapper_java(), "fixture\n");
            assert!(
                matches!(result, Err(message) if message == "The wrapper exited before starting Java for the profiler.")
            );
        }
    }

    #[test]
    fn failed_game_spawn_is_fatal_and_never_runs_post_exit() {
        let (_temp, mut job, _) = super::super::tests::fixture();
        job.settings
            .insert("PostExitCommand".into(), "/usr/bin/touch post".into());
        let cmd = Command::new(job.game.join("absent-client"));
        let error = job
            .run_game(&wrapper_java(), cmd, &[], "", false)
            .unwrap_err();
        assert!(error.starts_with("Could not launch Minecraft: "));
        assert_eq!(job.failure_level, LogLevel::Fatal);
        assert_eq!(job.exit_code, -1);
        assert!(!job.game.join("post").exists());
    }

    #[test]
    fn failed_bootstrap_keeps_the_last_output_and_exit_code_before_reporting_failure() {
        let (_temp, mut job, events) = super::super::tests::fixture();
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            r#"exec 0<&-
            /bin/dd if=/dev/zero bs=4096 count=8 2>/dev/null
            printf '\nfinal stdout'
            printf '!![CRITICAL]!final stderr fixture-game-token' >&2
            exit 71"#,
        ]);
        let mut game = Running::spawn(cmd, true, true).unwrap();
        let error = game.write(&vec![0; 1024 * 1024], &|| false, |level, message| {
            job.log(level, message);
        });
        assert!(error.is_err());
        job.finish_failed_start(&mut game);
        assert_eq!(job.exit_code, 71);
        let mut messages = Vec::new();
        while let Ok(crate::Event::Launch(event)) = events.try_recv() {
            if let LaunchState::Log { message, level } = event.state {
                assert!(!message.contains("fixture-game-token"));
                messages.push((level, message));
            }
        }
        assert!(messages.iter().any(|(_, line)| line == "final stdout"));
        assert!(messages.iter().any(|(level, line)| {
            *level == crate::LogLevel::Error && line == "final stderr <ACCESS TOKEN>"
        }));
        assert_eq!(messages.last().unwrap().1, "Process exited with code 71.");
    }

    #[test]
    fn a_child_holding_output_pipes_open_cannot_block_terminal_diagnostics() {
        let (_temp, job, events) = super::super::tests::fixture();
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            "printf 'before'; (sleep .1; printf ' after'; sleep 1) & exit 9",
        ]);
        let mut game = Running::spawn(cmd, true, false).unwrap();
        let started = Instant::now();
        assert_eq!(job.wait(&mut game, true).unwrap(), 9);
        assert!(started.elapsed() < Duration::from_secs(1));
        let mut lines = Vec::new();
        while let Ok(crate::Event::Launch(event)) = events.try_recv() {
            if let LaunchState::Log { message, .. } = event.state {
                lines.push(message);
            }
        }
        assert_eq!(lines, ["before after", "Process exited with code 9."]);
    }

    #[test]
    fn oversized_bootstrap_drains_both_streams_before_the_wrapper_reads() {
        let temp = tempfile::tempdir().unwrap();
        let mut cmd = Command::new("/bin/sh");
        cmd.current_dir(temp.path()).args([
            "-c",
            r#"set -eu
            printf 'output:'
            printf 'diagnostics:' >&2
            /bin/dd if=/dev/zero bs=65536 count=4 2>/dev/null
            /bin/dd if=/dev/zero bs=65536 count=4 2>&1 >/dev/null
            /bin/dd if=/dev/zero bs=65536 count=4 >&2 2>/dev/null
            printf '\n'
            printf '\n' >&2
            /bin/cat > received"#,
        ]);
        let mut game = Running::spawn(cmd, true, true).unwrap();
        let payload = "fixture\n".repeat(262144);
        let start = Instant::now();
        let mut sizes = [0; 2];
        game.write(
            payload.as_bytes(),
            &|| start.elapsed() > Duration::from_secs(5),
            |level, line| {
                assert_eq!(level, "UNKNOWN");
                if let Some(content) = line.strip_prefix("output:") {
                    sizes[0] += content.len();
                } else if let Some(content) = line.strip_prefix("diagnostics:") {
                    sizes[1] += content.len();
                }
            },
        )
        .unwrap();
        drop(game.0.stdin.take());
        assert!(game.0.wait().unwrap().success());
        assert!(sizes[0] >= 262144 && sizes[1] >= 262144);
        assert_eq!(
            fs::read_to_string(temp.path().join("received")).unwrap(),
            payload
        );
    }

    #[test]
    fn unread_bootstrap_cancels_and_reaps_the_wrapper_group() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "printf 'ready\n'; /bin/sleep 30 & wait"]);
        let mut game = Running::spawn(cmd, true, true).unwrap();
        let pid = game.0.id();
        let stop = Cell::new(false);
        let start = Instant::now();
        let result = game.write(
            &vec![b'a'; 2 * 1024 * 1024],
            &|| stop.get() || start.elapsed() > Duration::from_secs(5),
            |_, line| {
                if line == "ready" {
                    stop.set(true);
                }
            },
        );
        assert_eq!(result.unwrap_err().to_string(), "Aborted");
        assert!(stop.get());
        drop(game);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(unsafe { libc::getpgid(pid as i32) }, -1);
    }

    #[test]
    fn replacing_the_running_instance_does_not_redirect_playtime_settings_or_post_commands() {
        for directory in [false, true] {
            let (_temp, mut job) = super::super::tests::playtime_fixture();
            let config = job.path.join("instance.cfg");
            let options = job.game.join("options.txt");
            fs::write(&options, "fullscreen:true\n").unwrap();
            let prefs = Preferences::prepare(&job.engine, &job.game, false).unwrap();
            job.settings
                .insert("PostExitCommand".into(), "/usr/bin/touch unexpected".into());
            job.start_playtime(Instant::now() - Duration::from_secs(5))
                .unwrap();
            if directory {
                let saved = fs::read(&config).unwrap();
                fs::rename(&job.path, job.path.with_file_name("Moved")).unwrap();
                fs::create_dir_all(&job.game).unwrap();
                fs::write(&config, saved).unwrap();
                fs::write(&options, "fullscreen:false\n").unwrap();
            } else {
                fs::write(&config, "name=New\nInstanceType=OneSix\nuuid=replacement\n").unwrap();
            }
            let original = fs::read(&config).unwrap();
            let library = job.engine.load_library().unwrap();
            assert!(library.instances.iter().all(|row| row.play_time == 0));
            assert!(library.global_playtime.is_none());
            assert!(job.finish_playtime().is_err());
            assert!(
                job.custom(
                    "PostExitCommand",
                    "Post-Launch",
                    Path::new("/bin/false"),
                    &[]
                )
                .is_err()
            );
            assert!(job.execute().is_err());
            drop(prefs);
            assert_eq!(fs::read(&config).unwrap(), original);
            assert!(!job.game.join("unexpected").exists());
            if directory {
                assert_eq!(fs::read_to_string(&options).unwrap(), "fullscreen:false\n");
            }
        }
    }

    #[test]
    fn fullscreen_restoration_warns_without_writing_through_a_replaced_link() {
        let (_temp, job, _) = super::super::tests::fixture();
        let options = job.game.join("options.txt");
        fs::write(&options, "fullscreen:true\n").unwrap();
        let mut prefs = Preferences::prepare(&job.engine, &job.game, false).unwrap();
        let unrelated = job.path.join("other");
        fs::write(&unrelated, "fullscreen:false\n").unwrap();
        fs::remove_file(&options).unwrap();
        std::os::unix::fs::symlink(&unrelated, &options).unwrap();
        let mut warnings = Vec::new();
        prefs.restore(|warning| warnings.push(warning.to_string()));
        assert_eq!(
            warnings,
            ["Could not restore the fullscreen preference in options.txt."]
        );
        drop(prefs);
        assert!(options.is_symlink());
        assert_eq!(
            fs::read_to_string(&unrelated).unwrap(),
            "fullscreen:false\n"
        );
    }

    #[test]
    fn post_exit_sees_windowed_settings_until_launch_finalization() {
        for (game_exit, post_exit) in [(0, 0), (0, 7), (9, 0)] {
            let (_temp, mut job) = super::super::tests::playtime_fixture();
            let options = job.game.join("options.txt");
            let fix = job.game.join("config/fullscreenfix.properties");
            fs::create_dir(job.game.join("config")).unwrap();
            fs::write(&options, "fullscreen:true\n").unwrap();
            fs::write(&fix, "startInFullscreen=true\n").unwrap();
            fs::write(
                job.game.join("after.sh"),
                r#"set -eu
cat options.txt config/fullscreenfix.properties > observed
printf 'fullscreen:false\nvolume:4\n' > options.txt
exit "$1"
"#,
            )
            .unwrap();
            job.settings.insert(
                "PostExitCommand".into(),
                format!("/bin/sh after.sh {post_exit}"),
            );
            let java = Java {
                path: PathBuf::from("/bin/sh"),
                version: "17".into(),
                arch: "aarch64".into(),
                vendor: "Synthetic".into(),
                runtime_home: None,
                warnings: String::new(),
            };
            let mut cmd = Command::new(&java.path);
            cmd.current_dir(&job.game)
                .arg("-c")
                .arg(r#"read line && test "$line" = launch || exit 94; exit "$1""#)
                .arg("client")
                .arg(game_exit.to_string());
            let result = job.run_game(&java, cmd, &[], "", false);
            assert!(job.session.playtime.lock().unwrap().is_none());
            let recorded = crate::read_config(&job.path.join("instance.cfg")).unwrap();
            assert_eq!(recorded["lastTimePlayed"], recorded["totalTimePlayed"]);
            let row = &job.engine.load_library().unwrap().instances[0];
            assert_eq!(row.play_time.to_string(), recorded["totalTimePlayed"]);
            assert_eq!(row.last_play_time, row.play_time);
            if game_exit != 0 {
                assert_eq!(result.unwrap_err(), "Game crashed.");
                assert!(!job.game.join("observed").exists());
                assert_eq!(fs::read_to_string(&options).unwrap(), "fullscreen:true\n");
            } else {
                if post_exit == 0 {
                    result.unwrap();
                } else {
                    assert_eq!(
                        result.unwrap_err(),
                        "Post-Launch command failed with code 7."
                    );
                }
                assert_eq!(
                    fs::read_to_string(job.game.join("observed")).unwrap(),
                    "fullscreen:false\nstartInFullscreen=false\n"
                );
                assert_eq!(
                    fs::read_to_string(&options).unwrap(),
                    "fullscreen:true\nvolume:4\n"
                );
            }
            assert_eq!(
                fs::read_to_string(&fix).unwrap(),
                "startInFullscreen=true\n"
            );
        }
    }

    #[test]
    fn shutdown_allows_clean_exit_and_post_command_but_explicit_abort_does_not() {
        let (_temp, mut job, _) = super::super::tests::fixture();
        let selection = job.game.join("selection");
        fs::write(&selection, "").unwrap();
        job.params.tab_selection = Some(selection.clone());
        job.settings.insert(
            "PostExitCommand".into(),
            "/usr/bin/touch post.complete".into(),
        );
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c")
            .arg("while ! test -f \"$1.close-$$\"; do /bin/sleep 0.01; done")
            .arg("fixture")
            .arg(&selection);
        let mut game = Running::spawn(cmd, true, false).unwrap();
        let marker = PathBuf::from(format!("{}.close-{}", selection.display(), game.0.id()));
        job.session.process_started.store(true, Ordering::Release);
        job.engine
            .launches
            .active
            .lock()
            .unwrap()
            .insert(job.session.id.clone(), job.session.clone());
        let engine = job.engine.clone();
        let shutdown = std::thread::spawn(move || engine.shutdown());
        assert_eq!(job.wait(&mut game, true).unwrap(), 0);
        assert!(!marker.exists());
        assert!(!job.cancelled());
        job.custom(
            "PostExitCommand",
            "Post-Launch",
            Path::new("/bin/false"),
            &[],
        )
        .unwrap();
        assert!(job.game.join("post.complete").is_file());
        job.engine
            .launches
            .active
            .lock()
            .unwrap()
            .remove(&job.session.id);
        shutdown.join().unwrap();
        fs::remove_file(job.game.join("post.complete")).unwrap();
        job.session.stop();
        assert!(
            job.custom(
                "PostExitCommand",
                "Post-Launch",
                Path::new("/bin/false"),
                &[]
            )
            .is_err()
        );
        assert!(!job.game.join("post.complete").exists());
    }
}

#[cfg(test)]
mod output_tests {
    use super::*;

    #[test]
    fn oversized_physical_lines_never_emit_partial_tokens_or_lose_the_next_line() {
        let mut input = vec![b'x'; MAX_OUTPUT_LINE - 5];
        input.extend_from_slice(b"fixture-game-token\nnext\r line\n");
        input.extend_from_slice(&vec![b'y'; MAX_OUTPUT_LINE + 1]);
        let mut pipe = Some(std::io::Cursor::new(input));
        let mut output = Output::default();
        let mut messages = Vec::new();
        while pipe.is_some() {
            output
                .drain(&mut pipe, &mut |level, message| {
                    messages.push((level.to_owned(), message.to_owned()));
                })
                .unwrap();
        }
        assert_eq!(
            messages,
            [
                ("WARNING".into(), OMITTED.into()),
                ("UNKNOWN".into(), "next line".into()),
                ("WARNING".into(), OMITTED.into()),
            ]
        );
    }
}

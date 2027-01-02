use super::{Output, Running};
use crate::platform_fs::Snapshot;
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
        process::{ChildExt, CommandExt},
    },
    path::PathBuf,
    process::{Child, Command},
    ptr::{null, null_mut},
    sync::mpsc,
    time::Duration,
};
use windows_sys::Win32::System::{
    JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
        JobObjectBasicProcessIdList, QueryInformationJobObject, TerminateJobObject,
    },
    Pipes::PeekNamedPipe,
    Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, ResumeThread,
    },
};

pub(super) const TERMINATED: i32 = 1;

pub(crate) struct ProcessGroup {
    job: OwnedHandle,
    game: Option<OwnedHandle>,
    pub(super) reap_on_drop: bool,
}

impl ProcessGroup {
    pub(crate) fn new(command: &mut Command) -> Result<Self, String> {
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        let job = unsafe { CreateJobObjectW(null(), null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        Ok(Self {
            job: unsafe { OwnedHandle::from_raw_handle(job) },
            game: None,
            reap_on_drop: false,
        })
    }

    pub(super) fn handle(&self) -> RawHandle {
        self.job.as_raw_handle()
    }

    pub(crate) fn assign(&self, child: &mut Child) -> Result<(), String> {
        if unsafe { AssignProcessToJobObject(self.handle(), child.as_raw_handle()) } == 0
            || unsafe { ResumeThread(child.main_thread_handle().as_raw_handle()) } == u32::MAX
        {
            let error = io::Error::last_os_error();
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.to_string());
        }
        Ok(())
    }

    pub(super) fn track_game(&mut self, process: &crate::GameProcess) {
        self.game = process.0.try_clone().ok();
    }

    pub(super) fn request_close(&self) -> bool {
        use windows_sys::Win32::{
            Foundation::{HWND, LPARAM},
            System::Threading::{GetCurrentProcessId, GetProcessId, WaitForSingleObject},
            UI::WindowsAndMessaging::*,
        };
        struct Search {
            pid: u32,
            found: Option<HWND>,
            ambiguous: bool,
        }
        unsafe extern "system" fn inspect(window: HWND, state: LPARAM) -> i32 {
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(window, &mut pid);
                if pid == (*(state as *const Search)).pid {
                    let mut name = [0u16; 32];
                    let length = GetClassNameW(window, name.as_mut_ptr(), 32);
                    if length > 0
                        && matches!(
                            String::from_utf16_lossy(&name[..length as usize]).as_str(),
                            "GLFW30" | "LWJGL"
                        )
                    {
                        let search = &mut *(state as *mut Search);
                        if search.found.replace(window).is_some() {
                            search.ambiguous = true;
                        }
                    }
                }
            }
            1
        }
        unsafe extern "system" fn top(window: HWND, state: LPARAM) -> i32 {
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(window, &mut pid);
                if pid == GetCurrentProcessId() {
                    EnumChildWindows(window, Some(inspect), state);
                } else {
                    inspect(window, state);
                }
            }
            1
        }
        let Some(process) = &self.game else {
            return false;
        };
        let handle = process.as_raw_handle();
        unsafe {
            let mut search = Search {
                pid: GetProcessId(handle),
                found: None,
                ambiguous: false,
            };
            if search.pid == 0
                || EnumWindows(Some(top), std::ptr::from_mut(&mut search) as LPARAM) == 0
                || search.ambiguous
            {
                return false;
            }
            let Some(window) = search.found else {
                return false;
            };
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            pid == search.pid
                && WaitForSingleObject(handle, 0) == windows_sys::Win32::Foundation::WAIT_TIMEOUT
                && PostMessageW(window, WM_CLOSE, 0, 0) != 0
        }
    }

    fn active_processes(&self) -> io::Result<u32> {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        if unsafe {
            QueryInformationJobObject(
                self.handle(),
                JobObjectBasicAccountingInformation,
                std::ptr::from_mut(&mut info).cast(),
                size_of_val(&info) as u32,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(info.ActiveProcesses)
    }

    pub(super) fn reap_descendants(&mut self) -> io::Result<bool> {
        let grace = std::time::Instant::now();
        loop {
            if self.active_processes()? == 0 {
                self.reap_on_drop = false;
                return Ok(false);
            }
            if grace.elapsed() >= Duration::from_millis(250) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !self.terminate() {
            return Err(io::Error::last_os_error());
        }
        self.reap_on_drop = false;
        let start = std::time::Instant::now();
        while self.active_processes()? != 0 {
            if start.elapsed() >= Duration::from_secs(5) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Timed out waiting for the terminated game processes to exit.",
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(true)
    }

    pub(crate) fn terminate(&self) -> bool {
        unsafe { TerminateJobObject(self.handle(), TERMINATED as u32) != 0 }
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        if self.reap_on_drop && self.reap_descendants().is_err() {
            self.terminate();
        }
    }
}

pub(super) fn drain(
    output: &mut Output,
    pipe: &mut Option<impl Read + AsRawHandle>,
    log: &mut impl FnMut(&str, &str),
) -> Result<usize, String> {
    let Some(reader) = pipe.as_mut() else {
        return Ok(0);
    };
    let mut available = 0;
    if unsafe {
        PeekNamedPipe(
            reader.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            &mut available,
            null_mut(),
        )
    } == 0
    {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::BrokenPipe {
            return Err(error.to_string());
        }
        *pipe = None;
        output.finish(log);
        return Ok(0);
    }
    if available == 0 {
        return Ok(0);
    }
    output.drain(&mut Some(reader.take(u64::from(available))), log)
}

impl Running {
    pub(super) fn write(
        &mut self,
        bytes: &[u8],
        cancelled: &dyn Fn() -> bool,
        mut log: impl FnMut(&str, &str),
    ) -> io::Result<()> {
        let mut input = self
            .0
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("Game input is unavailable."))?;
        let bytes = bytes.to_owned();
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new().spawn(move || {
            let result = input.write_all(&bytes);
            let _ = sender.send((input, result));
        })?;
        loop {
            if cancelled() {
                return Err(io::Error::other("Aborted"));
            }
            self.drain(&mut log).map_err(io::Error::other)?;
            match receiver.recv_timeout(Duration::from_millis(30)) {
                Ok((input, result)) => {
                    self.0.stdin = Some(input);
                    return result;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::other("Game input closed."));
                }
            }
            if self.0.try_wait()?.is_some() {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "Game crashed."));
            }
        }
    }
}

fn is_java(job: RawHandle, pid: u32, identities: &[(u64, u64)]) -> bool {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return false;
    }
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let mut member = 0;
    if unsafe { IsProcessInJob(process.as_raw_handle(), job, &mut member) } == 0 || member == 0 {
        return false;
    }
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(
            process.as_raw_handle(),
            PROCESS_NAME_WIN32,
            path.as_mut_ptr(),
            &mut length,
        )
    } == 0
    {
        return false;
    }
    let path = PathBuf::from(OsString::from_wide(&path[..length as usize]));
    path.snapshot()
        .is_ok_and(|info| identities.contains(&crate::library::identity(&info)))
}

pub(super) fn matching_java(job: RawHandle, direct: u32, identities: &[(u64, u64)]) -> Option<u32> {
    if is_java(job, direct, identities) {
        return Some(direct);
    }
    #[repr(C)]
    struct ProcessList {
        assigned: u32,
        count: u32,
        ids: [usize; 256],
    }
    let mut list = ProcessList {
        assigned: 0,
        count: 0,
        ids: [0; 256],
    };
    if unsafe {
        QueryInformationJobObject(
            job,
            JobObjectBasicProcessIdList,
            (&mut list as *mut ProcessList).cast(),
            size_of::<ProcessList>() as u32,
            null_mut(),
        )
    } == 0
        || list.assigned != list.count
    {
        return None;
    }
    let mut matches = list
        .ids
        .get(..list.count as usize)?
        .iter()
        .map(|&pid| pid as u32)
        .filter(|&pid| pid != direct && is_java(job, pid, identities));
    let pid = matches.next()?;
    matches.next().is_none().then_some(pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn command(script: &str) -> Command {
        let mut command = Command::new("cmd.exe");
        command.args(["/d", "/c", script]);
        command
    }

    #[test]
    fn child_output_and_exit_status_survive_a_closed_input_pipe() {
        let mut process =
            Running::spawn(command("echo out & echo err 1>&2 & exit /b 7"), true, true).unwrap();
        let start = Instant::now();
        let mut lines = Vec::new();
        let mut log = |_: &str, message: &str| lines.push(message.trim().to_owned());
        loop {
            process.drain(&mut log).unwrap();
            if let Some(status) = process.0.try_wait().unwrap() {
                assert_eq!(status.code(), Some(7));
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            process.poll(false);
        }
        process.finish(log).unwrap();
        assert!(lines.iter().any(|line| line == "out"));
        assert!(lines.iter().any(|line| line == "err"));
        assert_eq!(
            process
                .write(b"launch\n", &|| false, |_, _| {})
                .unwrap_err()
                .kind(),
            io::ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn terminating_wrapper_also_stops_its_descendant() {
        let mut process =
            Running::spawn(command("ping -n 30 127.0.0.1 > nul"), true, true).unwrap();
        let wait_for_count = |process: &Running, expected| {
            let start = Instant::now();
            loop {
                let count = process.3.active_processes().unwrap();
                if count == expected {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "active processes: {count}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait_for_count(&process, 2);
        process.terminate();
        wait_for_count(&process, 0);
    }

    #[test]
    fn exited_wrapper_cannot_leave_a_live_child_after_game_cleanup() {
        let (_temp, job, _) = super::super::super::tests::fixture();
        for code in [0, 7] {
            let script = format!("start /b ping.exe -n 30 127.0.0.1 > nul & exit /b {code}");
            let mut game = Running::spawn(command(&script), true, true).unwrap();
            game.3.reap_on_drop = true;
            assert_eq!(game.0.wait().unwrap().code(), Some(code));
            assert!(game.3.active_processes().unwrap() > 0);

            let status = job.wait(&mut game, true).unwrap();
            assert_eq!(status, if code == 0 { TERMINATED } else { code });
            assert_eq!(game.3.active_processes().unwrap(), 0);
        }
    }

    #[test]
    fn dropping_an_exited_game_wrapper_reaps_its_child() {
        let mut game = Running::spawn(
            command("start /b ping.exe -n 30 127.0.0.1 > nul"),
            true,
            true,
        )
        .unwrap();
        game.3.reap_on_drop = true;
        assert!(game.0.wait().unwrap().success());
        let observer = ProcessGroup {
            job: game.3.job.try_clone().unwrap(),
            game: None,
            reap_on_drop: false,
        };
        assert!(observer.active_processes().unwrap() > 0);
        drop(game);
        assert_eq!(observer.active_processes().unwrap(), 0);
    }

    #[test]
    fn unread_input_can_be_cancelled_and_the_child_reaped() {
        let mut process =
            Running::spawn(command("ping -n 30 127.0.0.1 > nul"), true, true).unwrap();
        let start = Instant::now();
        let cancelled = || start.elapsed() > Duration::from_millis(100);
        let error = process
            .write(&vec![b'x'; 1024 * 1024], &cancelled, |_, _| {})
            .unwrap_err();
        assert_eq!(error.to_string(), "Aborted");
        process.terminate();
        assert!(process.0.try_wait().unwrap().is_some());
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    #[ignore = "requires a JDK and SHEEP_TEST_JARS pointing to built Java helpers"]
    fn windows_jvm_launch_protocol() {
        use crate::{metadata::Profile, runtime::Java};
        use serde_json::json;
        let (_root, mut job, _events) = super::super::super::tests::fixture();
        job.account.name = "Sheep fixture".into();
        let jdk = PathBuf::from(std::env::var_os("JAVA_HOME").unwrap());
        let jars = PathBuf::from(std::env::var_os("SHEEP_TEST_JARS").unwrap());
        let java = Java {
            path: jdk.join("bin/java.exe"),
            version: "17".into(),
            arch: std::env::consts::ARCH.into(),
            vendor: "Fixture".into(),
            runtime_home: None,
            warnings: String::new(),
        };
        assert!(
            Command::new(&java.path)
                .arg("-jar")
                .arg(jars.join("JavaCheck.jar"))
                .output()
                .unwrap()
                .status
                .success()
        );
        let classes = job.game.join("client classes");
        std::fs::create_dir(&classes).unwrap();
        let source = classes.join("Client.java");
        std::fs::write(&source, r#"
            public class Client {
                public static void main(String[] args) throws Exception {
                    String[] expected = {
                        "--name", "Sheep fixture", "--type", "msa",
                        "--uuid", "1111111111114111811111111111111a",
                        "--token", "fixture-game-token",
                        "--session", "token:fixture-game-token:1111111111114111811111111111111a",
                        "--xuid", "fixture-xid", "--clientId", "fixture-client"
                    };
                    if (!java.util.Arrays.equals(expected, java.util.Arrays.copyOf(args, expected.length))) {
                        throw new AssertionError();
                    }
                    if (System.getenv("INST_JAVA_ARGS").contains("fixture-game-token")) {
                        throw new AssertionError();
                    }
                    java.nio.file.Files.write(java.nio.file.Paths.get("client.started"), new byte[]{42});
                }
            }
        "#).unwrap();
        assert!(
            Command::new(jdk.join("bin/javac.exe"))
                .arg(crate::runtime::java::argument_path(&source))
                .status()
                .unwrap()
                .success()
        );
        let mut component = json!({"uid":"net.minecraft","version":"1.20.1",
            "mainClass":"Client","minecraftArguments":"--name ${auth_player_name} --type ${user_type} --uuid ${auth_uuid} --token ${auth_access_token} --session ${auth_session} --xuid ${auth_xuid} --clientId ${clientid}",
            "mainJar":{"name":"qa:client:1","MMC-hint":"local","MMC-filename":"client.jar"}});
        for traits in [json!([]), json!(["legacyLaunch", "noapplet"])] {
            component["+traits"] = traits;
            let profile = Profile {
                minecraft: component.clone(),
                components: vec![component.clone()],
                majors: vec![17],
                java_name: String::new(),
            };
            let mut artifacts = super::super::super::prepare::Artifacts::new(
                &job.engine,
                &job.path,
                &profile,
                &java,
                false,
            )
            .unwrap();
            artifacts.main_jar = classes.clone();
            let script = job.launch_script(&profile, &artifacts).unwrap();
            let args = job.java_args(&profile, &java, &artifacts);
            let marker = job.game.join("client.started");
            for signal in ["abort", "launch"] {
                let command = job
                    .game_command_with_jars(&java, &artifacts, &args, |name| Ok(jars.join(name)))
                    .unwrap();
                assert!(
                    !command
                        .get_args()
                        .any(|arg| arg.to_string_lossy().contains("fixture-game-token"))
                );
                let mut child = Running::spawn(command, true, true).unwrap();
                child
                    .write(
                        format!("{script}{signal}\n").as_bytes(),
                        &|| false,
                        |_, _| {},
                    )
                    .unwrap();
                drop(child.0.stdin.take());
                let start = Instant::now();
                let status = loop {
                    child.drain(|_, _| {}).unwrap();
                    if let Some(status) = child.0.try_wait().unwrap() {
                        break status;
                    }
                    if start.elapsed() > Duration::from_secs(30) {
                        child.terminate();
                        panic!("JVM did not exit");
                    }
                    std::thread::sleep(Duration::from_millis(20));
                };
                if signal == "abort" {
                    assert!(!marker.exists());
                } else {
                    assert!(status.success(), "{status}");
                    assert_eq!(std::fs::read(&marker).unwrap(), [42]);
                    std::fs::remove_file(&marker).unwrap();
                }
            }
        }
    }

    #[test]
    fn windows_close_reaches_only_the_tracked_child() {
        use std::os::windows::io::AsHandle;
        use windows_sys::Win32::{
            System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
        };
        const FLAG: &str = "SHEEP_TEST_GAME_WINDOW";
        if let Some(mode) = std::env::var_os(FLAG) {
            unsafe {
                let class = WNDCLASSW {
                    hInstance: GetModuleHandleW(null()),
                    lpfnWndProc: Some(DefWindowProcW),
                    lpszClassName: windows_sys::w!("GLFW30"),
                    ..Default::default()
                };
                assert_ne!(RegisterClassW(&class), 0);
                let window = CreateWindowExW(
                    0,
                    class.lpszClassName,
                    windows_sys::w!("Fixture"),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    200,
                    200,
                    null_mut(),
                    null_mut(),
                    class.hInstance,
                    null(),
                );
                assert!(!window.is_null());
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(12) {
                    let mut message = MSG::default();
                    if PeekMessageW(&mut message, window, WM_CLOSE, WM_CLOSE, PM_REMOVE) != 0
                        && mode == "responsive"
                    {
                        DestroyWindow(window);
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                panic!("expected WM_CLOSE or termination");
            }
        }
        for mode in ["responsive", "hung"] {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .env(FLAG, mode)
                .arg("windows_close_reaches_only_the_tracked_child");
            let mut game = Running::spawn(command, false, false).unwrap();
            assert!(!game.3.request_close());
            let handle = game.0.as_handle().try_clone_to_owned().unwrap();
            game.3.track_game(&crate::GameProcess(handle));
            let start = Instant::now();
            while !game.3.request_close() {
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(20));
            }
            if mode == "responsive" {
                assert!(game.0.wait().unwrap().success());
            } else {
                std::thread::sleep(Duration::from_millis(100));
                assert!(game.0.try_wait().unwrap().is_none());
                game.terminate();
                assert_eq!(game.0.wait().unwrap().code(), Some(TERMINATED));
            }
        }
    }
}

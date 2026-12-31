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
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JobObjectBasicProcessIdList,
        QueryInformationJobObject, TerminateJobObject,
    },
    Pipes::PeekNamedPipe,
    Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, ResumeThread,
    },
};

pub(super) const TERMINATED: i32 = 1;

pub(crate) struct ProcessGroup(OwnedHandle);

impl ProcessGroup {
    pub(crate) fn new(command: &mut Command) -> Result<Self, String> {
        // Do not let a wrapper create descendants outside the job.
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        // The unnamed job handle belongs exclusively to this launch.
        let job = unsafe { CreateJobObjectW(null(), null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(job) }))
    }

    pub(super) fn handle(&self) -> RawHandle {
        self.0.as_raw_handle()
    }

    pub(crate) fn assign(&self, child: &mut Child) -> Result<(), String> {
        // The child owns both handles until this call returns. On failure the
        // thread is still suspended, so terminate the process directly before Drop.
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

    pub(crate) fn terminate(&self) -> bool {
        unsafe { TerminateJobObject(self.handle(), TERMINATED as u32) != 0 }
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
    // This loop is the only reader. Limit reads to bytes already buffered.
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
        // Windows child stdin is synchronous. Keep draining both outputs while
        // the writer waits for Java to consume the script.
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
                self.3.terminate();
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
    // JOBOBJECT_BASIC_PROCESS_ID_LIST has a variable-length array.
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
        use windows_sys::Win32::System::JobObjects::{
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
        };
        let mut process =
            Running::spawn(command("ping -n 30 127.0.0.1 > nul"), true, true).unwrap();
        let wait_for_count = |process: &Running, expected| {
            let start = Instant::now();
            loop {
                let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
                // The job handle stays open after the direct child is reaped.
                let ok = unsafe {
                    QueryInformationJobObject(
                        process.3.handle(),
                        JobObjectBasicAccountingInformation,
                        std::ptr::from_mut(&mut info).cast(),
                        size_of_val(&info) as u32,
                        null_mut(),
                    )
                };
                assert_ne!(ok, 0);
                if info.ActiveProcesses == expected {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "active processes: {}",
                    info.ActiveProcesses
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait_for_count(&process, 2);
        process.terminate();
        wait_for_count(&process, 0);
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
}

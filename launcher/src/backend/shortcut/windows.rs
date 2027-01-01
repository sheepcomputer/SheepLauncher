use super::*;
use sheep_engine::platform::{create_frontend_pipe, frontend_pipe_name, open_frontend_pipe};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use windows_sys::Win32::{
    Foundation::{ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING},
    Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE},
    System::Pipes::{ConnectNamedPipe, DisconnectNamedPipe, PeekNamedPipe},
};

pub(super) fn open_lock(data: &Path, create: bool) -> io::Result<File> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(create)
        .truncate(false)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(data.join(LOCK))?;
    frontend_pipe_name(&file)?;
    Ok(file)
}

impl Configuration {
    pub(super) fn listen(lock: File, requests: OpenQueue) -> io::Result<Owner> {
        let name = frontend_pipe_name(&lock)?;
        let listener = create_frontend_pipe(&name, true, MAX_PEERS as u32 + 2, OPEN_LIMIT as u32)?;
        let sender = requests.sender.clone();
        let server = thread::Builder::new()
            .name("sheep-open".into())
            .spawn(move || serve(listener, &name, sender))?;
        Ok(Owner {
            _lock: lock,
            server: Some(server),
            requests,
        })
    }

    pub(super) fn open_peer(&self) -> Option<File> {
        let lock = open_lock(&self.data, false).ok()?;
        open_frontend_pipe(&frontend_pipe_name(&lock).ok()?).ok()
    }
}

// std::fs::File maps both ERROR_NO_DATA and a broken pipe to Ok(0).
// Peek first so a slow but connected peer can still finish its message.
fn read_message(pipe: &mut File, bytes: &mut [u8]) -> io::Result<Option<usize>> {
    let mut available = 0;
    if unsafe {
        PeekNamedPipe(
            pipe.as_raw_handle(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &mut available,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if available == 0 {
        return Ok(None);
    }
    pipe.read(bytes).map(Some)
}

pub(super) fn exchange(mut stream: File, payload: &[u8]) -> io::Result<()> {
    // A single message is the entire request. Never retry a partial write.
    if stream.write(payload)? != payload.len() {
        return Err(io::ErrorKind::WriteZero.into());
    }
    let deadline = Instant::now() + REPLY_TIMEOUT;
    let mut reply = [0; 2];
    loop {
        match read_message(&mut stream, &mut reply)? {
            Some(2) if reply == *b"OK" => return Ok(()),
            None if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            _ => return Err(io::ErrorKind::ConnectionAborted.into()),
        }
    }
}

fn serve(mut listener: File, name: &str, sender: async_channel::Sender<PendingOpen>) {
    let mut peers = Vec::<(File, Instant)>::new();
    let mut input = vec![0; OPEN_LIMIT];
    while !sender.is_closed() {
        // PIPE_NOWAIT lets an incomplete client expire without blocking others.
        let connected =
            unsafe { ConnectNamedPipe(listener.as_raw_handle(), std::ptr::null_mut()) } != 0;
        let status = io::Error::last_os_error().raw_os_error();
        if connected || status != Some(ERROR_PIPE_LISTENING as i32) {
            // Keep a listening instance alive while previous replies are pending.
            let Ok(next) =
                create_frontend_pipe(name, false, MAX_PEERS as u32 + 2, OPEN_LIMIT as u32)
            else {
                // Retain endpoint ownership if a replacement cannot be allocated.
                unsafe {
                    DisconnectNamedPipe(listener.as_raw_handle());
                }
                thread::sleep(Duration::from_millis(10));
                continue;
            };
            let pipe = std::mem::replace(&mut listener, next);
            if (connected || status == Some(ERROR_PIPE_CONNECTED as i32))
                && peers.len() + sender.len() < MAX_PEERS
            {
                peers.push((pipe, Instant::now() + PEER_TIMEOUT));
            }
        }
        peers.retain_mut(|(stream, deadline)| {
            if Instant::now() >= *deadline {
                return false;
            }
            match read_message(stream, &mut input) {
                Ok(None) => true,
                Ok(Some(n)) if n > 0 => {
                    if let Some(request) = read_open(&input[..n])
                        && let Ok(pipe) = stream.try_clone()
                    {
                        let _ = sender.try_send(PendingOpen {
                            request,
                            reply: Some((pipe, Instant::now() + REPLY_TIMEOUT)),
                        });
                    }
                    false
                }
                _ => false,
            }
        });
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connect(config: &Configuration) -> File {
        let start = Instant::now();
        loop {
            if let Some(pipe) = config.open_peer() {
                return pipe;
            }
            assert!(start.elapsed() < REPLY_TIMEOUT);
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn saturation_and_lock_replacement_do_not_disable_forwarding() {
        let temp = tempfile::tempdir().unwrap();
        let config = Configuration {
            data: temp.path().to_owned(),
        };
        let owner =
            Configuration::listen(claim(&config.data).unwrap().unwrap(), OpenQueue::new()).unwrap();
        assert!(std::fs::rename(config.data.join(LOCK), config.data.join("moved")).is_err());
        let stalled: Vec<_> = (0..MAX_PEERS + 2).map(|_| connect(&config)).collect();
        drop(stalled);
        thread::sleep(Duration::from_millis(100));
        thread::scope(|scope| {
            let pending = scope.spawn(|| config.forward(&OpenRequest::Activate));
            owner.requests.wait_for_request();
            assert!(matches!(owner.requests.pop(), Some(OpenRequest::Activate)));
            pending.join().unwrap().unwrap();
        });
    }

    #[test]
    fn routes_only_to_the_matching_owner_and_waits_for_acknowledgement() {
        let root = tempfile::tempdir().unwrap();
        let setup = |name: &str| {
            let data = root.path().join(name);
            std::fs::create_dir(&data).unwrap();
            let config = Configuration { data };
            let lock = claim(&config.data).unwrap().unwrap();
            let owner = Configuration::listen(lock, OpenQueue::new()).unwrap();
            (config, owner)
        };
        let (first, owner) = setup("first");
        let (_, other) = setup("other");
        let mut stalled = connect(&first);
        thread::scope(|scope| {
            let pending = scope.spawn(|| first.forward(&OpenRequest::Activate));
            owner.requests.wait_for_request();
            assert!(other.requests.pop().is_none());
            assert!(!pending.is_finished());
            assert!(matches!(owner.requests.pop(), Some(OpenRequest::Activate)));
            pending.join().unwrap().unwrap();
        });
        let mut malformed = connect(&first);
        malformed
            .write_all(br#"{"command":"activate","extra":true}"#)
            .unwrap();
        let mut abandoned = connect(&first);
        abandoned
            .write_all(br#"{"command":"show","id":"Bad"}"#)
            .unwrap();
        owner.requests.wait_for_request();
        drop(abandoned);
        assert!(owner.requests.pop().is_none());
        let start = Instant::now();
        while matches!(read_message(&mut stalled, &mut [0]), Ok(None)) {
            assert!(start.elapsed() < REPLY_TIMEOUT);
            thread::sleep(Duration::from_millis(10));
        }
        assert!(read_message(&mut stalled, &mut [0]).is_err());
        thread::scope(|scope| {
            let pending = scope.spawn(|| {
                first.forward(&OpenRequest::Import {
                    urls: vec!["https://example.invalid/pack.zip".into()],
                })
            });
            owner.requests.wait_for_request();
            owner.stop_accepting();
            assert!(pending.join().unwrap().is_err());
        });
        drop(owner);
        assert!(first.open_peer().is_none());
        assert!(claim(&first.data).unwrap().is_some());
    }
}

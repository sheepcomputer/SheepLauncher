use super::Configuration;
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{File, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
};
#[cfg(unix)]
use std::{
    io::Read,
    net::Shutdown,
    os::fd::AsRawFd,
    os::unix::{
        fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    thread,
    time::{Duration, Instant},
};
use url::Url;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ShortcutLaunch {
    pub uuid: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_window: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}

fn valid_target(server: Option<&str>, world: Option<&str>) -> bool {
    server.is_none_or(|s| text(s, 2048))
        && world.is_none_or(|w| {
            server.is_none()
                && text(w, 2048)
                && !matches!(w, "." | "..")
                && !w.contains(['/', '\\'])
        })
}

impl ShortcutLaunch {
    pub(super) fn valid(&self) -> bool {
        let id = |s: &str| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit());
        id(&self.uuid)
            && self.profile.as_deref().is_none_or(id)
            && valid_target(self.server.as_deref(), self.world.as_deref())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "command", rename_all = "lowercase", deny_unknown_fields)]
pub enum OpenRequest {
    Activate,
    Show {
        id: String,
    },
    Import {
        urls: Vec<String>,
    },
    Shortcut(ShortcutLaunch),
    Launch {
        id: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        show_window: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        profile: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        world: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        server: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        offline: Option<String>,
    },
}

impl OpenRequest {
    pub(crate) fn supports_import_url(raw: &str) -> bool {
        text(raw, 8192)
            && Url::parse(raw).is_ok_and(|url| {
                matches!(
                    url.scheme(),
                    "file" | "https" | "sheeplauncher" | "prismlauncher" | "modrinth"
                )
            })
    }

    pub(crate) fn valid(&self) -> bool {
        let player =
            |s: &str| text(s, 16) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        match self {
            Self::Activate => true,
            Self::Show { id } => {
                text(id, 2048) && !matches!(id.as_str(), "." | "..") && !id.contains(['/', '\\'])
            }
            Self::Import { urls } => {
                (1..=32).contains(&urls.len()) && urls.iter().all(|s| Self::supports_import_url(s))
            }
            Self::Shortcut(request) => request.valid(),
            Self::Launch {
                id,
                profile,
                world,
                server,
                offline,
                ..
            } => {
                text(id, 2048)
                    && profile.as_deref().is_none_or(player)
                    && offline.as_deref().is_none_or(|s| s.len() >= 3 && player(s))
                    && valid_target(server.as_deref(), world.as_deref())
            }
        }
    }
}

pub struct Invocation {
    pub data: Option<PathBuf>,
    pub request: OpenRequest,
    pub live_check: bool,
}

enum Command {
    Run(Invocation),
    Print(&'static str),
}

const INVALID: &str = "Invalid Sheep launch or import arguments.";
const VERSION: &str = concat!("SheepLauncher ", env!("CARGO_PKG_VERSION"), "\n");
const HELP: &str = "SheepLauncher [options] [file or URL ...]

  -d, --dir <directory>      Use a Sheep data directory
  -l, --launch <instance>    Launch an instance by folder ID
  -s, --server <address>     Join a server with --launch
  -w, --world <folder>       Open a world with --launch
  -a, --profile <name>       Use a saved profile with --launch
  -o, --offline <name>       Use a temporary player name with --launch
      --show-window          Keep the launcher visible during launch
      --show <instance>      Open the instance editor by folder ID
  -I, --import <file or URL> Review a local file or direct HTTPS archive
      --alive                Write live.check after startup
  -h, --help                 Show this help and exit
  -v, --version              Print the launcher version and exit
";

impl Invocation {
    pub fn from_args() -> Result<Option<Self>, String> {
        let command = Self::parse(
            env::args_os()
                .skip(1)
                .map(|s| s.into_string().map_err(|_| INVALID))
                .collect::<Result<Vec<_>, _>>()?,
        )
        .map_err(str::to_owned)?;
        match command {
            Command::Run(invocation) => Ok(Some(invocation)),
            Command::Print(message) => {
                io::stdout()
                    .write_all(message.as_bytes())
                    .map_err(|e| e.to_string())?;
                Ok(None)
            }
        }
    }

    fn parse(args: Vec<String>) -> Result<Command, &'static str> {
        let (mut data, mut id, mut profile, mut world, mut server, mut offline) =
            (None, None, None, None, None, None);
        let mut imports = Vec::new();
        let mut shortcut = false;
        let mut information = None;
        let (mut show, mut show_window, mut live_check) = (None, false, false);
        let mut args = args.into_iter().peekable();
        if args.peek().is_some_and(|s| s.starts_with("-psn_")) {
            args.next();
        }
        while let Some(flag) = args.next() {
            let (key, inline) = flag
                .split_once('=')
                .map_or((flag.as_str(), None), |(k, v)| (k, Some(v)));
            let mut value = || {
                inline
                    .map(str::to_owned)
                    .or_else(|| args.next())
                    .filter(|s| !s.is_empty())
                    .ok_or(INVALID)
            };
            let field = match key {
                "--help" | "--help-all" | "-h" if inline.is_none() => {
                    information.get_or_insert(HELP);
                    continue;
                }
                "--version" | "-v" if inline.is_none() => {
                    information = Some(VERSION);
                    continue;
                }
                "--alive" if inline.is_none() => {
                    live_check = true;
                    continue;
                }
                "--show-window" if inline.is_none() => {
                    show_window = true;
                    continue;
                }
                "--show" => &mut show,
                "--data" | "--dir" | "-d" => {
                    if data.is_some() {
                        return Err(INVALID);
                    }
                    data = Some(PathBuf::from(value()?));
                    shortcut = key == "--data";
                    continue;
                }
                "--launch" | "-l" => &mut id,
                "--profile" | "-a" => &mut profile,
                "--world" | "-w" => &mut world,
                "--server" | "-s" => &mut server,
                "--offline" | "-o" => &mut offline,
                "--import" | "-I" => {
                    imports.push(value()?);
                    continue;
                }
                "--" if inline.is_none() => {
                    imports.extend(args);
                    break;
                }
                _ if !flag.starts_with('-') => {
                    imports.push(flag);
                    continue;
                }
                _ => return Err(INVALID),
            };
            if field.replace(value()?).is_some() {
                return Err(INVALID);
            }
        }
        if let Some(output) = information {
            return Ok(Command::Print(output));
        }
        if let Some(path) = &mut data {
            if shortcut && (!path.is_absolute() || !path.is_dir()) {
                return Err(INVALID);
            }
            *path = path
                .canonicalize()
                .or_else(|_| std::path::absolute(&*path))
                .map_err(|_| INVALID)?;
        }
        let request = if let Some(id) = id {
            if !imports.is_empty() || show.is_some() {
                return Err(INVALID);
            }
            if shortcut {
                if offline.is_some() {
                    return Err(INVALID);
                }
                OpenRequest::Shortcut(ShortcutLaunch {
                    uuid: id,
                    show_window,
                    profile,
                    world,
                    server,
                })
            } else {
                if server.is_some() {
                    world = None;
                }
                OpenRequest::Launch {
                    id,
                    show_window,
                    profile,
                    world,
                    server,
                    offline,
                }
            }
        } else if shortcut
            || profile.is_some()
            || world.is_some()
            || server.is_some()
            || offline.is_some()
        {
            return Err(INVALID);
        } else if let Some(id) = show {
            if !imports.is_empty() {
                return Err(INVALID);
            }
            OpenRequest::Show { id }
        } else if imports.is_empty() {
            OpenRequest::Activate
        } else {
            let urls = imports
                .into_iter()
                .map(|input| {
                    if Path::new(&input).is_file() {
                        let absolute = std::path::absolute(input).map_err(|_| INVALID)?;
                        Ok(Url::from_file_path(absolute)
                            .map_err(|_| INVALID)?
                            .to_string())
                    } else {
                        Ok(input)
                    }
                })
                .collect::<Result<_, &'static str>>()?;
            OpenRequest::Import { urls }
        };
        if !request.valid() {
            return Err(INVALID);
        }
        Ok(Command::Run(Self {
            data,
            request,
            live_check,
        }))
    }
}

#[cfg(unix)]
const OPEN_LIMIT: usize = 256 * 1024;
#[cfg(unix)]
const FORWARD_FAILED: &str = "Couldn’t forward the request to the running Sheep Launcher.";
const LOCK: &str = ".sheep-frontend.lock";

#[cfg(unix)]
const REPLY_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenPolicy {
    Starting,
    Ready,
    Failed,
}

struct PendingOpen {
    request: OpenRequest,
    #[cfg(unix)]
    reply: Option<(UnixStream, Instant)>,
}

#[derive(Clone)]
pub struct OpenQueue {
    sender: async_channel::Sender<PendingOpen>,
    receiver: async_channel::Receiver<PendingOpen>,
}

impl OpenQueue {
    pub fn new() -> Self {
        let (sender, receiver) = async_channel::unbounded();
        Self { sender, receiver }
    }

    pub fn push(&self, request: OpenRequest) {
        let _ = self.sender.try_send(PendingOpen {
            request,
            #[cfg(unix)]
            reply: None,
        });
    }

    pub fn pop(&self) -> Option<OpenRequest> {
        self.pop_for_engine(OpenPolicy::Ready)
    }

    pub fn pop_for_engine(&self, policy: OpenPolicy) -> Option<OpenRequest> {
        while let Ok(pending) = self.receiver.try_recv() {
            let accept = match policy {
                OpenPolicy::Ready => true,
                #[cfg(unix)]
                OpenPolicy::Starting => pending.reply.is_none(),
                #[cfg(windows)]
                OpenPolicy::Starting => true,
                OpenPolicy::Failed => false,
            };
            if !accept && !matches!(pending.request, OpenRequest::Activate) {
                continue;
            }
            #[cfg(unix)]
            if let Some((mut stream, deadline)) = pending.reply
                && (Instant::now() >= deadline || stream.write_all(b"OK").is_err())
            {
                continue;
            }
            return Some(pending.request);
        }
        None
    }

    fn close(&self) {
        self.sender.close();
        while self.receiver.try_recv().is_ok() {}
    }

    #[cfg(all(test, unix))]
    pub(super) fn wait_for_request(&self) {
        let start = Instant::now();
        while self.receiver.is_empty() {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(2));
        }
    }
}

pub struct Owner {
    _lock: File,
    #[cfg(unix)]
    directory: tempfile::TempDir,
    pub requests: OpenQueue,
}

impl Owner {
    pub fn stop_accepting(&self) {
        self.requests.close();
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.stop_accepting();
        #[cfg(unix)]
        let _ = UnixStream::connect(self.directory.path().join("open"));
    }
}

#[cfg(unix)]
const MAX_PEERS: usize = 16;
#[cfg(unix)]
const PEER_TIMEOUT: Duration = Duration::from_secs(2);

#[cfg(unix)]
struct Peer {
    stream: UnixStream,
    input: Vec<u8>,
    deadline: Instant,
}

#[cfg(unix)]
impl Peer {
    fn receive(&mut self, sender: &async_channel::Sender<PendingOpen>) -> bool {
        let mut buffer = [0; 8192];
        match self.stream.read(&mut buffer) {
            Ok(0) => {
                if sender.len() < MAX_PEERS
                    && let Some(request) = read_open(&self.input)
                    && let Ok(stream) = self.stream.try_clone()
                {
                    let _ = sender.try_send(PendingOpen {
                        request,
                        reply: Some((stream, Instant::now() + REPLY_TIMEOUT)),
                    });
                }
                false
            }
            Ok(n) if self.input.len() + n <= OPEN_LIMIT => {
                self.input.extend_from_slice(&buffer[..n]);
                true
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                true
            }
            _ => false,
        }
    }
}

#[cfg(unix)]
fn serve(listener: UnixListener, sender: async_channel::Sender<PendingOpen>) {
    let mut peers = Vec::<Peer>::new();
    while !sender.is_closed() {
        let watch = |fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let mut ready = vec![watch(listener.as_raw_fd())];
        ready.extend(peers.iter().map(|peer| watch(peer.stream.as_raw_fd())));
        let timeout = peers.first().map_or(-1, |peer| {
            peer.deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as i32
                + 1
        });
        if unsafe { libc::poll(ready.as_mut_ptr(), ready.len() as _, timeout) } < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return;
        }
        let mut events = ready.iter().skip(1);
        peers.retain_mut(|peer| {
            let event = events.next().unwrap();
            Instant::now() < peer.deadline && (event.revents == 0 || peer.receive(&sender))
        });
        if ready[0].revents != 0 {
            match listener.accept() {
                Ok((stream, _)) => {
                    if peers.len() < MAX_PEERS && stream.set_nonblocking(true).is_ok() {
                        peers.push(Peer {
                            stream,
                            input: Vec::new(),
                            deadline: Instant::now() + PEER_TIMEOUT,
                        });
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(_) => return,
            }
        }
    }
}

#[cfg(any(unix, test))]
fn read_open(input: &[u8]) -> Option<OpenRequest> {
    let request: OpenRequest = serde_json::from_slice(input).ok()?;
    if !request.valid()
        || matches!(request, OpenRequest::Activate)
            && serde_json::from_slice::<serde_json::Value>(input).ok()?
                != serde_json::json!({"command":"activate"})
    {
        return None;
    }
    Some(request)
}

impl Configuration {
    #[cfg(windows)]
    pub fn forward(&self, _: &OpenRequest) -> Result<(), String> {
        Err("Sheep is already running. Open this request from the existing window.".into())
    }

    pub fn claim_frontend(
        &mut self,
        invocation: &mut Invocation,
        requests: OpenQueue,
    ) -> Result<Option<Owner>, String> {
        self.data = self.prepare_data()?;
        invocation.data = Some(self.data.clone());
        let Some(lock) =
            claim(&self.data).map_err(|_| "Couldn’t lock the Sheep data directory.")?
        else {
            return Ok(None);
        };
        #[cfg(windows)]
        return Ok(Some(Owner {
            _lock: lock,
            requests,
        }));
        #[cfg(unix)]
        Self::listen(lock, requests)
            .map(Some)
            .map_err(|e| format!("Couldn’t start single-instance forwarding: {e}"))
    }

    #[cfg(unix)]
    fn listen(mut lock: File, requests: OpenQueue) -> std::io::Result<Owner> {
        let directory = tempfile::Builder::new()
            .prefix("sheep-open-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")?;
        let path = directory.path().join("open");
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        let sender = requests.sender.clone();
        lock.set_len(0)?;
        lock.write_all(path.as_os_str().as_encoded_bytes())?;
        thread::Builder::new()
            .name("sheep-open".into())
            .spawn(move || serve(listener, sender))?;
        Ok(Owner {
            _lock: lock,
            directory,
            requests,
        })
    }

    #[cfg(unix)]
    pub fn forward(&self, request: &OpenRequest) -> Result<(), String> {
        let payload = serde_json::to_vec(request).map_err(|_| INVALID)?;
        if !request.valid() || payload.len() > OPEN_LIMIT {
            return Err(INVALID.into());
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut stream = loop {
            if let Some(stream) = self.open_peer() {
                break stream;
            }
            if Instant::now() >= deadline {
                return Err(FORWARD_FAILED.into());
            }
            thread::sleep(Duration::from_millis(25));
        };
        let timeout = Some(REPLY_TIMEOUT);
        let mut reply = [0; 2];
        stream
            .set_read_timeout(timeout)
            .and_then(|_| stream.set_write_timeout(timeout))
            .and_then(|_| stream.write_all(&payload))
            .and_then(|_| stream.shutdown(Shutdown::Write))
            .and_then(|_| stream.read_exact(&mut reply))
            .map_err(|_| FORWARD_FAILED)?;
        if reply == *b"OK" {
            Ok(())
        } else {
            Err(FORWARD_FAILED.into())
        }
    }

    #[cfg(unix)]
    pub(super) fn open_peer(&self) -> Option<UnixStream> {
        let mut location = String::new();
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.data.join(LOCK))
            .ok()?;
        let info = file.metadata().ok()?;
        if !info.is_file() || info.nlink() != 1 || info.uid() != unsafe { libc::geteuid() } {
            return None;
        }
        file.take(128).read_to_string(&mut location).ok()?;
        let socket = Path::new(&location);
        let parent = socket.parent()?;
        if socket.file_name()? != "open"
            || parent.parent()? != Path::new("/tmp")
            || !parent.file_name()?.to_str()?.starts_with("sheep-open-")
        {
            return None;
        }
        let dir = parent.symlink_metadata().ok()?;
        if !dir.is_dir()
            || dir.mode() & 0o077 != 0
            || dir.uid() != info.uid()
            || socket.is_symlink()
        {
            return None;
        }
        UnixStream::connect(socket).ok()
    }
}

fn claim(data: &Path) -> std::io::Result<Option<File>> {
    if ["prismlauncher.cfg", "multimc.cfg", "polymc.cfg"]
        .iter()
        .any(|name| data.join(name).exists())
        || data.join("instances").is_symlink()
    {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    #[cfg(windows)]
    let lock = {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(data.join(LOCK))?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        file
    };
    #[cfg(unix)]
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(data.join(LOCK))?;
    #[cfg(unix)]
    let meta = lock.metadata()?;
    #[cfg(unix)]
    if !meta.is_file() || meta.nlink() != 1 || meta.uid() != unsafe { libc::geteuid() } {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_writer_lock_is_released_after_close() {
        let data = tempfile::tempdir().unwrap();
        let first = claim(data.path()).unwrap().unwrap();
        assert!(claim(data.path()).unwrap().is_none());
        drop(first);
        assert!(claim(data.path()).unwrap().is_some());
    }

    #[test]
    fn information_flags_require_valid_option_syntax_and_prefer_version() {
        let parse = |args: &[&str]| Invocation::parse(args.iter().map(|s| s.to_string()).collect());
        for flag in ["--help", "--help-all", "-h", "-v", "--version"] {
            for invalid in ["--not-an-option", "--show-window=yes", "--version=1"] {
                assert!(parse(&[flag, invalid]).is_err());
                assert!(parse(&[invalid, flag]).is_err());
            }
            for incomplete in ["--dir", "--show", "--import", "--launch", "-s", "-a"] {
                assert!(parse(&[flag, incomplete]).is_err());
            }
            assert!(matches!(
                parse(&[flag, "--version"]),
                Ok(Command::Print(VERSION))
            ));
            assert!(matches!(parse(&["-v", flag]), Ok(Command::Print(VERSION))));
        }
        assert!(matches!(
            parse(&["-h", "--alive", "--", "--not-an-option"]),
            Ok(Command::Print(HELP))
        ));
        assert!(matches!(
            parse(&["--show", "--version", "--help"]),
            Ok(Command::Print(HELP))
        ));
    }

    #[test]
    fn terminal_information_never_opens_the_launcher() {
        for flag in ["--help", "-h", "--help-all", "-v", "--version"] {
            let Command::Print(output) = Invocation::parse(vec![flag.to_owned()]).unwrap() else {
                panic!("information option started Sheep")
            };
            if flag.contains('v') {
                assert_eq!(
                    output,
                    concat!("SheepLauncher ", env!("CARGO_PKG_VERSION"), "\n")
                );
            } else {
                for required in [
                    "--dir",
                    "--alive",
                    "--show-window",
                    "--show",
                    "--launch",
                    "--import",
                    "--offline",
                    "--server",
                    "--world",
                    "--profile",
                ] {
                    assert!(output.contains(required));
                }
            }
        }
    }

    #[test]
    fn editor_startup_and_visibility_requests_preserve_normal_launch_defaults() {
        let parse = |args: &[&str]| Invocation::parse(args.iter().map(|s| s.to_string()).collect());
        let Command::Run(invocation) = parse(&["--alive", "--show=Local instance"]).unwrap() else {
            panic!()
        };
        assert!(invocation.live_check);
        let wire = serde_json::to_vec(&invocation.request).unwrap();
        assert!(
            matches!(read_open(&wire), Some(OpenRequest::Show { id }) if id == "Local instance")
        );
        let Command::Run(invocation) = parse(&[
            "-l",
            "Sample",
            "--show-window",
            "-s",
            "localhost",
            "-w",
            "World",
        ])
        .unwrap() else {
            panic!()
        };
        assert!(!invocation.live_check);
        let wire = serde_json::to_vec(&invocation.request).unwrap();
        assert!(
            matches!(read_open(&wire), Some(OpenRequest::Launch { show_window: true, server: Some(server), world: None, .. }) if server == "localhost")
        );
        assert!(matches!(
            read_open(br#"{"command":"launch","id":"Sample"}"#),
            Some(OpenRequest::Launch {
                show_window: false,
                ..
            })
        ));
        for invalid in [
            &["--show"][..],
            &["--show", "../Sample"],
            &["--alive=no"],
            &["--show-window=no"],
            &["--show", "Sample", "-l", "Other"],
            &["--show", "Sample", "--show", "Other"],
            &[
                "--show",
                "Sample",
                "--import",
                "https://example.invalid/file.zip",
            ],
            &["--profile", "Guest", "--show", "Sample"],
        ] {
            assert!(parse(invalid).is_err());
        }
    }

    #[test]
    #[cfg(unix)]
    fn expired_and_disconnected_clients_cannot_open_stale_requests() {
        let queue = OpenQueue::new();
        for expired in [true, false] {
            let (reader, stream) = UnixStream::pair().unwrap();
            let deadline = if expired {
                Instant::now()
            } else {
                reader.shutdown(Shutdown::Write).unwrap();
                drop(reader);
                Instant::now() + REPLY_TIMEOUT
            };
            queue
                .sender
                .try_send(PendingOpen {
                    request: OpenRequest::Show { id: "Stale".into() },
                    reply: Some((stream, deadline)),
                })
                .unwrap();
            queue.push(OpenRequest::Activate);
            assert!(
                matches!(queue.pop(), Some(OpenRequest::Activate)),
                "expired={expired}"
            );
            assert!(queue.pop().is_none());
        }
    }

    #[test]
    #[cfg(unix)]
    fn startup_preserves_finder_events_and_can_activate_the_opening_window() {
        let queue = OpenQueue::new();
        queue.push(OpenRequest::Import {
            urls: vec!["modrinth://modpack/fixture".into()],
        });
        let (mut peer, stream) = UnixStream::pair().unwrap();
        queue
            .sender
            .try_send(PendingOpen {
                request: OpenRequest::Activate,
                reply: Some((stream, Instant::now() + REPLY_TIMEOUT)),
            })
            .unwrap();
        assert!(matches!(
            queue.pop_for_engine(OpenPolicy::Starting),
            Some(OpenRequest::Import { .. })
        ));
        assert!(matches!(
            queue.pop_for_engine(OpenPolicy::Starting),
            Some(OpenRequest::Activate)
        ));
        let mut reply = [0; 2];
        peer.read_exact(&mut reply).unwrap();
        assert_eq!(reply, *b"OK");
        assert!(queue.pop_for_engine(OpenPolicy::Ready).is_none());
    }

    #[test]
    #[cfg(unix)]
    fn failed_startup_drops_work_without_acknowledging_or_replaying_it() {
        let temp = tempfile::tempdir().unwrap();
        let config = Configuration {
            data: temp.path().to_owned(),
        };
        let lock = claim(&config.data).unwrap().unwrap();
        let owner = Configuration::listen(lock, OpenQueue::new()).unwrap();
        let queue = &owner.requests;
        for request in [
            OpenRequest::Show { id: "Seed".into() },
            OpenRequest::Shortcut(ShortcutLaunch {
                uuid: "1".repeat(32),
                show_window: false,
                profile: None,
                world: None,
                server: None,
            }),
            OpenRequest::Launch {
                id: "Seed".into(),
                show_window: false,
                profile: None,
                world: None,
                server: None,
                offline: None,
            },
            OpenRequest::Import {
                urls: vec!["modrinth://modpack/fixture".into()],
            },
        ] {
            for policy in [OpenPolicy::Starting, OpenPolicy::Failed] {
                thread::scope(|scope| {
                    let pending = scope.spawn(|| config.forward(&request));
                    queue.wait_for_request();
                    assert!(queue.pop_for_engine(policy).is_none());
                    assert!(pending.join().unwrap().is_err());
                });
            }
        }
        queue.push(OpenRequest::Show { id: "Seed".into() });
        queue.push(OpenRequest::Activate);
        assert!(matches!(
            queue.pop_for_engine(OpenPolicy::Failed),
            Some(OpenRequest::Activate)
        ));
        assert!(queue.pop_for_engine(OpenPolicy::Ready).is_none());
        thread::scope(|scope| {
            let pending = scope.spawn(|| config.forward(&OpenRequest::Show { id: "Seed".into() }));
            queue.wait_for_request();
            assert!(matches!(
                queue.pop_for_engine(OpenPolicy::Ready),
                Some(OpenRequest::Show { .. })
            ));
            pending.join().unwrap().unwrap();
        });
    }

    #[test]
    #[cfg(unix)]
    fn incomplete_sender_does_not_block_valid_requests_and_expires() {
        let temp = tempfile::tempdir().unwrap();
        let config = Configuration {
            data: temp.path().to_owned(),
        };
        let lock = claim(&config.data).unwrap().unwrap();
        let owner = Configuration::listen(lock, OpenQueue::new()).unwrap();
        let mut stalled = config.open_peer().unwrap();
        stalled.write_all(b"{").unwrap();
        thread::scope(|scope| {
            let pending = scope.spawn(|| config.forward(&OpenRequest::Activate));
            owner.requests.wait_for_request();
            assert!(!pending.is_finished());
            assert!(matches!(owner.requests.pop(), Some(OpenRequest::Activate)));
            pending.join().unwrap().unwrap();
        });
        stalled.write_all(b" ").unwrap();
        stalled
            .set_read_timeout(Some(PEER_TIMEOUT + Duration::from_secs(1)))
            .unwrap();
        assert_eq!(stalled.read(&mut [0]).unwrap(), 0);
        assert!(owner.requests.pop().is_none());
        thread::scope(|scope| {
            let pending = scope.spawn(|| config.forward(&OpenRequest::Activate));
            owner.requests.wait_for_request();
            owner.stop_accepting();
            assert!(pending.join().unwrap().is_err());
            assert!(owner.requests.pop().is_none());
        });
        assert!(owner.requests.receiver.is_closed());
    }
}

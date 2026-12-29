mod tunnel;

use super::{digest, folder};
use crate::{
    Engine, Reply,
    launch::dns,
    nbt::{self, Compound, Tag},
    proxy,
    settings::number,
};
use async_channel::{Receiver, Sender};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const STALE: &str = "The server list changed. Select the servers again.";
const BAD: &str = "Could not read servers.dat.";

fn server_id(server: &Tag, index: usize) -> Result<String, String> {
    Ok(format!("{index}:{}", digest(&nbt::encode(server)?)))
}

fn index(entries: &[Tag], id: &str) -> Result<usize, String> {
    let index = id
        .split_once(':')
        .and_then(|(i, _)| i.parse::<usize>().ok())
        .ok_or(STALE)?;
    if server_id(entries.get(index).ok_or(STALE)?, index)? != id {
        return Err(STALE.into());
    }
    Ok(index)
}

fn saved_icon(text: &str) -> Option<Vec<u8>> {
    if !text.contains(['\r', '\n']) && text.len().is_multiple_of(4) {
        return icon(text);
    }
    let mut encoded = text.replace(['\r', '\n'], "");
    if !encoded.contains('=') {
        match encoded.len() % 4 {
            2 => encoded.push_str("=="),
            3 => encoded.push('='),
            _ => (),
        }
    }
    icon(&encoded)
}

fn icon(text: &str) -> Option<Vec<u8>> {
    if text.len() > 32 * 1024 {
        return None;
    }
    let bytes = STANDARD.decode(text).ok()?;
    if bytes.len() > 24 * 1024
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.get(16..24)? != [0, 0, 0, 64, 0, 0, 0, 64]
    {
        return None;
    }
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
    (image.width() == 64 && image.height() == 64).then_some(bytes)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ServerPolicy {
    #[default]
    Ask,
    Always,
    Never,
}

pub struct SavedServer {
    pub id: String,
    pub name: String,
    pub address: String,
    pub policy: ServerPolicy,
    pub icon: Option<Vec<u8>>,
}

pub struct ServerList {
    pub directory: PathBuf,
    pub items: Vec<SavedServer>,
}

#[derive(Clone)]
pub enum ServerMove {
    Up,
    Down,
    To(String),
}

#[derive(Clone)]
pub enum ServerEdit {
    Save {
        id: Option<String>,
        name: String,
        address: String,
        policy: Option<ServerPolicy>,
    },
    Move {
        id: String,
        direction: ServerMove,
    },
    Remove(Vec<String>),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ServerStatus {
    pub online: bool,
    pub players: Option<u32>,
    pub maximum: Option<u32>,
    pub icon: Option<Vec<u8>>,
}

pub struct ServerStatusUpdate {
    pub server_id: String,
    pub status: ServerStatus,
}

fn listing(entries: &[Tag], game: &Path) -> Reply<ServerList> {
    let mut items = Vec::with_capacity(entries.len());
    for (index, server) in entries.iter().enumerate() {
        let fields = server.compound().ok_or(BAD)?;
        let get = |key: &str| fields.get(key).and_then(Tag::string).unwrap_or_default();
        let policy = match fields.get("acceptTextures") {
            Some(Tag::Byte(0)) => ServerPolicy::Never,
            Some(Tag::Byte(_)) => ServerPolicy::Always,
            _ => ServerPolicy::Ask,
        };
        items.push(SavedServer {
            id: server_id(server, index)?,
            name: get("name").into(),
            address: get("ip").into(),
            policy,
            icon: if index < 64 {
                saved_icon(get("icon"))
            } else {
                None
            },
        });
    }
    Ok(ServerList {
        directory: game.to_owned(),
        items,
    })
}

fn valid_field(field: &str) -> Reply<&str> {
    let field = field.trim();
    if field.is_empty() || field.encode_utf16().count() > 255 || field.chars().any(char::is_control)
    {
        return Err("Enter a server name and address.".into());
    }
    Ok(field)
}

fn edit_entries(entries: &mut Vec<Tag>, edit: ServerEdit) -> Reply<bool> {
    match edit {
        ServerEdit::Save {
            id,
            name,
            address,
            policy,
        } => {
            let name = valid_field(&name)?;
            let address = valid_field(&address)?;
            if address.chars().any(char::is_whitespace) {
                return Err("Enter a server name and address.".into());
            }
            let pos = if let Some(id) = id {
                index(entries, &id)?
            } else {
                entries.push(Tag::Compound(Compound::new()));
                entries.len() - 1
            };
            let Tag::Compound(fields) = &mut entries[pos] else {
                return Err(BAD.into());
            };
            fields.insert("name".into(), Tag::String(name.into()));
            fields.insert("ip".into(), Tag::String(address.into()));
            match policy {
                Some(ServerPolicy::Ask) => {
                    fields.remove("acceptTextures");
                }
                Some(value) => {
                    fields.insert(
                        "acceptTextures".into(),
                        Tag::Byte(u8::from(value == ServerPolicy::Always)),
                    );
                }
                None => {}
            }
        }
        ServerEdit::Move { id, direction } => {
            let from = index(entries, &id)?;
            let to = match direction {
                ServerMove::Up => from.saturating_sub(1),
                ServerMove::Down => (from + 1).min(entries.len() - 1),
                ServerMove::To(target) => index(entries, &target)?,
            };
            if from == to {
                return Ok(false);
            }
            let entry = entries.remove(from);
            entries.insert(to, entry);
        }
        ServerEdit::Remove(ids) => {
            let invalid = "Choose the servers to remove.";
            if !(1..=64).contains(&ids.len()) {
                return Err(invalid.into());
            }
            let mut positions = ids
                .iter()
                .map(|id| index(entries, id))
                .collect::<Reply<Vec<_>>>()?;
            positions.sort_unstable();
            if positions.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err(invalid.into());
            }
            for pos in positions.into_iter().rev() {
                entries.remove(pos);
            }
        }
    }
    Ok(true)
}

impl Engine {
    fn server_directory(&self, create: bool) -> Reply<PathBuf> {
        let instance = self.instance(self.editor_id()?)?;
        let game = crate::library::safe_game(&instance)?;
        folder(
            &instance,
            Path::new(game.file_name().ok_or("Invalid content folder.")?),
            create,
        )
    }

    pub fn list_servers(&self, (): ()) -> Reply<ServerList> {
        let game = self.server_directory(false)?;
        if game
            .symlink_metadata()
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            return listing(&[], &game);
        }
        server_file(&game, None)
    }

    pub fn update_servers(&self, edit: ServerEdit) -> Reply<ServerList> {
        let _guard = self.library_mutation()?;
        let _lock = self.locked_instance(self.editor_id()?)?;
        let game = self.server_directory(matches!(edit, ServerEdit::Save { id: None, .. }))?;
        let updated = server_file(&game, Some(edit))?;
        self.changed();
        Ok(updated)
    }
}

fn server_file(game: &Path, edit: Option<ServerEdit>) -> Reply<ServerList> {
    let path = game.join("servers.dat");
    let save = nbt::Save::read(&path).map_err(|_| BAD)?;
    let mut root = if let Some(bytes) = save.bytes() {
        nbt::decode_selected(bytes, |depth, name, kind| {
            (depth, name, kind) == (0, "servers", 9)
        })
        .map_err(|_| BAD)?
    } else {
        Compound::new()
    };
    let entry = root
        .entry("servers".into())
        .or_insert_with(|| Tag::List(10, Vec::new()));
    let Tag::List(kind, entries) = entry else {
        return Err("servers.dat does not contain a valid server list.".into());
    };
    if !entries.is_empty() && *kind != 10 {
        return Err("servers.dat does not contain a valid server list.".into());
    }
    *kind = 10;
    let changed = match edit {
        Some(edit) => edit_entries(entries, edit)?,
        None => false,
    };
    let list = listing(entries, game)?;
    if changed {
        let failure = "Could not save servers.dat.";
        let bytes = nbt::encode(&Tag::Compound(root)).map_err(|_| failure)?;
        save.replace(&path, &bytes, STALE, failure)?;
    }
    Ok(list)
}

fn target(address: &str) -> Option<(&str, u16)> {
    let (host, port) =
        if let Some((host, tail)) = address.strip_prefix('[').and_then(|s| s.split_once(']')) {
            (host, tail.strip_prefix(':').unwrap_or_default())
        } else if address.matches(':').count() == 1 {
            address.split_once(':')?
        } else {
            (address, "")
        };
    let port = port.parse().unwrap_or(25565);
    (!host.is_empty()
        && host.len() <= 255
        && !host.chars().any(|c| c.is_whitespace() || c.is_control())
        && port != 0)
        .then_some((host, port))
}

fn put_varint(out: &mut Vec<u8>, mut n: usize) {
    while n >= 128 {
        out.push((n as u8 & 127) | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

fn read_varint(input: &mut impl Read) -> Option<usize> {
    let mut value = 0;
    for shift in (0..=28).step_by(7) {
        let mut byte = [0; 1];
        input.read_exact(&mut byte).ok()?;
        value |= usize::from(byte[0] & 127) << shift;
        if byte[0] & 128 == 0 {
            return Some(value);
        }
    }
    None
}

fn status_request(
    host: &str,
    port: u16,
    resolve: impl FnOnce(&str) -> Result<Option<(String, u16)>, String>,
) -> Option<(String, u16, Vec<u8>)> {
    let resolved = match dns::srv_name(host) {
        Some(name) => resolve(&name).ok()?,
        None => None,
    };
    let (endpoint, port) = resolved.unwrap_or_else(|| (host.to_owned(), port));
    let mut handshake = vec![0];
    put_varint(&mut handshake, 763);
    put_varint(&mut handshake, host.len());
    handshake.extend_from_slice(host.as_bytes());
    handshake.extend(port.to_be_bytes());
    handshake.push(1);
    let mut request = Vec::new();
    put_varint(&mut request, handshake.len());
    request.extend(handshake);
    request.extend([1, 0]);
    Some((endpoint, port, request))
}

const POLL: Duration = Duration::from_millis(100);

#[derive(Clone)]
struct Deadline {
    end: Instant,
    cancel: Arc<AtomicBool>,
    sender: Sender<ServerStatusUpdate>,
}

impl Deadline {
    fn remaining(&self) -> Option<Duration> {
        if self.cancel.load(Ordering::Acquire) || self.sender.is_closed() {
            return None;
        }
        self.end
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
    }

    fn retry<T>(&self, mut operation: impl FnMut() -> io::Result<T>) -> io::Result<T> {
        loop {
            self.remaining().ok_or(io::ErrorKind::TimedOut)?;
            match operation() {
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) =>
                {
                    continue;
                }
                result => return result,
            }
        }
    }

    fn wait<T>(&self, receiver: &mpsc::Receiver<T>) -> Option<T> {
        loop {
            match receiver.recv_timeout(self.remaining()?.min(POLL)) {
                Ok(value) => return Some(value),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

struct StatusStream<'a, R> {
    stream: R,
    deadline: &'a Deadline,
}

impl<R: Read> Read for StatusStream<'_, R> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.deadline.retry(|| self.stream.read(bytes))
    }
}

impl<W: Write> Write for StatusStream<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.deadline.retry(|| self.stream.write(bytes))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.deadline.retry(|| self.stream.flush())
    }
}

fn connect(
    targets: impl Iterator<Item = SocketAddr>,
    settings: &proxy::Settings,
    deadline: &Deadline,
    mut dial: impl FnMut(SocketAddr) -> Option<TcpStream>,
) -> Option<TcpStream> {
    for target in targets.take(4) {
        deadline.remaining()?;
        let proxy = settings.for_target(target).ok()?;
        let stream = if let Some(proxy) = &proxy {
            let address = format!("{}:{}", proxy.host(), proxy.port());
            address
                .to_socket_addrs()
                .ok()?
                .take(4)
                .find_map(&mut dial)?
        } else if let Some(stream) = dial(target) {
            stream
        } else {
            continue;
        };
        stream.set_read_timeout(Some(POLL)).ok()?;
        stream.set_write_timeout(Some(POLL)).ok()?;
        if let Some(proxy) = proxy {
            tunnel::open(
                &mut StatusStream {
                    stream: &stream,
                    deadline,
                },
                &proxy,
                target,
            )?;
        }
        return Some(stream);
    }
    None
}

fn ping(
    host: String,
    port: u16,
    request: &[u8],
    settings: &proxy::Settings,
    deadline: &Deadline,
) -> Option<ServerStatus> {
    let (send, receive) = mpsc::channel();
    deadline.remaining()?;
    let limit = deadline.clone();
    let settings = settings.clone();
    std::thread::Builder::new()
        .name("sheep-server-connect".into())
        .spawn(move || {
            let stream = (host.as_str(), port)
                .to_socket_addrs()
                .ok()
                .and_then(|targets| {
                    connect(targets, &settings, &limit, |addr| {
                        TcpStream::connect_timeout(&addr, limit.remaining()?).ok()
                    })
                });
            let _ = send.send(stream);
        })
        .ok()?;
    let stream = deadline.wait(&receive)??;
    let mut stream = StatusStream { stream, deadline };
    stream.write_all(request).ok()?;
    let status = parse_status(&mut stream)?;
    deadline.remaining()?;
    Some(status)
}

fn parse_status(stream: &mut impl Read) -> Option<ServerStatus> {
    let length = read_varint(stream)?;
    if length > 1024 * 1024 {
        return None;
    }
    let mut packet = vec![0; length];
    stream.read_exact(&mut packet).ok()?;
    let mut input = packet.as_slice();
    if read_varint(&mut input)? != 0 || read_varint(&mut input)? != input.len() {
        return None;
    }
    let response: Value = serde_json::from_slice(input).ok()?;
    if !response.is_object() {
        return None;
    }
    let count = |key: &str| {
        response["players"][key]
            .as_u64()
            .filter(|n| *n <= i32::MAX as u64)
            .map(|n| n as u32)
    };
    Some(ServerStatus {
        online: true,
        players: count("online"),
        maximum: count("max"),
        icon: response["favicon"]
            .as_str()
            .and_then(|s| s.strip_prefix("data:image/png;base64,"))
            .and_then(icon),
    })
}

fn check_servers(
    sender: Sender<ServerStatusUpdate>,
    cancel: Arc<AtomicBool>,
    items: Vec<SavedServer>,
    concurrency: usize,
    settings: proxy::Settings,
) {
    let queue = std::sync::Mutex::new(items.into_iter());
    std::thread::scope(|scope| {
        for _ in 0..concurrency {
            scope.spawn(|| {
                while !cancel.load(Ordering::Acquire) && !sender.is_closed() {
                    let Some(item) = queue.lock().unwrap().next() else {
                        break;
                    };
                    let Some((host, port)) = target(&item.address) else {
                        continue;
                    };
                    let deadline = Deadline {
                        end: Instant::now() + Duration::from_secs(5),
                        cancel: cancel.clone(),
                        sender: sender.clone(),
                    };
                    let status = status_request(host, port, |name| {
                        dns::resolve_srv(name, &cancel, || deadline.remaining().is_none())
                    })
                    .and_then(|(endpoint, port, request)| {
                        ping(endpoint, port, &request, &settings, &deadline)
                    })
                    .unwrap_or_default();
                    if !cancel.load(Ordering::Acquire) {
                        let _ = sender.try_send(ServerStatusUpdate {
                            server_id: item.id,
                            status,
                        });
                    }
                }
            });
        }
    });
}

impl Engine {
    pub fn server_status(&self, (): ()) -> Reply<Receiver<ServerStatusUpdate>> {
        let id = self.editor_id()?.to_owned();
        let items = self.list_servers(())?.items;
        let config = self.effective_global()?;
        let concurrency = number(&config, "NumberOfConcurrentTasks").clamp(1, 8) as usize;
        let settings = proxy::Settings::from_config(&config);
        let cancel = Arc::new(AtomicBool::new(false));
        let mut pings = self.content.pings.lock().unwrap();
        if let Some(previous) = pings.insert(id.clone(), cancel.clone()) {
            previous.store(true, Ordering::Release);
        }
        drop(pings);
        let (send, receive) = async_channel::unbounded();
        let engine = self.clone();
        blocking::unblock(move || {
            check_servers(send, cancel.clone(), items, concurrency, settings);
            let mut pings = engine.content.pings.lock().unwrap();
            if pings
                .get(&id)
                .is_some_and(|task| Arc::ptr_eq(task, &cancel))
            {
                pings.remove(&id);
            }
        })
        .detach();
        Ok(receive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_icons_accept_wrapped_base64_without_relaxing_live_icons() {
        let png = |width| {
            let mut data = io::Cursor::new(Vec::new());
            image::RgbaImage::new(width, 64)
                .write_to(&mut data, image::ImageFormat::Png)
                .unwrap();
            data.into_inner()
        };
        let data = png(64);
        let encoded = STANDARD.encode(&data);
        assert!(encoded.ends_with('='));
        let wrapped = format!("{}\r\n{}\n", &encoded[..76], &encoded[76..]);
        let saved = |text: &str| {
            let server = Tag::Compound(Compound::from([("icon".into(), Tag::String(text.into()))]));
            listing(&[server], Path::new("."))
                .unwrap()
                .items
                .remove(0)
                .icon
        };
        assert_eq!(saved(&wrapped), Some(data.clone()));
        assert_eq!(saved(encoded.trim_end_matches('=')), Some(data.clone()));
        assert_eq!(saved(&encoded), Some(data));
        assert_eq!(icon(&wrapped), None);
        assert_eq!(saved(&format!("{wrapped}!")), None);
        assert_eq!(saved(&STANDARD.encode(png(32))), None);
        assert_eq!(saved(&STANDARD.encode([0; 24 * 1024 + 1])), None);
    }

    #[test]
    fn stalled_status_waits_obey_cancellation_and_the_total_deadline() {
        let (sender, _receiver) = async_channel::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let deadline = Deadline {
            end: Instant::now() + Duration::from_secs(5),
            cancel: cancel.clone(),
            sender: sender.clone(),
        };
        let (_blocked, receiver) = mpsc::channel::<()>();
        let expired = Deadline {
            end: Instant::now(),
            ..deadline.clone()
        };
        assert!(expired.wait(&receiver).is_none());
        let mut read = StatusStream {
            stream: &b"\x04\0\x02{}"[..],
            deadline: &expired,
        };
        assert!(parse_status(&mut read).is_none());

        struct Stalled<'a>(&'a AtomicBool);
        impl Read for Stalled<'_> {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                self.0.store(true, Ordering::Release);
                Err(io::ErrorKind::WouldBlock.into())
            }
        }
        let mut read = StatusStream {
            stream: Stalled(&cancel),
            deadline: &deadline,
        };
        assert!(parse_status(&mut read).is_none());
        assert!(deadline.wait(&receiver).is_none());
        cancel.store(false, Ordering::Release);
        let short = Deadline {
            end: Instant::now() + Duration::from_millis(10),
            ..deadline.clone()
        };
        let start = Instant::now();
        assert!(short.wait(&receiver).is_none());
        assert!(start.elapsed() < Duration::from_secs(1));
        sender.close();
        assert!(deadline.wait(&receiver).is_none());
    }

    #[test]
    fn proxy_refusal_never_retries_another_target_or_dials_directly() {
        let (sender, _receiver) = async_channel::unbounded();
        let deadline = Deadline {
            end: Instant::now() + Duration::from_secs(5),
            cancel: Arc::new(AtomicBool::new(false)),
            sender,
        };
        let settings = proxy::Settings::from_config(&crate::Config::from([
            ("ProxyType".into(), "HTTP".into()),
            ("ProxyAddr".into(), "::1".into()),
            ("ProxyPort".into(), "8080".into()),
        ]));
        let targets = ["192.0.2.1:25565", "127.0.0.1:25565"].map(|s| s.parse().unwrap());
        let mut attempts = Vec::new();
        let stream = connect(targets.into_iter(), &settings, &deadline, |addr| {
            attempts.push(addr);
            None
        });
        assert!(stream.is_none());
        assert_eq!(attempts, ["[::1]:8080".parse::<SocketAddr>().unwrap()]);
    }

    #[test]
    fn stalled_proxy_handshake_obeys_deadline_and_cancellation() {
        for cancel in [false, true] {
            let (sender, _receiver) = async_channel::unbounded();
            let deadline = Deadline {
                end: Instant::now()
                    + if cancel {
                        Duration::from_secs(5)
                    } else {
                        Duration::from_millis(300)
                    },
                cancel: Arc::new(AtomicBool::new(false)),
                sender,
            };
            let flag = deadline.cancel.clone();
            let (port, worker) = crate::proxy::tests::listener(move |mut stream| {
                let mut greeting = [0; 3];
                stream.read_exact(&mut greeting).unwrap();
                assert_eq!(greeting, [5, 1, 0]);
                if cancel {
                    flag.store(true, Ordering::Release);
                }
                assert_eq!(stream.read(&mut greeting).unwrap(), 0);
            });
            let settings = proxy::Settings::from_config(&crate::Config::from([
                ("ProxyType".into(), "SOCKS5".into()),
                ("ProxyAddr".into(), "::1".into()),
                ("ProxyPort".into(), port.to_string()),
            ]));
            let start = Instant::now();
            assert!(ping("192.0.2.1".into(), 25565, b"status", &settings, &deadline).is_none());
            assert!(start.elapsed() < Duration::from_secs(2));
            worker.join().unwrap();
        }
    }

    #[test]
    fn status_resolves_explicit_port_but_sends_original_domain() {
        let (endpoint, port, request) = status_request("Example.invalid", 25566, |name| {
            assert_eq!(name, "_minecraft._tcp.example.invalid");
            Ok(Some(("127.0.0.1".into(), 25568)))
        })
        .unwrap();
        assert_eq!(endpoint, "127.0.0.1");
        assert_eq!(port, 25568);
        assert_eq!(
            request,
            b"\x16\0\xfb\x05\x0fExample.invalid\x63\xe0\x01\x01\0"
        );

        let (endpoint, port, request) =
            status_request("Example.invalid", 25566, |_| Ok(None)).unwrap();
        assert_eq!(endpoint, "Example.invalid");
        assert_eq!(port, 25566);
        assert_eq!(
            request,
            b"\x16\0\xfb\x05\x0fExample.invalid\x63\xde\x01\x01\0"
        );
        assert!(status_request("Example.invalid", 25566, |_| Err("Aborted".into())).is_none());
        let (endpoint, port, _) = status_request("127.0.0.1", 25566, |_| panic!()).unwrap();
        assert_eq!(endpoint, "127.0.0.1");
        assert_eq!(port, 25566);
    }

    #[test]
    fn status_parser_bounds_payloads_and_validates_players() {
        let status = br#"{"players":{"online":3,"max":8}}"#;
        let mut packet = vec![(status.len() + 2) as u8, 0, status.len() as u8];
        packet.extend(status);
        assert_eq!(
            parse_status(&mut packet.as_slice()).unwrap(),
            ServerStatus {
                online: true,
                players: Some(3),
                maximum: Some(8),
                icon: None
            }
        );
        for invalid in [
            &[3, 0, 1, b'{'][..],
            &[0xff, 0xff, 0xff, 0xff, 0xff],
            &[1, 0],
            &[0x80, 0x80, 0x80, 0x01],
        ] {
            assert!(parse_status(&mut &*invalid).is_none());
        }
    }
}

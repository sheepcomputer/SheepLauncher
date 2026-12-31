use super::*;
use std::ffi::CString;

struct Record {
    priority: u16,
    weight: u16,
    host: String,
    port: u16,
}

#[cfg(any(unix, test))]
fn number(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

#[cfg(any(unix, test))]
fn name(bytes: &[u8], mut pos: usize) -> Option<(String, usize)> {
    let mut end = None;
    let mut labels = Vec::new();
    let mut length = 0;
    for _ in 0..128 {
        let size = *bytes.get(pos)?;
        pos += 1;
        if size == 0 {
            return Some((labels.join("."), end.unwrap_or(pos)));
        }
        if size & 0xc0 == 0xc0 {
            let pointer = usize::from(u16::from_be_bytes([size & 63, *bytes.get(pos)?]));
            if pointer >= pos - 1 {
                return None;
            }
            end.get_or_insert(pos + 1);
            pos = pointer;
            continue;
        }
        if size > 63 {
            return None;
        }
        let label = std::str::from_utf8(bytes.get(pos..pos + usize::from(size))?).ok()?;
        if !label
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return None;
        }
        labels.push(label);
        pos += usize::from(size);
        length += usize::from(size) + 1;
        if length > 254 {
            return None;
        }
    }
    None
}

#[cfg(any(unix, test))]
fn record(bytes: &[u8], offset: usize, end: usize) -> Option<Record> {
    let (host, next) = name(bytes, offset + 6)?;
    let port = number(bytes, offset + 4)?;
    if next != end || host.is_empty() || port == 0 {
        return None;
    }
    Some(Record {
        priority: number(bytes, offset)?,
        weight: number(bytes, offset + 2)?,
        host,
        port,
    })
}

fn select(records: Vec<Record>) -> Option<Record> {
    let priority = records.iter().map(|r| r.priority).min()?;
    let mut candidates = records
        .into_iter()
        .filter(|r| r.priority == priority)
        .collect::<Vec<_>>();
    let total = candidates.iter().map(|r| u64::from(r.weight)).sum::<u64>();
    if total == 0 {
        let index = rand::random::<u64>() as usize % candidates.len();
        return Some(candidates.swap_remove(index));
    }
    let mut draw = rand::random::<u64>() % total;
    candidates.into_iter().find(|r| {
        if draw < u64::from(r.weight) {
            return true;
        }
        draw -= u64::from(r.weight);
        false
    })
}

#[cfg(any(target_os = "linux", test))]
fn packet(bytes: &[u8]) -> Option<Vec<Record>> {
    if number(bytes, 2)? & 0x820f != 0x8000 {
        return None;
    }
    let mut pos = 12;
    for _ in 0..number(bytes, 4)? {
        pos = name(bytes, pos)?.1 + 4;
    }
    let mut records = Vec::new();
    for _ in 0..number(bytes, 6)? {
        pos = name(bytes, pos)?.1;
        let kind = number(bytes, pos)?;
        let class = number(bytes, pos + 2)?;
        let end = pos + 10 + usize::from(number(bytes, pos + 8)?);
        if end > bytes.len() {
            return None;
        }
        if kind == 33
            && class == 1
            && let Some(item) = record(bytes, pos + 10, end)
        {
            records.push(item);
        }
        pos = end;
    }
    Some(records)
}

#[cfg(target_os = "linux")]
fn lookup(domain: &CString, _cancelled: &AtomicBool) -> Option<Vec<Record>> {
    #[link(name = "resolv")]
    unsafe extern "C" {
        fn res_query(
            name: *const libc::c_char,
            class: i32,
            kind: i32,
            answer: *mut u8,
            len: i32,
        ) -> i32;
    }
    let mut response = vec![0u8; 65535];
    let count = unsafe {
        res_query(
            domain.as_ptr(),
            1,
            33,
            response.as_mut_ptr(),
            response.len() as i32,
        )
    };
    packet(response.get(..usize::try_from(count).ok()?)?)
}

#[cfg(target_os = "macos")]
fn lookup(domain: &CString, cancelled: &AtomicBool) -> Option<Vec<Record>> {
    use libc::{c_char, c_void};
    type Service = *mut c_void;
    type Callback = unsafe extern "C" fn(
        Service,
        u32,
        u32,
        i32,
        *const c_char,
        u16,
        u16,
        u16,
        *const c_void,
        u32,
        *mut c_void,
    );
    unsafe extern "C" {
        fn DNSServiceQueryRecord(
            service: *mut Service,
            flags: u32,
            index: u32,
            name: *const c_char,
            kind: u16,
            class: u16,
            callback: Callback,
            context: *mut c_void,
        ) -> i32;
        fn DNSServiceRefSockFD(service: Service) -> i32;
        fn DNSServiceProcessResult(service: Service) -> i32;
        fn DNSServiceRefDeallocate(service: Service);
    }
    #[derive(Default)]
    struct Answer {
        done: bool,
        records: Vec<Record>,
    }
    unsafe extern "C" fn receive(
        _: Service,
        flags: u32,
        _: u32,
        error: i32,
        _: *const c_char,
        kind: u16,
        class: u16,
        count: u16,
        data: *const c_void,
        _: u32,
        context: *mut c_void,
    ) {
        let result = unsafe { &mut *context.cast::<Answer>() };
        result.done = error != 0 || flags & 1 == 0;
        if error == 0 && flags & 2 != 0 && kind == 33 && class == 1 && !data.is_null() {
            let bytes =
                unsafe { std::slice::from_raw_parts(data.cast::<u8>(), usize::from(count)) };
            if let Some(item) = record(bytes, 0, bytes.len()) {
                result.records.push(item);
            }
        }
    }
    let mut answer = Answer::default();
    let mut service = std::ptr::null_mut();
    let status = unsafe {
        DNSServiceQueryRecord(
            &mut service,
            0,
            0,
            domain.as_ptr(),
            33,
            1,
            receive,
            std::ptr::from_mut(&mut answer).cast(),
        )
    };
    if status != 0 || service.is_null() {
        return None;
    }
    let mut fd = libc::pollfd {
        fd: unsafe { DNSServiceRefSockFD(service) },
        events: libc::POLLIN,
        revents: 0,
    };
    let start = Instant::now();
    while !answer.done
        && !cancelled.load(Ordering::Acquire)
        && start.elapsed() < Duration::from_secs(4)
    {
        let status = unsafe { libc::poll(&mut fd, 1, 100) };
        if status < 0
            || (status > 0
                && (fd.revents & libc::POLLIN == 0
                    || unsafe { DNSServiceProcessResult(service) } != 0))
        {
            break;
        }
    }
    unsafe { DNSServiceRefDeallocate(service) };
    Some(answer.records)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn lookup(_: &CString, _: &AtomicBool) -> Option<Vec<Record>> {
    None
}

pub(crate) fn srv_name(host: &str) -> Option<String> {
    let url::Host::Domain(host) = url::Host::parse(host).ok()? else {
        return None;
    };
    if host.is_empty() {
        return None;
    }
    Some(format!("_minecraft._tcp.{host}"))
}

pub(crate) fn resolve_srv(
    name: &str,
    cancel: &Arc<AtomicBool>,
    cancelled: impl Fn() -> bool,
) -> Result<Option<(String, u16)>, String> {
    if cancelled() {
        return Err("Aborted".into());
    }
    let Ok(domain) = CString::new(name) else {
        return Ok(None);
    };
    let (sender, receiver) = mpsc::channel();
    let cancel = cancel.clone();
    let _ = std::thread::Builder::new()
        .name("sheep-dns".into())
        .spawn(move || {
            let _ = sender.send(lookup(&domain, &cancel).and_then(select));
        });
    let start = Instant::now();
    loop {
        let result = receiver.recv_timeout(Duration::from_millis(100));
        if cancelled() {
            return Err("Aborted".into());
        }
        match result {
            Ok(value) => return Ok(value.map(|record| (record.host, record.port))),
            Err(mpsc::RecvTimeoutError::Timeout) if start.elapsed() < Duration::from_secs(4) => {}
            Err(_) => return Ok(None),
        }
    }
}

impl Job {
    pub(super) fn resolve_server(&mut self) -> Result<(), String> {
        let Some(QuickPlay::Server(address)) = &self.params.quick_play else {
            return Ok(());
        };
        let (host, port) = super::script::target(address);
        if port != 25565 || host.eq_ignore_ascii_case("localhost") {
            return Ok(());
        }
        let Some(name) = srv_name(host) else {
            return Ok(());
        };
        let resolved = resolve_srv(&name, &self.session.cancel, || self.cancelled())?;
        if let Some((host, port)) = resolved {
            self.log(
                "LAUNCHER",
                &format!("Resolved server address {name} to {host} with port {port}"),
            );
            self.params.quick_play = Some(QuickPlay::Server(format!("{host}:{port}")));
        } else {
            self.log("LAUNCHER", &format!("Failed to resolve server address (this is NOT an error!) {name}: No SRV record was returned."));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_names_skip_literals_and_cancel_before_lookup() {
        for host in ["127.0.0.1", "::1", "[::1]", ""] {
            assert!(srv_name(host).is_none());
        }
        let name = srv_name("Example.invalid").unwrap();
        assert_eq!(name, "_minecraft._tcp.example.invalid");
        let cancel = Arc::new(AtomicBool::new(true));
        assert!(resolve_srv(&name, &cancel, || cancel.load(Ordering::Acquire)).is_err());
    }

    #[test]
    fn service_records_prefer_lowest_priority_and_weighted_target() {
        let records = [
            b"\0\x02\0\xff\x63\xdd\x05other\0".as_slice(),
            b"\0\x01\0\0\x63\xde\x04zero\0",
            b"\0\x01\0\x01\x63\xe0\x04play\0",
        ];
        let records = records
            .into_iter()
            .map(|bytes| record(bytes, 0, bytes.len()).unwrap())
            .collect();
        let selected = select(records).unwrap();
        assert_eq!((selected.host.as_str(), selected.port), ("play", 25568));
        assert!(select(Vec::new()).is_none());
    }

    #[test]
    fn service_records_resolve_compressed_targets_and_ignore_malformed_data() {
        let mut packet_bytes = vec![0, 1, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0];
        packet_bytes.extend_from_slice(b"\x07example\x03org\0\0\x21\0\x01");
        packet_bytes.extend_from_slice(b"\xc0\x0c\0\x21\0\x01\0\0\0\x3c\0\x0d");
        packet_bytes.extend_from_slice(b"\0\x01\0\x05\x63\xe0\x04play\xc0\x0c");
        let records = packet(&packet_bytes).unwrap();
        assert_eq!(records.len(), 1);
        let resolved = select(records).unwrap();
        assert_eq!(resolved.host, "play.example.org");
        assert_eq!(resolved.port, 25568);
        assert_eq!(resolved.priority, 1);
        assert_eq!(resolved.weight, 5);
        assert!(packet(&packet_bytes[..packet_bytes.len() - 1]).is_none());
        assert!(name(b"\xc0\0", 0).is_none());
        assert!(record(b"\0\0\0\0\0\x01\0", 0, 7).is_none());
        assert_eq!(super::super::script::target("[::1]:25565"), ("::1", 25565));
    }
}

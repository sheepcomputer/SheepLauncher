use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    io::{Read, Write},
    net::{IpAddr, SocketAddr},
};
use ureq::{Proxy, ProxyProtocol};

pub(super) fn open(
    stream: &mut (impl Read + Write),
    proxy: &Proxy,
    target: SocketAddr,
) -> Option<()> {
    match proxy.protocol() {
        ProxyProtocol::Http => http(stream, proxy, target),
        ProxyProtocol::Socks5h | ProxyProtocol::Socks5 => socks5(stream, proxy, target),
        _ => None,
    }
}

fn http(stream: &mut (impl Read + Write), proxy: &Proxy, target: SocketAddr) -> Option<()> {
    write!(stream, "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n").ok()?;
    if let Some(user) = proxy.username() {
        let password = proxy.password().unwrap_or_default();
        let credentials = STANDARD.encode(format!("{user}:{password}"));
        write!(stream, "Proxy-Authorization: Basic {credentials}\r\n").ok()?;
    }
    stream.write_all(b"\r\n").ok()?;
    let mut header = Vec::new();
    for _ in 0..8192 {
        let mut byte = [0];
        stream.read_exact(&mut byte).ok()?;
        header.push(byte[0]);
        if header.ends_with(b"\r\n\r\n") {
            let line = header.split(|&byte| byte == b'\r').next()?;
            return (line.starts_with(b"HTTP/1.1 200 ") || line.starts_with(b"HTTP/1.0 200 "))
                .then_some(());
        }
    }
    None
}

fn socks5(stream: &mut (impl Read + Write), proxy: &Proxy, target: SocketAddr) -> Option<()> {
    let user = proxy.username();
    let greeting = if user.is_some() {
        &b"\x05\x02\x02\x00"[..]
    } else {
        &b"\x05\x01\x00"[..]
    };
    stream.write_all(greeting).ok()?;
    let mut method = [0; 2];
    stream.read_exact(&mut method).ok()?;
    match method {
        [5, 0] => {}
        [5, 2] => {
            let user = user?;
            let password = proxy.password().unwrap_or_default();
            let mut auth = vec![1, u8::try_from(user.len()).ok()?];
            auth.extend_from_slice(user.as_bytes());
            auth.push(u8::try_from(password.len()).ok()?);
            auth.extend_from_slice(password.as_bytes());
            stream.write_all(&auth).ok()?;
            stream.read_exact(&mut method).ok()?;
            if method != [1, 0] {
                return None;
            }
        }
        _ => return None,
    }
    let mut request = vec![5, 1, 0];
    match target.ip() {
        IpAddr::V4(ip) => {
            request.push(1);
            request.extend(ip.octets());
        }
        IpAddr::V6(ip) => {
            request.push(4);
            request.extend(ip.octets());
        }
    }
    request.extend(target.port().to_be_bytes());
    stream.write_all(&request).ok()?;
    let mut reply = [0; 4];
    stream.read_exact(&mut reply).ok()?;
    let len = match reply {
        [5, 0, 0, 1] => 4,
        [5, 0, 0, 4] => 16,
        [5, 0, 0, 3] => {
            let mut length = [0];
            stream.read_exact(&mut length).ok()?;
            usize::from(length[0])
        }
        _ => return None,
    };
    let mut bound = [0; 257];
    stream.read_exact(&mut bound[..len + 2]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn rejected_and_oversized_http_responses_stop_before_status() {
        let proxy = Proxy::builder(ProxyProtocol::Http).build().unwrap();
        let target = "[2001:db8::1]:25565".parse().unwrap();
        for response in [
            b"HTTP/1.1 407 Proxy Authentication Required\r\n\r\n".to_vec(),
            b"HTTP/1.1 2000 Invalid\r\n\r\n".to_vec(),
            [
                b"HTTP/1.1 200 OK\r\nX: ".as_slice(),
                &vec![b'x'; 8192],
                b"\r\n\r\n",
            ]
            .concat(),
        ] {
            let mut stream = io_pair(response);
            assert!(open(&mut stream, &proxy, target).is_none());
            assert_eq!(
                stream.1,
                b"CONNECT [2001:db8::1]:25565 HTTP/1.1\r\nHost: [2001:db8::1]:25565\r\n\r\n"
            );
            assert!(stream.0.position() <= 8192);
        }
    }

    #[test]
    fn socks5_rejects_bad_authentication_and_encodes_numeric_ipv6() {
        let proxy = Proxy::builder(ProxyProtocol::Socks5h)
            .username("user")
            .password("pass")
            .build()
            .unwrap();
        let target = "[2001:db8::1]:25565".parse().unwrap();
        let mut stream = io_pair(vec![5, 2, 1, 1]);
        assert!(open(&mut stream, &proxy, target).is_none());
        assert_eq!(stream.1, b"\x05\x02\x02\0\x01\x04user\x04pass");
        let mut stream = io_pair(vec![5, 0, 5, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert!(open(&mut stream, &proxy, target).is_some());
        assert_eq!(
            stream.1,
            b"\x05\x02\x02\0\x05\x01\0\x04\x20\x01\x0d\xb8\0\0\0\0\0\0\0\0\0\0\0\x01\x63\xdd"
        );
    }

    struct Pair(Cursor<Vec<u8>>, Vec<u8>);

    fn io_pair(response: Vec<u8>) -> Pair {
        Pair(Cursor::new(response), Vec::new())
    }

    impl Read for Pair {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(bytes)
        }
    }

    impl Write for Pair {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.1.write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
}

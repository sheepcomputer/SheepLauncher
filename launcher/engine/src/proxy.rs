use crate::Config;
use std::net::{Ipv6Addr, SocketAddr};
use ureq::{Proxy, ProxyProtocol};

#[derive(Clone)]
pub(crate) enum Settings {
    Direct,
    System,
    Manual(Proxy),
    Invalid,
}

pub(crate) fn builder(protocol: ProxyProtocol, host: &str, port: u16) -> ureq::ProxyBuilder {
    let builder = Proxy::builder(protocol).port(port);
    if let Ok(ip) = host.parse::<Ipv6Addr>() {
        builder.host(&format!("[{ip}]"))
    } else {
        builder.host(host)
    }
}

impl Settings {
    pub(crate) fn from_config(config: &Config) -> Self {
        let value = |key: &str| config.get(key).map(String::as_str).unwrap_or("");
        let protocol = match value("ProxyType") {
            "Default" => return Self::System,
            "HTTP" => ProxyProtocol::Http,
            "SOCKS5" => ProxyProtocol::Socks5h,
            _ => return Self::Direct,
        };
        let host = match value("ProxyAddr") {
            "" => "127.0.0.1",
            host => host,
        };
        let mut proxy = builder(protocol, host, value("ProxyPort").parse().unwrap_or(8080));
        if !value("ProxyUser").is_empty() {
            proxy = proxy
                .username(value("ProxyUser"))
                .password(value("ProxyPass"));
        }
        match proxy.build() {
            Ok(proxy) => Self::Manual(proxy),
            Err(_) => Self::Invalid,
        }
    }

    pub(crate) fn for_target(&self, target: SocketAddr) -> Result<Option<Proxy>, ()> {
        if target.ip().to_canonical().is_loopback() {
            return Ok(None);
        }
        match self {
            Self::Direct => Ok(None),
            Self::Manual(proxy) => Ok(Some(proxy.clone())),
            Self::Invalid => Err(()),
            #[cfg(target_os = "macos")]
            Self::System => crate::system_proxy::for_target(target),
            #[cfg(not(target_os = "macos"))]
            Self::System => Ok(None),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        thread::{self, JoinHandle},
        time::{Duration, Instant},
    };

    pub(crate) fn listener(
        handler: impl FnOnce(TcpStream) + Send + 'static,
    ) -> (u16, JoinHandle<()>) {
        let listener = TcpListener::bind("[::1]:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let worker = thread::spawn(move || {
            let start = Instant::now();
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        stream
                            .set_write_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        handler(stream);
                        return;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(start.elapsed() < Duration::from_secs(5));
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("{error}"),
                }
            }
        });
        (port, worker)
    }

    pub(crate) fn check_ipv6_proxy(protocol: ProxyProtocol, build: impl FnOnce(u16) -> Proxy) {
        let (port, worker) = listener(move |mut stream| {
            if protocol == ProxyProtocol::Http {
                let mut request = [0; 32];
                stream.read_exact(&mut request).unwrap();
                assert_eq!(&request, b"CONNECT service.invalid:443 HTTP");
                stream
                    .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                    .unwrap();
            } else {
                let mut greeting = [0; 3];
                stream.read_exact(&mut greeting).unwrap();
                assert_eq!(greeting, [5, 1, 0]);
                stream.write_all(&[5, 0]).unwrap();
                let mut request = [0; 22];
                stream.read_exact(&mut request).unwrap();
                assert_eq!(&request, b"\x05\x01\0\x03\x0fservice.invalid\x01\xbb");
                stream.write_all(&[5, 5]).unwrap();
            }
        });
        let proxy = build(port);
        assert_eq!(
            (proxy.protocol(), proxy.host(), proxy.port()),
            (protocol, "[::1]", port)
        );
        let agent = ureq::Agent::config_builder()
            .proxy(Some(proxy))
            .timeout_global(Some(Duration::from_secs(4)))
            .build()
            .new_agent();
        assert!(agent.get("https://service.invalid/").call().is_err());
        worker.join().unwrap();
    }

    #[test]
    fn manual_ipv6_proxies_connect_on_both_protocols() {
        for (kind, protocol) in [
            ("HTTP", ProxyProtocol::Http),
            ("SOCKS5", ProxyProtocol::Socks5h),
        ] {
            check_ipv6_proxy(protocol, |port| {
                let config = Config::from([
                    ("ProxyType".into(), kind.into()),
                    ("ProxyAddr".into(), "::1".into()),
                    ("ProxyPort".into(), port.to_string()),
                ]);
                let Settings::Manual(proxy) = Settings::from_config(&config) else {
                    panic!("Invalid manual proxy");
                };
                assert_eq!(config["ProxyAddr"], "::1");
                proxy
            });
        }
    }

    #[test]
    fn loopback_bypasses_custom_and_system_proxies() {
        let manual = Settings::Manual(builder(ProxyProtocol::Http, "[::1]", 8080).build().unwrap());
        for settings in [manual, Settings::System, Settings::Invalid] {
            for address in ["127.0.0.2:25565", "[::1]:25565", "[::ffff:127.0.0.1]:25565"] {
                assert!(
                    settings
                        .for_target(address.parse().unwrap())
                        .unwrap()
                        .is_none()
                );
            }
        }
    }
}

use crate::{Engine, metadata::files};
use std::{
    fs::File,
    io::{Read, Write},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tempfile::TempDir;
use url::Url;

#[cfg(windows)]
mod transport;

const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const INTERRUPTED: &str = "Download interrupted.";
const FAILED: &str = "Download failed. Use a direct HTTPS link without redirects (up to 2 GiB).";

pub fn direct_archive_url(input: &str) -> Result<Url, String> {
    let url = Url::parse(input.trim()).map_err(|_| "Enter a direct HTTPS archive URL.")?;
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    if !input
        .trim()
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
        || input.trim().contains(['\\', '\n', '\r', '"'])
        || url.scheme() != "https"
        || host.is_empty()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.as_str().contains(['"', '\\', '\n', '\r'])
        || host == "forgecdn.net"
        || host.ends_with(".forgecdn.net")
        || host == "curseforge.com"
        || host.ends_with(".curseforge.com")
    {
        return Err("Use a direct HTTPS download link without credentials. Import CurseForge files from disk.".into());
    }
    Ok(url)
}

impl Engine {
    pub fn download_archive(&self, input: &str, cancelled: &AtomicBool) -> Result<TempDir, String> {
        let url = direct_archive_url(input)?;
        let stop = || self.stopping() || cancelled.load(Ordering::Acquire);
        let agent = self.http()?;
        #[cfg(windows)]
        let agent = transport::agent(agent.config().clone());
        let folder =
            tempfile::tempdir().map_err(|_| "Could not create a temporary download folder.")?;
        let output = File::create_new(folder.path().join("archive.zip")).map_err(|_| FAILED)?;
        files::interruptible(&agent, &stop, |cancelled| {
            receive(&agent, &url, output, MAX_BYTES, cancelled)
        })
        .map_err(|_| if stop() { INTERRUPTED } else { FAILED })?;
        if stop() {
            return Err(INTERRUPTED.into());
        }
        Ok(folder)
    }
}

fn receive(
    agent: &ureq::Agent,
    url: &Url,
    mut output: impl Write,
    limit: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let connection = Some(Duration::from_secs(15));
    let response = agent
        .get(url.as_str())
        .header("Accept-Encoding", "identity")
        .config()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(600)))
        .timeout_resolve(connection)
        .timeout_connect(connection)
        .timeout_per_read(None)
        .timeout_per_write(None)
        .build()
        .call()
        .map_err(|_| FAILED)?;
    if response.status() != 200 {
        return Err(FAILED.into());
    }
    let mut body = response.into_body();
    let expected = body.content_length();
    if expected.is_some_and(|n| n > limit) {
        return Err(FAILED.into());
    }
    let mut reader = body.as_reader();
    let mut remaining = limit;
    let mut buffer = [0u8; 65536];
    loop {
        if cancelled() {
            return Err(INTERRUPTED.into());
        }
        let count = reader.read(&mut buffer).map_err(|_| FAILED)?;
        if count == 0 {
            break;
        }
        remaining = remaining.checked_sub(count as u64).ok_or(FAILED)?;
        output.write_all(&buffer[..count]).map_err(|_| FAILED)?;
    }
    if expected.is_some_and(|length| length != limit - remaining) {
        return Err(FAILED.into());
    }
    output.flush().map_err(|_| FAILED.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        sync::Arc,
        time::Instant,
    };

    #[test]
    fn direct_links_reject_provider_hosts_credentials_and_non_https() {
        for address in [
            "http://example.invalid/catalog.mrpack",
            "https://example.invalid@files.example.invalid/archive.zip",
            "https://media.ForgeCDN.net./file.zip",
            "https://curseforge.com/file.zip",
            "https://www.curseforge.com/file.zip",
            "https://example.invalid/path\nmore",
            "file:///some/archive.zip",
        ] {
            assert!(direct_archive_url(address).is_err());
        }
        assert!(
            direct_archive_url("HTTPS://example.invalid/file%20name.mrpack?download=1").is_ok()
        );
    }

    #[test]
    fn archive_response_requires_exact_success_and_a_complete_bounded_body() {
        for (response, expected) in [
            ("200 OK\r\nContent-Length: 3\r\n\r\nzip", true),
            (
                "200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nzip\r\n0\r\n\r\n",
                true,
            ),
            ("200 OK\r\nContent-Length: 4\r\n\r\nzip!", false),
            ("200 OK\r\nContent-Length: 3\r\n\r\nzi", false),
            (
                "200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nzip!\r\n0\r\n\r\n",
                false,
            ),
            (
                "302 Found\r\nLocation: /another\r\nContent-Length: 3\r\n\r\nzip",
                false,
            ),
            ("206 Partial Content\r\nContent-Length: 3\r\n\r\nzip", false),
            ("404 Not Found\r\nContent-Length: 3\r\n\r\nzip", false),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = Url::parse(&format!(
                "http://{}/archive",
                listener.local_addr().unwrap()
            ))
            .unwrap();
            let worker = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut input = BufReader::new(&stream);
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    assert!(input.read_line(&mut head).unwrap() > 0);
                }
                write!(stream, "HTTP/1.1 {response}").unwrap();
            });
            let mut output = Vec::new();
            let agent = ureq::Agent::config_builder()
                .proxy(None)
                .build()
                .new_agent();
            #[cfg(windows)]
            let agent = transport::agent(agent.config().clone());
            let result = receive(&agent, &url, &mut output, 3, &|| false);
            worker.join().unwrap();
            assert_eq!(result.is_ok(), expected);
            if expected {
                assert_eq!(output, b"zip");
            } else {
                assert_eq!(result.unwrap_err(), FAILED);
            }
        }
    }

    #[test]
    fn cancel_closes_a_stalled_tls_connection_before_reporting_completion() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://{}/held.zip", listener.local_addr().unwrap());
        let flag = Arc::new(AtomicBool::new(false));
        let cancelled = flag.clone();
        let worker = std::thread::spawn(move || engine.download_archive(&url, &cancelled));
        listener.set_nonblocking(true).unwrap();
        let start = Instant::now();
        let mut stream = loop {
            if let Ok((stream, _)) = listener.accept() {
                break stream;
            }
            assert!(!worker.is_finished() && start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let mut hello = [0; 1024];
        assert!(stream.read(&mut hello).unwrap() > 0);
        let start = Instant::now();
        flag.store(true, Ordering::Release);
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).unwrap();
        assert_eq!(worker.join().unwrap().unwrap_err(), INTERRUPTED);
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}

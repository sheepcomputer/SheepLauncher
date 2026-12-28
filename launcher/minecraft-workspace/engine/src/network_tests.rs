use super::*;
use std::io::{BufRead, BufReader, Read};
use std::net::TcpListener;

#[test]
fn default_user_agent_matches_settings_and_recovers_after_an_override() {
    let tmp = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(tmp.path().join("data"), tmp.path().to_owned()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/version", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut received = Vec::new();
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut head = String::new();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            while !head.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut head).unwrap() > 0);
            }
            received.extend(head.lines().filter_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("User-Agent")
                    .then(|| value.trim().to_owned())
            }));
            stream
                .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                .unwrap();
        }
        received
    });
    let key = "UserAgentOverride";
    assert_eq!(
        USER_AGENT.split_whitespace().next(),
        Some(concat!("SheepLauncher/", env!("CARGO_PKG_VERSION")))
    );
    for value in [None, Some("LocalCheck/$LAUNCHER_VER"), Some("")] {
        let settings = match value {
            None => engine.global_snapshot(false).unwrap(),
            Some(value) => engine
                .settings_update(Config::from([(key.into(), value.into())]))
                .unwrap(),
        };
        assert_eq!(settings.input_defaults[key], USER_AGENT);
        assert_eq!(settings.values[key], value.unwrap_or_default());
        engine.http().unwrap().get(&url).call().unwrap();
    }
    assert_eq!(
        server.join().unwrap(),
        [
            USER_AGENT,
            concat!("LocalCheck/", env!("CARGO_PKG_VERSION")),
            USER_AGENT
        ]
    );
}

#[test]
fn http_timeout_counts_inactivity_and_user_agent_expands_the_version() {
    let tmp = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(tmp.path().join("data"), tmp.path().to_owned()).unwrap();
    write_config(
        &engine.data.join("sheeplauncher.cfg"),
        &Config::from([
            ("RequestTimeout".to_owned(), "1".to_owned()),
            (
                "UserAgentOverride".to_owned(),
                "LocalCheck/$LAUNCHER_VER".to_owned(),
            ),
        ]),
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        for slow in [false, true] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut head).unwrap() > 0);
            }
            assert!(head.contains(concat!("LocalCheck/", env!("CARGO_PKG_VERSION"))));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\na")
                .unwrap();
            if slow {
                std::thread::sleep(Duration::from_millis(1500));
                let _ = stream.write_all(b"bcdef");
            } else {
                for byte in b"bcdef" {
                    std::thread::sleep(Duration::from_millis(260));
                    stream.write_all(&[*byte]).unwrap();
                }
            }
        }
    });
    let agent = engine.http().unwrap();
    let mut content = Vec::new();
    agent
        .get(&url)
        .call()
        .unwrap()
        .body_mut()
        .as_reader()
        .read_to_end(&mut content)
        .unwrap();
    assert_eq!(content, b"abcdef");
    content.clear();
    assert!(
        agent
            .get(&url)
            .call()
            .unwrap()
            .body_mut()
            .as_reader()
            .read_to_end(&mut content)
            .is_err()
    );
    assert_eq!(content, b"a");
    server.join().unwrap();
}

#[test]
fn explicitly_stale_libraries_refetch_without_discarding_a_good_file_on_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(tmp.path().join("data"), tmp.path().to_owned()).unwrap();
    let agent = engine.http().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/artifact", listener.local_addr().unwrap());
    let file = tmp.path().join("library.jar");
    fs::write(&file, b"prior").unwrap();
    let fetch = |stale| {
        crate::metadata::files::download_progress(
            &agent,
            &url,
            &file,
            &crate::metadata::files::FileCheck::NonEmpty,
            stale,
            &|| false,
            &|_, _| {},
        )
    };
    fetch(false).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"prior");
    let server = std::thread::spawn(move || {
        for status in ["200 OK", "503 Busy"] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut head).unwrap() > 0);
            }
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: 3\r\nConnection: close\r\n\r\nnew"
            )
            .unwrap();
        }
    });
    fetch(true).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"new");
    assert!(fetch(true).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"new");
    server.join().unwrap();
}

#[test]
fn unhashed_library_replaces_a_short_cache_entry_only_after_a_complete_download() {
    use crate::metadata::files::{FileCheck, download_progress};
    use sha1::Digest;
    let tmp = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(tmp.path().join("data"), tmp.path().to_owned()).unwrap();
    let agent = engine.http().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/artifact", listener.local_addr().unwrap());
    let path = tmp.path().join("library.jar");
    fs::write(&path, b"").unwrap();
    assert!(FileCheck::Exists.matches(&path));
    assert!(!FileCheck::remote("", None).matches(&path));
    assert!(!FileCheck::remote("", Some(0)).matches(&path));
    assert!(FileCheck::remote(&hex::encode(sha1::Sha1::digest(b"")), None).matches(&path));
    fs::write(&path, b"short").unwrap();
    let check = FileCheck::remote("", Some(7));
    assert!(!check.matches(&path));
    let server = std::thread::spawn(move || {
        for body in ["", "missing bytes", "fixture"] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut head = String::new();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            while !head.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut head).unwrap() > 0);
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let fetch = |check| download_progress(&agent, &url, &path, check, true, &|| false, &|_, _| {});
    assert!(fetch(&FileCheck::NonEmpty).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"short");
    assert!(fetch(&check).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"short");
    fetch(&check).unwrap();
    server.join().unwrap();
    assert!(check.matches(&path));
    assert_eq!(fs::read(&path).unwrap(), b"fixture");
    let link = tmp.path().join("link.jar");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(!check.matches(&link));
}

#[test]
fn stalled_metadata_and_java_downloads_cancel_with_zero_timeout() {
    use std::time::Instant;
    for body in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home.clone()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        write_config(
            &engine.data.join("sheeplauncher.cfg"),
            &Config::from([
                ("RequestTimeout".into(), "0".into()),
                ("MetaURLOverride".into(), url.clone()),
            ]),
        )
        .unwrap();
        let dest = home.join("runtime.zip");
        fs::write(&dest, b"prior").unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let worker_engine = engine.clone();
        let file = dest.clone();
        let worker = std::thread::spawn(move || {
            let cancelled = || worker_cancel.load(Ordering::Acquire) || worker_engine.stopping();
            if body {
                crate::metadata::files::download(
                    &worker_engine.http().unwrap(),
                    &url,
                    &file,
                    &"0".repeat(40),
                    &cancelled,
                )
            } else {
                worker_engine
                    .metadata_list_cancellable("net.minecraft", false, &cancelled)
                    .map(|_| ())
            }
        });
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            assert!(reader.read_line(&mut head).unwrap() > 0);
        }
        if body {
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1024\r\n\r\npartial")
                .unwrap();
        }
        let start = Instant::now();
        if body {
            cancel.store(true, Ordering::Release);
        } else {
            engine.shutdown();
        }
        match stream.read(&mut [0; 1]) {
            Ok(0) => {}
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {}
            result => panic!("The stalled request stayed open after cancellation: {result:?}"),
        }
        assert_eq!(worker.join().unwrap().unwrap_err(), "Aborted");
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(fs::read(&dest).unwrap(), b"prior");
        assert!(!engine.data.join("meta/index.json").exists());
        assert!(fs::read_dir(&home).unwrap().flatten().all(|entry| {
            !entry
                .file_name()
                .to_string_lossy()
                .starts_with(".sheep-download-")
        }));
    }
}

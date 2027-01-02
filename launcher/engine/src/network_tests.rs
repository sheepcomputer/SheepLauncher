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
    crate::platform_fs::symlink(&path, &link).unwrap();
    assert!(!check.matches(&link));
}

fn asset_responses<const N: usize>(
    bodies: [&'static str; N],
) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/index.json", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        for body in bodies {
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
    (url, server)
}

#[test]
fn asset_index_download_repairs_corrupt_cache_after_validating_the_replacement() {
    use crate::metadata::files::{FileCheck, download_progress};
    use sha1::Digest;

    let tmp = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(tmp.path().join("data"), tmp.path().to_owned()).unwrap();
    let agent = engine.http().unwrap();
    let path = tmp.path().join("assets/indexes/legacy.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let previous = tmp.path().join("previous.json");
    fs::write(&previous, b"{").unwrap();
    fs::hard_link(&previous, &path).unwrap();
    let check = FileCheck::AssetIndex {
        hash: String::new(),
        size: None,
    };
    assert!(!check.matches(&path));
    let valid = r#"{"map_to_resources":true,"objects":{}}"#;
    let (url, server) = asset_responses([
        "{}",
        r#"{"objects":{"sound":{"hash":"short"}}}"#,
        r#"{"virtual":true,"objects":{"../escape":{"hash":"1111111111111111111111111111111111111111"}}}"#,
        valid,
        valid,
        #[cfg(unix)]
        valid,
    ]);
    let fetch = |check| download_progress(&agent, &url, &path, check, false, &|| false, &|_, _| {});
    for message in [
        "Failed to read the assets index!",
        "Invalid asset hash.",
        "Invalid download path.",
    ] {
        assert_eq!(fetch(&check).unwrap_err(), message);
        assert_eq!(fs::read(&path).unwrap(), b"{");
    }
    let mismatched = FileCheck::AssetIndex {
        hash: hex::encode(sha1::Sha1::digest(b"other")),
        size: None,
    };
    assert_eq!(
        fetch(&mismatched).unwrap_err(),
        "Download checksum mismatch."
    );
    assert_eq!(fs::read(&path).unwrap(), b"{");
    fetch(&check).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), valid);
    assert_eq!(fs::read(&previous).unwrap(), b"{");
    assert!(check.matches(&path));
    assert!(
        !FileCheck::AssetIndex {
            hash: String::new(),
            size: Some(2)
        }
        .matches(&path)
    );
    let verified = FileCheck::AssetIndex {
        hash: hex::encode(sha1::Sha1::digest(valid.as_bytes())),
        size: None,
    };
    fetch(&verified).unwrap();
    let hash = hex::encode(sha1::Sha1::digest(valid.as_bytes()));
    fs::write(&path, br#"{"objects":{}}"#).unwrap();
    assert!(crate::metadata::files::asset_index(&path, Some((&hash, None))).is_err());
    assert!(
        crate::metadata::files::asset_index(&path, Some(("", Some(valid.len() as u64)))).is_err()
    );
    assert!(
        crate::metadata::files::asset_index(&path, None)
            .unwrap()
            .is_some()
    );
    #[cfg(windows)]
    server.join().unwrap();
    #[cfg(unix)]
    {
        let make_pipe = || {
            assert!(
                std::process::Command::new("mkfifo")
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        let replaced = std::sync::atomic::AtomicBool::new(false);
        let error = download_progress(&agent, &url, &path, &verified, false, &|| false, &|n, _| {
            if n > 0 && !replaced.swap(true, Ordering::SeqCst) {
                fs::remove_file(&path).unwrap();
                make_pipe();
            }
        })
        .unwrap_err();
        server.join().unwrap();
        assert_eq!(error, "Invalid asset index path.");
        assert_eq!(fetch(&check).unwrap_err(), "Invalid asset index path.");
        use std::os::unix::fs::FileTypeExt;
        assert!(path.symlink_metadata().unwrap().file_type().is_fifo());
    }
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn asset_index_publication_preserves_competing_changes_and_unowned_staging_files() {
    use crate::metadata::files::{FileCheck, download_progress};
    use crate::platform_fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(tmp.path().join("data"), tmp.path().to_owned()).unwrap();
    let agent = engine.http().unwrap();
    let valid = r#"{"objects":{}}"#;
    const CASES: [&str; 8] = [
        "new",
        "edited",
        "replaced",
        "link",
        "staged",
        "aborted",
        "same",
        "oversized",
    ];
    let (url, server) = asset_responses([valid; CASES.len()]);
    for case in CASES {
        let root = tmp.path().join(case);
        fs::create_dir(&root).unwrap();
        let path = root.join("legacy.json");
        if case == "oversized" {
            fs::File::create(&path)
                .unwrap()
                .set_len(crate::metadata::MAX_METADATA + 1)
                .unwrap();
        } else if case != "new" {
            fs::write(&path, b"original").unwrap();
        }
        let changed = std::cell::Cell::new(false);
        let stage = || {
            fs::read_dir(&root)
                .unwrap()
                .flatten()
                .find(|item| {
                    item.file_name()
                        .to_string_lossy()
                        .starts_with(".sheep-document-")
                })
                .map(|e| e.path())
        };
        let cancelled = || {
            let Some(candidate) = stage() else {
                return false;
            };
            assert!(!changed.replace(true));
            match case {
                "new" | "edited" => fs::write(&path, b"newer").unwrap(),
                "replaced" => {
                    fs::remove_file(&path).unwrap();
                    fs::write(&path, b"original").unwrap();
                }
                "link" => {
                    fs::remove_file(&path).unwrap();
                    symlink("unrelated", &path).unwrap();
                }
                "staged" => fs::write(candidate, b"newer").unwrap(),
                "aborted" => {
                    fs::remove_file(&candidate).unwrap();
                    fs::write(candidate, valid).unwrap();
                    return true;
                }
                "same" => fs::write(&path, valid).unwrap(),
                "oversized" => {}
                _ => unreachable!(),
            }
            false
        };
        let check = FileCheck::AssetIndex {
            hash: String::new(),
            size: None,
        };
        let result = download_progress(&agent, &url, &path, &check, false, &cancelled, &|_, _| {});
        assert!(changed.get(), "{case}");
        assert_eq!(
            result.is_ok(),
            matches!(case, "same" | "oversized"),
            "{case}"
        );
        match case {
            "new" | "edited" => assert_eq!(fs::read(&path).unwrap(), b"newer"),
            "link" => assert_eq!(fs::read_link(&path).unwrap(), Path::new("unrelated")),
            "same" | "oversized" => assert_eq!(fs::read_to_string(&path).unwrap(), valid),
            _ => assert_eq!(fs::read(&path).unwrap(), b"original"),
        }
        match case {
            "staged" => assert_eq!(fs::read(stage().unwrap()).unwrap(), b"newer"),
            "aborted" => assert_eq!(fs::read_to_string(stage().unwrap()).unwrap(), valid),
            _ => assert!(stage().is_none()),
        }
    }
    server.join().unwrap();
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

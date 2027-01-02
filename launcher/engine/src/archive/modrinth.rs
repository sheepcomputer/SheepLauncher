use super::{
    CANCELLED, MAX_EXPANDED, MAX_INDEX, normalized, private_directory, private_file, profile,
    valid_path,
};
use crate::{
    Config, Engine, Reply,
    retry::pack::{self, Failure},
    write_atomic, write_config,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256, Sha512};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;
use url::Url;

const INDEX_ERROR: &str = "Could not understand pack index.";
const TRUST: &str =
    "This pack contains bundled mods or downloads outside Modrinth that need review.";
const DOWNLOAD: &str = "Could not download or verify a Modrinth pack file.";
const OVERRIDE_ERROR: &str = "Could not save the pack override history.";

struct Dependency {
    path: String,
    hash: String,
    downloads: Vec<Url>,
    optional: bool,
}

pub(crate) fn managed_manifest(index: &Value) -> bool {
    index["formatVersion"] == 1
        && index["game"] == "minecraft"
        && ["name", "versionId"].iter().all(|field| {
            index[*field]
                .as_str()
                .is_some_and(|value| !value.trim().is_empty())
        })
}

fn client_rows(index: &Value, updating: bool) -> Result<Vec<(&Value, String, &str)>, String> {
    let files = index["files"]
        .as_array()
        .filter(|files| files.len() <= super::MAX_ENTRIES)
        .ok_or(INDEX_ERROR)?;
    let mut rows = Vec::new();
    let mut paths = HashSet::new();
    for file in files {
        let client = file["env"]["client"].as_str();
        if client == Some("unsupported")
            || (client.is_none() && file["env"].as_object().is_some_and(|env| !env.is_empty()))
        {
            continue;
        }
        let path = file["path"].as_str().ok_or(INDEX_ERROR)?.replace('\\', "/");
        if updating && saves(&path) {
            continue;
        }
        if !valid_path(&path)
            || path.split('/').any(private_directory)
            || private_file(path.rsplit('/').next().unwrap())
            || !paths.insert(normalized(&path))
        {
            return Err("Invalid file path in pack index.".into());
        }
        let hash = file["hashes"]["sha512"].as_str().ok_or(INDEX_ERROR)?;
        rows.push((file, path, hash));
    }
    Ok(rows)
}

fn checked_sha512(hash: &str) -> Reply<String> {
    if hash.len() != 128 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(INDEX_ERROR.into());
    }
    Ok(hash.to_ascii_lowercase())
}

pub(crate) fn client_files(index: &Value) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    let mut seen = HashSet::new();
    for (file, mut path, hash) in client_rows(index, true)? {
        if file["env"]["client"] == "optional" {
            path.push_str(".disabled");
        }
        if !valid_path(&path) || !seen.insert(normalized(&path)) {
            return Err("Invalid file path in pack index.".into());
        }
        files.insert(path, checked_sha512(hash)?);
    }
    Ok(files)
}

fn dependencies(index: &Value, updating: bool) -> Result<Vec<Dependency>, String> {
    let mut dependencies = Vec::new();
    for (file, path, hash) in client_rows(index, updating)? {
        let downloads = file["downloads"].as_array().filter(|urls| !urls.is_empty()).ok_or_else(|| {
            format!("The file '{path}' is missing a download link. This is invalid in the pack format.")
        })?;
        let hash = checked_sha512(hash)?;
        let mut urls = Vec::new();
        for entry in downloads {
            let url = entry
                .as_str()
                .and_then(|s| Url::parse(s).ok())
                .filter(|url| {
                    matches!(url.scheme(), "http" | "https")
                        && url.host().is_some()
                        && url.username().is_empty()
                        && url.password().is_none()
                })
                .ok_or_else(|| format!("Invalid network download for {path}."))?;
            urls.push(url);
        }
        dependencies.push(Dependency {
            path,
            hash,
            downloads: urls,
            optional: file["env"]["client"] == "optional",
        });
    }
    Ok(dependencies)
}

fn components(index: &Value) -> Result<Vec<Value>, String> {
    let dependencies = index["dependencies"].as_object().ok_or(INDEX_ERROR)?;
    let version = dependencies
        .get("minecraft")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or("The pack index is missing a Minecraft version.")?;
    let mut components = vec![json!({"uid":"net.minecraft","version":version})];
    for (name, version) in dependencies {
        if name == "minecraft" {
            continue;
        }
        let name = name.strip_suffix("-loader").unwrap_or(name);
        let uid = if name == "liteloader" {
            "com.mumfrey.liteloader"
        } else {
            profile::LOADERS
                .iter()
                .find(|(_, key, _)| *key == name)
                .map(|t| t.0)
                .ok_or_else(|| format!("Dependency '{name}' is not recognized"))?
        };
        components.push(json!({"uid":uid,"version":version}));
    }
    Ok(components)
}

fn saves(path: &str) -> bool {
    path.split('/')
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("saves"))
}

fn copy_overrides(
    source: &Path,
    target: &Path,
    updating: bool,
    list: &mut Vec<String>,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    let mut pending = vec![source.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(folder).map_err(|_| OVERRIDE_ERROR)? {
            if cancel() {
                return Err(CANCELLED.into());
            }
            let entry = entry.map_err(|_| OVERRIDE_ERROR)?;
            let path = entry.path();
            let name = path
                .strip_prefix(source)
                .ok()
                .and_then(|p| p.to_str())
                .map(|s| s.replace(std::path::MAIN_SEPARATOR, "/"))
                .filter(|s| valid_path(s))
                .ok_or(OVERRIDE_ERROR)?;
            if updating && saves(&name) {
                continue;
            }
            let kind = entry.file_type().map_err(|_| OVERRIDE_ERROR)?;
            let destination = target.join(&name);
            if kind.is_dir() {
                fs::create_dir_all(&destination).map_err(|_| OVERRIDE_ERROR)?;
                pending.push(path);
            } else if kind.is_file() {
                let input =
                    crate::library::read_file(&path, MAX_EXPANDED).map_err(|_| OVERRIDE_ERROR)?;
                let mut output = File::create(destination).map_err(|_| OVERRIDE_ERROR)?;
                super::fs::copy_regular(input, &mut output, cancel)
                    .map_err(|_| if cancel() { CANCELLED } else { OVERRIDE_ERROR })?;
                list.push(name);
            } else {
                return Err(OVERRIDE_ERROR.into());
            }
        }
    }
    list.sort();
    Ok(())
}

fn override_hashes(
    game: &Path,
    paths: &HashSet<String>,
    cancel: &dyn Fn() -> bool,
) -> Result<BTreeMap<String, String>, String> {
    let mut hashes = BTreeMap::new();
    for path in paths {
        if cancel() {
            return Err(CANCELLED.into());
        }
        if saves(path) {
            continue;
        }
        let mut file = File::open(game.join(path)).map_err(|_| OVERRIDE_ERROR)?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 64 * 1024];
        loop {
            if cancel() {
                return Err(CANCELLED.into());
            }
            let count = file.read(&mut buffer).map_err(|_| OVERRIDE_ERROR)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
        }
        hashes.insert(path.clone(), hex::encode(hash.finalize()));
    }
    Ok(hashes)
}

fn save_overrides(
    pack: &Path,
    history: &Path,
    game: &Path,
    updating: bool,
    cancel: &dyn Fn() -> bool,
) -> Result<HashSet<String>, String> {
    let mut paths = HashSet::new();
    for folder in ["overrides", "client-overrides"] {
        let source = pack.join(folder);
        if !source.is_dir() {
            continue;
        }
        let mut list = Vec::new();
        copy_overrides(&source, game, updating, &mut list, cancel)?;
        write_atomic(
            &history.join(format!("{folder}.txt")),
            format!("{}\n", list.join("\n")).as_bytes(),
        )?;
        paths.extend(list);
    }
    Ok(paths)
}

struct Budget {
    available: u64,
    reserved: u64,
}

impl Budget {
    fn new(limit: u64) -> Mutex<Self> {
        Mutex::new(Self {
            available: limit,
            reserved: 0,
        })
    }
}

struct Reservation<'a> {
    budget: &'a Mutex<Budget>,
    size: u64,
}

impl Reservation<'_> {
    fn reserve(&mut self, bytes: u64) -> Result<(), Failure> {
        let mut budget = self.budget.lock().unwrap();
        if bytes > budget.available {
            return Err(if bytes <= budget.available + budget.reserved - self.size {
                Failure::Retry(DOWNLOAD.into())
            } else {
                Failure::Terminal(DOWNLOAD.into())
            });
        }
        budget.available -= bytes;
        budget.reserved += bytes;
        self.size += bytes;
        Ok(())
    }

    fn commit(mut self) {
        self.budget.lock().unwrap().reserved -= self.size;
        self.size = 0;
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        let mut budget = self.budget.lock().unwrap();
        budget.reserved -= self.size;
        budget.available += self.size;
    }
}

fn fetch(
    agent: &ureq::Agent,
    dependency: &Dependency,
    mirrors: &mut Vec<&Url>,
    destination: &Path,
    budget: &Mutex<Budget>,
    cancel: &dyn Fn() -> bool,
) -> Result<(), Failure> {
    let failed = || Failure::Terminal(DOWNLOAD.into());
    let target = destination.join(&dependency.path);
    let parent = target.parent().ok_or_else(failed)?;
    fs::create_dir_all(parent).map_err(|_| failed())?;
    let mut index = 0;
    'mirrors: while let Some(url) = mirrors.get(index) {
        if cancel() {
            return Err(Failure::Terminal(CANCELLED.into()));
        }
        let request = agent
            .get(url.as_str())
            .config()
            .timeout_global(Some(Duration::from_secs(300)))
            .build();
        let Ok(mut response) = request.call() else {
            index += 1;
            continue;
        };
        if response.status().as_u16() == 404 {
            let missing = mirrors.remove(index);
            mirrors.retain(|candidate| *candidate != missing);
            continue;
        }
        index += 1;
        if !response.status().is_success() {
            continue;
        }
        let mut body = response.body_mut().as_reader();
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|_| failed())?;
        let mut hash = Sha512::new();
        let mut buffer = vec![0; 64 * 1024];
        let mut reservation = Reservation { budget, size: 0 };
        loop {
            if cancel() {
                return Err(Failure::Terminal(CANCELLED.into()));
            }
            let count = match body.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(_) => continue 'mirrors,
            };
            reservation.reserve(count as u64)?;
            file.write_all(&buffer[..count]).map_err(|_| failed())?;
            hash.update(&buffer[..count]);
        }
        if reservation.size > 0 && hex::encode(hash.finalize()) == dependency.hash {
            if cancel() {
                return Err(Failure::Terminal(CANCELLED.into()));
            }
            file.persist(&target).map_err(|_| failed())?;
            reservation.commit();
            return Ok(());
        }
    }
    if mirrors.is_empty() {
        Err(failed())
    } else {
        Err(Failure::Retry(DOWNLOAD.into()))
    }
}

impl Engine {
    fn download_dependencies(
        &self,
        files: &[Dependency],
        game: &Path,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let agent = self.http()?;
        let budget = Budget::new(MAX_EXPANDED);
        let jobs = files
            .iter()
            .map(|file| (file, file.downloads.iter().collect()))
            .collect();
        pack::download(self, jobs, false, cancel, |(file, mirrors), cancelled| {
            crate::metadata::files::interruptible(&agent, cancelled, |stop| {
                Ok(fetch(&agent, file, mirrors, game, &budget, stop))
            })
            .map_err(Failure::Terminal)?
        })
        .map_err(|error| {
            if self.stopping() || cancel() {
                CANCELLED.to_owned()
            } else {
                error
            }
        })
    }

    pub(crate) fn import_modrinth_pack(
        &self,
        install: &super::ModrinthInstall,
        path: &Path,
        pack_dir: &Path,
        original: Option<&Path>,
        cancel: &dyn Fn() -> bool,
    ) -> Reply<HashSet<String>> {
        let bytes = fs::read(pack_dir.join("modrinth.index.json")).map_err(|_| INDEX_ERROR)?;
        if bytes.len() > MAX_INDEX {
            return Err(INDEX_ERROR.into());
        }
        let index: Value = serde_json::from_slice(&bytes).map_err(|_| INDEX_ERROR)?;
        if index["formatVersion"] != 1 || index["game"] != "minecraft" {
            return Err(INDEX_ERROR.into());
        }
        let updating = install.updating;
        let mut files = dependencies(&index, updating)?;
        let components = components(&index)?;
        let interactive = install.interactive;
        let optional = files
            .iter()
            .filter(|f| f.optional)
            .map(|f| f.path.clone())
            .collect::<Vec<_>>();
        let selected = if interactive && !updating && !optional.is_empty() {
            self.pack_selection(crate::PackPromptKind::Modrinth, &optional, cancel)?
        } else {
            Vec::new()
        };
        for file in &mut files {
            if file.optional && !selected.contains(&file.path) {
                file.path.push_str(".disabled");
            }
        }
        let mut destinations = HashSet::new();
        for file in &files {
            if !valid_path(&file.path) || !destinations.insert(normalized(&file.path)) {
                return Err("Invalid file path in pack index.".into());
            }
        }
        let history = path.join("mrpack");
        let game = path.join("minecraft");
        fs::create_dir_all(&history).map_err(|_| OVERRIDE_ERROR)?;
        fs::create_dir_all(&game).map_err(|_| OVERRIDE_ERROR)?;
        write_atomic(&history.join("modrinth.index.json"), &bytes)?;
        let overrides = save_overrides(pack_dir, &history, &game, updating, cancel)?;
        let mut reused = HashSet::new();
        if let Some(original) = original {
            let old = crate::metadata::document(&original.join("mrpack/modrinth.index.json"))?;
            let previous = client_files(&old)?;
            let current = crate::game_root(original);
            let bundled = overrides
                .iter()
                .map(|path| normalized(path))
                .collect::<HashSet<_>>();
            files.retain(|file| {
                if previous.get(&file.path) != Some(&file.hash)
                    || bundled.contains(&normalized(&file.path))
                {
                    return true;
                }
                let name = file.path.strip_suffix(".disabled").unwrap_or(&file.path);
                let disabled = format!("{name}.disabled");
                for installed in [name, disabled.as_str()] {
                    if current.join(installed).is_file() {
                        reused.insert(normalized(installed));
                        return false;
                    }
                }
                true
            });
        }
        let mut untrusted = files
            .iter()
            .filter(|file| {
                file.downloads.iter().any(|url| {
                    url.scheme() != "https" || url.host_str() != Some("cdn.modrinth.com")
                })
            })
            .map(|file| file.path.clone())
            .collect::<Vec<_>>();
        let downloads_untrusted = !untrusted.is_empty();
        let local_approval =
            !interactive && !install.remote && install.allow_bundled_mods == Some(true);
        if !local_approval {
            untrusted.extend(
                overrides
                    .iter()
                    .filter(|path| {
                        path.split_once('/')
                            .is_some_and(|(dir, _)| dir.eq_ignore_ascii_case("mods"))
                    })
                    .cloned(),
            );
        }
        if install.source == super::ModrinthSource::Import && !untrusted.is_empty() {
            if interactive {
                untrusted.sort();
                self.pack_selection(crate::PackPromptKind::Trust, &untrusted, cancel)?;
            } else if !downloads_untrusted
                && !install.remote
                && install.allow_bundled_mods == Some(false)
            {
                return Err("BUNDLED_MODS_CONFIRMATION_REQUIRED".into());
            } else {
                return Err(TRUST.into());
            }
        }
        profile::save(path, components)?;
        let mut config = Config::new();
        for (key, value) in [
            ("ManagedPack", "true"),
            ("ManagedPackType", "modrinth"),
            ("ManagedPackID", install.project_id),
            (
                "ManagedPackName",
                index["name"].as_str().unwrap_or_default(),
            ),
            ("ManagedPackVersionID", install.version_id),
            (
                "ManagedPackVersionName",
                index["versionId"].as_str().unwrap_or_default(),
            ),
        ] {
            config.insert(key.into(), value.into());
        }
        write_config(&path.join("instance.cfg"), &config)?;
        if !files.is_empty() {
            self.download_dependencies(&files, &game, cancel)?;
            self.modrinth_pack_metadata(
                &game,
                files
                    .iter()
                    .map(|file| (file.path.as_str(), file.hash.as_str())),
                cancel,
            )
            .map_err(|error| {
                if self.stopping() || cancel() {
                    CANCELLED.to_owned()
                } else {
                    error
                }
            })?;
        }
        let hashes = override_hashes(&game, &overrides, cancel)?;
        write_atomic(
            &history.join("override-hashes.json"),
            &serde_json::to_vec(&hashes).unwrap(),
        )?;
        Ok(reused)
    }
}

#[cfg(test)]
#[test]
fn cancelled_import_interrupts_a_stalled_body_and_discards_the_partial_file() {
    use std::{
        net::TcpListener,
        sync::atomic::{AtomicBool, Ordering},
    };
    let root = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(root.path().join("data"), root.path().to_owned()).unwrap();
    engine
        .settings_update(crate::Config::from([("RequestTimeout".into(), "0".into())]))
        .unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = Url::parse(&format!("http://{}/pack", server.local_addr().unwrap())).unwrap();
    let cancel = AtomicBool::new(false);
    let game = root.path().join("game");
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let (mut stream, _) = server.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = [0; 4096];
            assert!(stream.read(&mut request).unwrap() > 0);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10000\r\n\r\npartial")
                .unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while fs::read_dir(&game).is_err() || fs::read_dir(&game).unwrap().next().is_none() {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
            cancel.store(true, Ordering::Release);
            assert_eq!(stream.read(&mut request).unwrap(), 0);
        });
        let file = Dependency {
            path: "test.jar".into(),
            hash: "0".repeat(128),
            downloads: vec![url],
            optional: false,
        };
        let error = engine
            .download_dependencies(&[file], &game, &|| cancel.load(Ordering::Acquire))
            .unwrap_err();
        assert_eq!(error, CANCELLED);
        assert!(fs::read_dir(&game).unwrap().next().is_none());
    });
}

#[cfg(test)]
#[test]
fn mirror_retries_skip_404_and_release_failed_integrity_reservations() {
    use std::{net::TcpListener, time::Instant};
    let root = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(root.path().join("data"), root.path().to_owned()).unwrap();
    engine
        .settings_update(crate::Config::from([
            ("NumberOfConcurrentDownloads".into(), "1".into()),
            ("NetworkRetryLimit".into(), "1".into()),
        ]))
        .unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let url = |name: &str| {
        Url::parse(&format!("http://{}/{name}", server.local_addr().unwrap())).unwrap()
    };
    let file = Dependency {
        path: "mods/fixture.jar".into(),
        hash: hex::encode(Sha512::digest(b"good")),
        downloads: vec![url("missing"), url("retry"), url("missing"), url("backup")],
        optional: false,
    };
    let game = root.path().join("game");
    let agent = engine.http().unwrap();
    let budget = Budget::new(4);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let deadline = Instant::now() + Duration::from_secs(3);
            for (path, status, body) in [
                ("missing", "404 Not Found", ""),
                ("retry", "200 OK", "bad!"),
                ("backup", "503 Busy", ""),
                ("retry", "200 OK", "good"),
            ] {
                let mut stream = loop {
                    match server.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error)
                            if error.kind() == std::io::ErrorKind::WouldBlock
                                && Instant::now() < deadline =>
                        {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Err(error) => panic!("Expected request for {path}: {error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut request = [0; 4096];
                let mut size = 0;
                while !request[..size].windows(4).any(|bytes| bytes == b"\r\n\r\n") {
                    let count = stream.read(&mut request[size..]).unwrap();
                    assert!(count > 0);
                    size += count;
                }
                assert!(request[..size].starts_with(format!("GET /{path} ").as_bytes()));
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        pack::download(
            &engine,
            vec![file.downloads.iter().collect()],
            false,
            &|| false,
            |mirrors, stop| fetch(&agent, &file, mirrors, &game, &budget, stop),
        )
        .unwrap();
    });
    assert_eq!(fs::read(game.join(&file.path)).unwrap(), b"good");
    assert_eq!(fs::read_dir(game.join("mods")).unwrap().count(), 1);
    assert_eq!(budget.lock().unwrap().available, 0);
}

#[cfg(test)]
#[test]
fn simultaneous_reservations_cannot_exceed_the_shared_limit() {
    let budget = Budget::new(5);
    let mut first = Reservation {
        budget: &budget,
        size: 0,
    };
    let mut second = Reservation {
        budget: &budget,
        size: 0,
    };
    assert!(first.reserve(4).is_ok());
    assert!(matches!(second.reserve(2), Err(Failure::Retry(_))));
    assert_eq!(budget.lock().unwrap().available, 1);
    drop(first);
    assert!(second.reserve(5).is_ok());
    assert!(matches!(second.reserve(1), Err(Failure::Terminal(_))));
    drop(second);
    assert_eq!(budget.lock().unwrap().available, 5);
    let mut committed = Reservation {
        budget: &budget,
        size: 0,
    };
    committed.reserve(4).unwrap();
    committed.commit();
    let mut another = Reservation {
        budget: &budget,
        size: 0,
    };
    assert!(matches!(another.reserve(2), Err(Failure::Terminal(_))));
}

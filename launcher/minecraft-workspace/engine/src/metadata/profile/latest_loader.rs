use super::*;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    time::{Duration, Instant, SystemTime},
};

const MC: &str = "net.minecraft";
const OLD: &str = "1.20.1";
const NEW: &str = "1.21.1";

fn catalog(uid: &str, versions: Value) -> String {
    json!({"formatVersion":1,"uid":uid,"versions":versions}).to_string()
}

fn loader_entry(version: &str, minecraft: &str) -> Value {
    json!({
        "version":version,"releaseTime":"2024-01-01T00:00:00Z",
        "requires":[{"uid":MC,"equals":minecraft}]
    })
}

fn cached_file(path: &Path, bytes: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
    fs::File::open(path)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(7200))
        .unwrap();
}

fn serve<const N: usize>(routes: [(String, String); N]) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        for (path, body) in routes {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("Expected a request for {path}: {error}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut head).unwrap(), 0);
            }
            assert!(head.starts_with(&format!("GET /{path} ")));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    (url, server)
}

struct Fixture {
    _temp: tempfile::TempDir,
    engine: Engine,
    path: std::path::PathBuf,
    loader: std::path::PathBuf,
}

impl Fixture {
    fn new(uid: &str, disabled: bool) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let data = home.join("data");
        let (engine, _) = Engine::open(data.clone(), home).unwrap();
        let path = data.join("instances/Fixture");
        let mc = data.join("meta/net.minecraft");
        let loader = data.join("meta").join(uid);
        let old = loader_entry("old", OLD);
        cached_file(
            &mc.join("index.json"),
            &catalog(
                MC,
                json!([{
                    "version":OLD,"type":"release","releaseTime":"2024-01-01T00:00:00Z"
                }]),
            ),
        );
        cached_file(&loader.join("index.json"), &catalog(uid, json!([old])));
        for version in [OLD, NEW] {
            cached_file(
                &mc.join(format!("{version}.json")),
                &json!({
                    "uid":MC,"formatVersion":1,"version":version
                })
                .to_string(),
            );
        }
        for (version, minecraft) in [("old", OLD), ("recommended", NEW)] {
            cached_file(&loader.join(format!("{version}.json")), &json!({
                "uid":uid,"formatVersion":1,"version":version,"requires":loader_entry(version, minecraft)["requires"]
            }).to_string());
        }
        cached_file(&path.join("mmc-pack.json"), &json!({"formatVersion":1,"components":[
            {"uid":MC,"important":true,"version":OLD,"cachedVersion":OLD},
            {"uid":uid,"version":"old","cachedVersion":"old","cachedRequires":old["requires"],"disabled":disabled}
        ]}).to_string());
        Self {
            _temp: temp,
            engine,
            path,
            loader,
        }
    }

    fn serve_catalogs(
        &self,
        uid: &str,
        latest_loader: &str,
        hash: &str,
    ) -> std::thread::JoinHandle<()> {
        let latest_mc = catalog(
            MC,
            json!([{
                "version":NEW,"type":"release","releaseTime":"2025-01-01T00:00:00Z"
            }]),
        );
        let packages = json!({"formatVersion":1,"packages":[
            {"uid":MC,"sha256":hex::encode(Sha256::digest(&latest_mc))},
            {"uid":uid,"sha256":hash}
        ]});
        let (url, server) = serve([
            ("index.json".into(), packages.to_string()),
            (format!("{MC}/index.json"), latest_mc),
            (format!("{uid}/index.json"), latest_loader.to_owned()),
        ]);
        crate::write_config(
            &self.engine.data.join("sheeplauncher.cfg"),
            &crate::Config::from([
                ("MetaURLOverride".into(), url),
                ("RequestTimeout".into(), "5".into()),
            ]),
        )
        .unwrap();
        server
    }

    fn restart(&self) -> Engine {
        Engine::open(self.engine.data.clone(), self.engine.home.clone())
            .unwrap()
            .0
    }
}

#[test]
fn picker_repairs_corrupt_loader_index_and_reuses_validated_cache() {
    let uid = "net.fabricmc.fabric-loader";
    let fixture = Fixture::new(uid, false);
    let engine = &fixture.engine;
    let index = fixture.loader.join("index.json");
    let valid = catalog(uid, json!([loader_entry("0.16.14", OLD)]));
    let packages = json!({"formatVersion":1,"packages":[
        {"uid":uid, "sha256":hex::encode(Sha256::digest(&valid))}
    ]});
    fs::write(engine.data.join("meta/index.json"), "{").unwrap();
    fs::write(&index, "{").unwrap();
    let (url, server) = serve([
        ("index.json".into(), packages.to_string()),
        (format!("{uid}/index.json"), valid.clone()),
        ("index.json".into(), packages.to_string()),
        (format!("{uid}/index.json"), valid.clone()),
    ]);
    crate::write_config(
        &engine.data.join("sheeplauncher.cfg"),
        &crate::Config::from([
            ("MetaURLOverride".into(), url),
            ("RequestTimeout".into(), "5".into()),
        ]),
    )
    .unwrap();
    assert_eq!(
        engine
            .metadata_list_cancellable(uid, false, &|| true)
            .unwrap_err(),
        "Aborted"
    );
    assert_eq!(fs::read_to_string(&index).unwrap(), "{");
    let choices = engine.component_catalog(uid, OLD, false).unwrap();
    assert_eq!(choices[0].version, "0.16.14");
    assert_eq!(fs::read_to_string(&index).unwrap(), valid);
    // A first visit to a loader may have only a malformed, recent parent.
    fs::remove_file(&index).unwrap();
    let parent = engine.data.join("meta/index.json");
    fs::write(&parent, r#"{"formatVersion":1,"packages":false}"#).unwrap();
    assert_eq!(
        engine.component_catalog(uid, OLD, false).unwrap()[0].version,
        "0.16.14"
    );
    server.join().unwrap();
    assert_eq!(fs::read_to_string(&parent).unwrap(), packages.to_string());
    assert_eq!(fs::read_to_string(&index).unwrap(), valid);
    assert_eq!(
        fixture
            .restart()
            .component_catalog(uid, OLD, false)
            .unwrap()[0]
            .version,
        "0.16.14"
    );
    // A structurally invalid cache also needs recovery. A failed repair
    // must not replace the local file with an unverified response.
    fs::write(&index, "{}").unwrap();
    assert!(engine.component_catalog(uid, OLD, false).is_err());
    assert_eq!(fs::read_to_string(&index).unwrap(), "{}");
}

#[test]
fn online_launch_repairs_a_damaged_index_and_version_before_offline_retry() {
    let fixture = Fixture::new("net.minecraftforge", false);
    let engine = &fixture.engine;
    let directory = engine.data.join("meta").join(MC);
    let index = directory.join("index.json");
    let version = directory.join(format!("{OLD}.json"));
    let original = fs::read_to_string(&version).unwrap();
    let catalog = catalog(
        MC,
        json!([{
            "version":OLD, "releaseTime":"2024-01-01T00:00:00Z",
            "sha256":hex::encode(Sha256::digest(&original))
        }]),
    );
    let packages = json!({"formatVersion":1,"packages":[
        {"uid":MC,"sha256":hex::encode(Sha256::digest(&catalog))}
    ]});
    fs::write(&index, "{").unwrap();
    fs::write(&version, "damaged").unwrap();
    let (url, server) = serve([
        ("index.json".into(), packages.to_string()),
        (format!("{MC}/index.json"), catalog.clone()),
        (format!("{MC}/{OLD}.json"), original.clone()),
    ]);
    crate::write_config(
        &engine.data.join("sheeplauncher.cfg"),
        &crate::Config::from([
            ("MetaURLOverride".into(), url),
            ("RequestTimeout".into(), "5".into()),
        ]),
    )
    .unwrap();
    assert_eq!(
        engine.metadata_version(MC, OLD, true).unwrap_err(),
        crate::metadata::OFFLINE_METADATA_ERROR
    );
    assert_eq!(fs::read_to_string(&index).unwrap(), "{");
    assert_eq!(fs::read_to_string(&version).unwrap(), "damaged");
    let online = engine.metadata_version(MC, OLD, false).unwrap();
    server.join().unwrap();
    assert_eq!(fs::read_to_string(index).unwrap(), catalog);
    assert_eq!(fs::read_to_string(version).unwrap(), original);
    assert_eq!(
        fixture.restart().metadata_version(MC, OLD, true).unwrap(),
        online
    );
}

#[test]
fn compatible_versions_prefer_recommendations_then_releases_then_newest() {
    use crate::metadata::compatible_component;

    let mut release = loader_entry("release", NEW);
    release["type"] = json!("release");
    let mut newer = loader_entry("snapshot", NEW);
    newer["type"] = json!("snapshot");
    newer["releaseTime"] = json!("2025-01-01T00:00:00Z");
    let mut wrong = loader_entry("wrong", OLD);
    wrong["recommended"] = json!(true);
    let mut list = json!({"versions":[wrong, newer, release]});
    assert_eq!(compatible_component(&list, NEW), Some("release"));
    list["versions"][1]["recommended"] = json!(true);
    assert_eq!(compatible_component(&list, NEW), Some("snapshot"));
    list["versions"][1]["recommended"] = json!(false);
    list["versions"][2]["type"] = json!("snapshot");
    assert_eq!(compatible_component(&list, NEW), Some("snapshot"));
    assert_eq!(compatible_component(&list, "unlisted"), None);
}

#[test]
fn latest_loader_checks_parent_hash_before_saving_and_resolves_after_restart() {
    for (uid, disabled, has_hash, damaged) in [
        ("net.minecraftforge", false, true, false),
        ("net.neoforged", true, true, false),
        ("net.minecraftforge", false, false, false),
        ("net.minecraftforge", false, true, true),
        ("net.fabricmc.intermediary", false, true, false),
        ("org.quiltmc.hashed", false, true, false),
    ] {
        let fixture = Fixture::new(uid, disabled);
        if uid == "org.quiltmc.hashed" {
            let file = fixture.path.join("mmc-pack.json");
            let mut manifest = document(&file).unwrap();
            manifest["components"][1]
                .as_object_mut()
                .unwrap()
                .remove("cachedRequires");
            fs::write(&file, manifest.to_string()).unwrap();
        }
        if damaged {
            cached_file(&fixture.loader.join("index.json"), "{");
        }
        let mut recommended = loader_entry("recommended", NEW);
        recommended["recommended"] = json!(true);
        let mut newer = loader_entry("newer", NEW);
        newer["releaseTime"] = json!("2025-01-01T00:00:00Z");
        let latest_loader = catalog(uid, json!([loader_entry("old", OLD), recommended, newer]));
        let hash = if has_hash {
            hex::encode(Sha256::digest(&latest_loader))
        } else {
            String::new()
        };
        let server = fixture.serve_catalogs(uid, &latest_loader, &hash);
        assert!(
            fixture
                .engine
                .update_latest_minecraft(&fixture.path, true)
                .unwrap()
        );
        server.join().unwrap();
        assert_eq!(
            fs::read_to_string(fixture.loader.join("index.json")).unwrap(),
            latest_loader
        );
        let saved = fixture
            .engine
            .resolve_profile(&fixture.path, false)
            .unwrap();
        assert_eq!(saved["components"][0]["cachedVersion"], NEW);
        assert_eq!(saved["components"][1]["cachedVersion"], "recommended");
        assert_eq!(saved["components"][1]["disabled"], disabled);
        let restarted = fixture.restart();
        assert!(
            !restarted
                .update_latest_minecraft(&fixture.path, true)
                .unwrap()
        );
        assert_eq!(
            restarted.resolve_profile(&fixture.path, false).unwrap(),
            saved
        );
        assert_eq!(
            restarted.resolve_profile(&fixture.path, true).unwrap(),
            saved
        );
    }
}

#[test]
fn a_minecraft_override_appearing_during_upgrade_preserves_both_user_files() {
    let uid = "net.minecraftforge";
    let fixture = Fixture::new(uid, false);
    let pack = fixture.path.join("mmc-pack.json");
    let before = fs::read(&pack).unwrap();
    let index = fixture.loader.join("index.json");
    let latest = catalog(uid, json!([loader_entry("recommended", NEW)]));
    let hash = hex::encode(Sha256::digest(&latest));
    let server = fixture.serve_catalogs(uid, &latest, &hash);
    let patch = fixture.path.join("patches/net.minecraft.json");
    let custom = json!({"uid":MC,"version":OLD,"name":"User override"}).to_string();
    let result = fixture.engine.update_latest_minecraft_cancellable(
        &fixture.path,
        true,
        &|| {
            if !patch.exists() && fs::read_to_string(&index).ok().as_ref() == Some(&latest) {
                cached_file(&patch, &custom);
            }
            false
        },
        std::convert::identity,
    );
    server.join().unwrap();
    assert_eq!(fs::read_to_string(&patch).unwrap(), custom);
    assert!(matches!(result, Err(reason) if reason.contains("changed while reloading")));
    assert_eq!(fs::read(&pack).unwrap(), before);
    assert!(
        !fixture
            .restart()
            .update_latest_minecraft(&fixture.path, true)
            .unwrap()
    );
    assert_eq!(fs::read(&pack).unwrap(), before);
}

#[test]
fn cancellation_at_the_end_of_override_verification_discards_the_staged_profile() {
    let fixture = Fixture::new("net.minecraftforge", false);
    let file = fixture.path.join("mmc-pack.json");
    let mut profile = document(&file).unwrap();
    profile["components"][0]["cachedName"] = json!("stale");
    let original = profile.to_string();
    fs::write(&file, &original).unwrap();
    let staged = || {
        fs::read_dir(&fixture.path).unwrap().any(|item| {
            item.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".sheep-document-")
        })
    };
    let checked = std::cell::Cell::new(0);
    let cancelled = || {
        if staged() {
            checked.set(checked.get() + 1);
        }
        checked.get() > profile["components"].as_array().unwrap().len()
    };
    let result = fixture
        .engine
        .profile_cancellable(&fixture.path, true, &cancelled);
    assert!(matches!(result, Err(reason) if reason == "Aborted"));
    assert!(!staged());
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    fixture.engine.resolve_profile(&fixture.path, true).unwrap();
    assert!(
        document(&file).unwrap()["components"][0]
            .get("cachedName")
            .is_none()
    );
}

#[test]
fn excessive_component_counts_fail_before_inspecting_overrides() {
    let fixture = Fixture::new("net.minecraftforge", false);
    let file = fixture.path.join("mmc-pack.json");
    let mut profile = document(&file).unwrap();
    let entries = profile["components"].as_array_mut().unwrap();
    entries.extend((2..257).map(|i| json!({"uid":format!("part.{i}"),"version":"one"})));
    fs::create_dir_all(fixture.path.join("patches/net.minecraft.json")).unwrap();
    let original = profile.to_string();
    fs::write(&file, &original).unwrap();
    for result in [
        fixture
            .engine
            .resolve_profile(&fixture.path, true)
            .map(|_| ()),
        fixture
            .engine
            .update_latest_minecraft(&fixture.path, true)
            .map(|_| ()),
    ] {
        assert!(
            result
                .unwrap_err()
                .contains("Could not resolve the instance components")
        );
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
}

#[test]
fn an_existing_override_stays_bound_to_its_file_and_contents() {
    let uid = "net.minecraftforge";
    let fixture = Fixture::new(uid, false);
    let patch = fixture.path.join("patches/net.minecraft.json");
    let data = json!({"uid":MC,"version":OLD}).to_string();
    cached_file(&patch, &data);
    let rows = [json!({"uid":MC})];
    let observe =
        || OverrideRevisions::capture(&fixture.engine, &fixture.path, &rows, &|| false).unwrap();
    let original = observe();
    assert!(original.has_override(MC));
    assert!(original.current().unwrap());
    fs::write(&patch, data.replace(OLD, NEW)).unwrap();
    assert!(!original.current().unwrap());
    let changed = observe();
    let replacement = patch.with_extension("new");
    fs::copy(&patch, &replacement).unwrap();
    fs::rename(&replacement, &patch).unwrap();
    assert!(!changed.current().unwrap());
    let replaced = observe();
    fs::remove_file(&patch).unwrap();
    assert!(!replaced.current().unwrap());
    assert!(!observe().has_override(MC));
}

#[test]
fn failed_latest_loader_keeps_the_original_profile_and_can_resolve_again() {
    for uid in ["net.minecraftforge", "net.fabricmc.intermediary"] {
        for (versions, bad_hash, expected) in [
            (
                json!([loader_entry("old", OLD)]),
                false,
                "No compatible version",
            ),
            (
                json!([loader_entry("recommended", NEW)]),
                true,
                "checksum mismatch",
            ),
            (
                json!([loader_entry("old", NEW)]),
                false,
                "incompatible with Minecraft",
            ),
        ] {
            let fixture = Fixture::new(uid, false);
            let pack = fixture.path.join("mmc-pack.json");
            let before = fs::read(&pack).unwrap();
            let index = fixture.loader.join("index.json");
            let cached = fs::read(&index).unwrap();
            let latest_loader = format!("{}\n", catalog(uid, versions));
            let hash = if bad_hash {
                "0".repeat(64)
            } else {
                hex::encode(Sha256::digest(&latest_loader))
            };
            let server = fixture.serve_catalogs(uid, &latest_loader, &hash);
            let error = fixture
                .engine
                .update_latest_minecraft(&fixture.path, true)
                .unwrap_err();
            assert!(error.contains(expected), "{error}");
            server.join().unwrap();
            assert_eq!(fs::read(&pack).unwrap(), before);
            if bad_hash {
                assert_eq!(fs::read(&index).unwrap(), cached);
            }
            let restarted = fixture.restart();
            let saved = restarted.resolve_profile(&fixture.path, true).unwrap();
            assert_eq!(saved["components"][0]["version"], OLD);
            assert_eq!(saved["components"][1]["version"], "old");
            assert_eq!(
                restarted.resolve_profile(&fixture.path, true).unwrap(),
                saved
            );
        }
    }
}

#[test]
fn offline_migration_does_not_replace_a_custom_component_or_fetch_missing_builds() {
    for uid in ["net.minecraftforge", "org.quiltmc.hashed"] {
        let fixture = Fixture::new(uid, false);
        let pack = fixture.path.join("mmc-pack.json");
        let mut manifest = document(&pack).unwrap();
        manifest["components"][0]["version"] = json!(NEW);
        let before = manifest.to_string();
        fs::write(&pack, &before).unwrap();
        let error = fixture
            .engine
            .resolve_profile(&fixture.path, true)
            .unwrap_err();
        assert!(error.contains("No compatible version"), "{error}");
        assert_eq!(fs::read_to_string(&pack).unwrap(), before);

        let patch = fixture.path.join(format!("patches/{uid}.json"));
        let custom = json!({"uid":uid,"version":"old","mcVersion":OLD}).to_string();
        cached_file(&patch, &custom);
        let error = fixture
            .engine
            .resolve_profile(&fixture.path, true)
            .unwrap_err();
        assert!(error.contains("override is incompatible"), "{error}");
        assert_eq!(fs::read_to_string(&pack).unwrap(), before);
        assert_eq!(fs::read_to_string(&patch).unwrap(), custom);

        let compatible = json!({"uid":uid,"version":"old","mcVersion":NEW}).to_string();
        fs::write(&patch, &compatible).unwrap();
        let saved = fixture.engine.resolve_profile(&fixture.path, true).unwrap();
        assert_eq!(saved["components"][1]["version"], "old");
        assert_eq!(fs::read_to_string(&patch).unwrap(), compatible);
        assert_eq!(
            fixture
                .restart()
                .resolve_profile(&fixture.path, true)
                .unwrap(),
            saved
        );
    }
}

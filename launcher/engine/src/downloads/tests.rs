use super::*;
use crate::platform_fs::{MetadataExt, Snapshot};

pub(super) fn catalog<'a>(engine: &'a Engine, kind: &'static str) -> Catalog<'a> {
    let root = engine.data.join("instances/Seed");
    let folder = root.join("minecraft/mods");
    fs::create_dir_all(&folder).unwrap();
    if !root.join("instance.cfg").exists() {
        fs::write(
            root.join("instance.cfg"),
            "InstanceType=OneSix\nuuid=original\n",
        )
        .unwrap();
    }
    Catalog {
        engine,
        _lock: None,
        missing_loader: false,
        instance: "Seed".into(),
        identity: instance_identity(&root).unwrap(),
        folder_identity: Some(folder_identity(&root, &folder).unwrap()),
        root,
        folder,
        world_identity: String::new(),
        section: "mods".into(),
        kind,
        game: "1.21.1".into(),
        loaders: vec!["fabric".into()],
        releases: vec!["release".into()],
        dependencies: true,
        metadata: true,
        updating: false,
        resource: None,
    }
}

pub(super) fn download_target(engine: &Engine, section: &str) -> Target {
    let local = catalog(engine, "mod");
    fs::write(
        local.root.join("mmc-pack.json"),
        json!({
            "formatVersion": 1,
            "components": [
                {"uid": "net.minecraft", "version": "1.21.1"},
                {"uid": "net.fabricmc.fabric-loader", "version": "0.16.0"},
            ]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        local.root.join("instance.cfg"),
        "InstanceType=OneSix\nuuid=original\nGlobalDataPacksEnabled=true\nGlobalDataPacksPath=saves/shared/packs\n",
    ).unwrap();
    Target {
        instance_id: "Seed".into(),
        section: section.into(),
        world: None,
    }
}

fn download_fixture(
    target: &Catalog<'_>,
    filename: &str,
    source: Option<&Source>,
    during_download: impl FnOnce() + Send,
) -> Reply<Installed> {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/fixture", listener.local_addr().unwrap());
    let item = Resource {
        project: json!({"title":"Fixture","slug":"fixture"}),
        version: json!({"project_id":"fixture","id":"one"}),
        file: json!({"filename":filename,"url":url}),
        hash: hex::encode(sha2::Sha512::digest(b"fixture")),
        hash_type: "sha512",
    };
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            assert!(stream.read(&mut request).unwrap() > 0);
            during_download();
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nfixture",
                )
                .unwrap();
        });
        target.publish(&[item], &[], &[], source)
    })
}

#[test]
fn global_packs_under_saves_install_and_identify_without_a_world() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let target = download_target(&engine, "datapacks");
    let install = engine.download_catalog(&target, Purpose::Search).unwrap();
    let expected = install.root.join("minecraft/saves/shared/packs");
    assert_eq!(install.folder, expected);
    assert!(!expected.exists());
    download_fixture(&install, "fixture.zip", None, || {}).unwrap();
    assert_eq!(fs::read(expected.join("fixture.zip")).unwrap(), b"fixture");
    assert!(!expected.join(".index").exists());
    assert!(!install.root.join("minecraft/datapacks").exists());
    let identify = engine
        .download_catalog(&target, Purpose::Identify("fixture.zip"))
        .unwrap();
    assert_eq!(identify.directory(false).unwrap(), expected);
    assert_eq!(
        identify
            .identify(
                &FileSelection {
                    id: "fixture.zip".into(),
                    revision: crate::content::revision(
                        &expected.join("fixture.zip").snapshot().unwrap()
                    ),
                },
                Some(&"0".repeat(128))
            )
            .err()
            .unwrap(),
        "The selected file is unreadable or has changed. Check its version again."
    );
}

#[test]
fn approval_and_publication_reject_swapped_mods_and_world_pack_folders() {
    for section in ["mods", "datapacks"] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let mut target = download_target(&engine, section);
        let filename = if section == "mods" {
            "fixture.jar"
        } else {
            "fixture.zip"
        };
        if section == "datapacks" {
            let world = engine.data.join("instances/Seed/minecraft/saves/Canopy");
            fs::create_dir_all(world.join("datapacks")).unwrap();
            fs::write(world.join("level.dat"), b"fixture").unwrap();
            let stat = world.snapshot().unwrap();
            target.world = Some(World {
                name: "Canopy".into(),
                identity: format!("{}:{}", stat.dev(), stat.ino()),
            });
        }
        let before = engine.download_catalog(&target, Purpose::Search).unwrap();
        let folder = &before.folder;
        let swap = |name: &str| {
            fs::rename(folder, before.root.join(name)).unwrap();
            fs::create_dir(folder).unwrap();
            fs::write(folder.join("keep"), b"local").unwrap();
        };
        swap("reviewed");
        let after = engine.download_catalog(&target, Purpose::Search).unwrap();
        assert_ne!(before.destination(), after.destination());
        assert!(before.directory(true).is_err());
        let error = download_fixture(&after, filename, None, || swap("downloading")).unwrap_err();
        assert!(error.contains("Could not install"));
        assert_eq!(fs::read(folder.join("keep")).unwrap(), b"local");
        for path in [
            folder.clone(),
            before.root.join("reviewed"),
            before.root.join("downloading"),
        ] {
            assert!(!path.join(filename).exists());
        }
    }
}

#[test]
fn missing_destinations_are_created_only_if_the_approved_path_stays_missing() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let target = download_target(&engine, "datapacks");
    let missing = engine.download_catalog(&target, Purpose::Search).unwrap();
    let parent = missing.folder.parent().unwrap();
    fs::create_dir_all(parent).unwrap();
    let nested = engine.download_catalog(&target, Purpose::Search).unwrap();
    assert_ne!(missing.destination(), nested.destination());
    assert!(missing.directory(true).is_err());
    fs::rename(parent, missing.root.join("old")).unwrap();
    fs::create_dir(parent).unwrap();
    assert!(nested.directory(true).is_err());
    let current = engine.download_catalog(&target, Purpose::Search).unwrap();
    fs::create_dir(&current.folder).unwrap();
    fs::write(current.folder.join("keep"), b"local").unwrap();
    assert!(current.directory(true).is_err());
    let existing = engine.download_catalog(&target, Purpose::Search).unwrap();
    assert_ne!(current.destination(), existing.destination());
    assert_eq!(fs::read(current.folder.join("keep")).unwrap(), b"local");
    fs::remove_dir_all(&current.folder).unwrap();
    assert!(existing.directory(true).is_err());
    assert!(!current.folder.exists());
    assert_eq!(current.directory(true).unwrap(), current.folder);
}

#[test]
fn typed_operations_keep_loader_world_and_update_guards() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let local = catalog(&engine, "mod");
    let profile = local.root.join("mmc-pack.json");
    fs::write(
        &profile,
        json!({"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"}]})
            .to_string(),
    )
    .unwrap();
    let target = Target {
        instance_id: "Seed".into(),
        section: "mods".into(),
        world: None,
    };
    let search = engine
        .instances_download_search(Search {
            target: target.clone(),
            query: String::new(),
            offset: 0,
            sort: "relevance",
            filters: SearchFilters::default(),
        })
        .unwrap();
    assert!(search.missing_loader && search.projects.is_empty());
    let file = || FileSelection {
        id: "fixture.jar".into(),
        revision: local
            .folder
            .join("fixture.jar")
            .snapshot()
            .map(|meta| crate::content::revision(&meta))
            .unwrap_or_default(),
    };
    let check = |target: Target| Check {
        target,
        file: file(),
        channel: "configured".into(),
        check_locked_availability: false,
    };
    assert_eq!(
        engine
            .instances_download_check(check(target.clone()))
            .err()
            .unwrap(),
        "Select a supported mod loader before checking for mod updates."
    );
    let fabric = json!({
        "formatVersion": 1,
        "components": [
            {"uid": "net.minecraft", "version": "1.21.1"},
            {"uid": "net.fabricmc.fabric-loader", "version": "0.16.0"},
        ]
    });
    fs::write(&profile, fabric.to_string()).unwrap();
    fs::write(local.folder.join("fixture.jar"), b"fixture").unwrap();
    fs::write(
        local.root.join("instance.cfg"),
        "InstanceType=OneSix\nuuid=original\nSheepModUpdateLocks={\"fixture.jar\":true}\n",
    )
    .unwrap();
    assert!(matches!(
        engine.instances_download_check(check(target.clone())),
        Ok(Outcome::Locked)
    ));
    let replacement = Review {
        target: target.clone(),
        selection: Selection::Replace {
            version: VersionRef {
                project_id: "fixture".into(),
                version_id: "new".into(),
            },
            source: Source {
                file: file(),
                sha512: "0".repeat(128),
            },
            channel: Some("configured".into()),
        },
    };
    assert_eq!(
        engine.instances_download_review(replacement).unwrap_err(),
        "Updates are locked for this resource."
    );
    let mut world_target = target.clone();
    world_target.world = Some(World {
        name: "Canopy".into(),
        identity: "stale".into(),
    });
    assert!(
        engine
            .instances_download_check(check(world_target.clone()))
            .is_err()
    );
    world_target.section = "datapacks".into();
    let world = local.root.join("minecraft/saves/Canopy");
    fs::create_dir_all(world.join("datapacks")).unwrap();
    fs::write(world.join("level.dat"), b"fixture").unwrap();
    assert_eq!(
        engine
            .instances_download_identify(Identify {
                target: world_target,
                file: FileSelection {
                    id: "fixture.zip".into(),
                    revision: String::new()
                },
            })
            .err()
            .unwrap(),
        "The selected world changed."
    );
    for section in ["coremods", "nilmods"] {
        let mut unsupported = target.clone();
        unsupported.section = section.into();
        assert_eq!(
            engine
                .instances_download_check(check(unsupported))
                .err()
                .unwrap(),
            "Choose a supported instance content type."
        );
    }
}

#[test]
fn download_approval_cannot_move_to_a_replacement_instance() {
    for directory in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let target = catalog(&engine, "mod");
        let _lock = engine.lock_instance("Seed").unwrap();
        target.recheck_instance().unwrap();
        let approval = target.destination();
        let config = target.root.join("instance.cfg");
        if directory {
            let previous = target.root.with_file_name("Previous");
            fs::rename(&target.root, &previous).unwrap();
            fs::create_dir_all(&target.folder).unwrap();
            fs::copy(previous.join("instance.cfg"), &config).unwrap();
        } else {
            fs::write(&config, "InstanceType=OneSix\nuuid=replacement\n").unwrap();
        }
        assert_ne!(approval, catalog(&engine, "mod").destination());
        let item = Resource {
            project: json!({"title":"Sample"}),
            version: json!({"project_id":"sample","id":"one"}),
            file: json!({"filename":"example.jar"}),
            hash: "0".repeat(128),
            hash_type: "sha512",
        };
        assert_eq!(
            target.publish(&[item], &[], &[], None).unwrap_err(),
            INSTANCE_CHANGED
        );
        assert_eq!(fs::read_dir(&target.folder).unwrap().count(), 0);
        assert!(!fs::read_dir(&target.root).unwrap().flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".sheep-install-")
        }));
    }
}

#[test]
fn game_folder_changes_invalidate_world_and_mod_download_destinations() {
    for original in ["minecraft", ".minecraft"] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let mut target = catalog(&engine, "datapack");
        let visible = target.root.join("minecraft");
        let hidden = target.root.join(".minecraft");
        if original == ".minecraft" {
            fs::rename(&visible, &hidden).unwrap();
        }
        let active = target.root.join(original);
        let world = active.join("saves/Canopy");
        fs::create_dir_all(&world).unwrap();
        fs::write(world.join("level.dat"), b"fixture").unwrap();
        let stat = world.snapshot().unwrap();
        target.world_identity = format!("{}:{}", stat.dev(), stat.ino());
        target.folder = world.join("datapacks");
        target.folder_identity = Some(folder_identity(&target.root, &target.folder).unwrap());
        assert!(target.recheck_instance().is_ok());
        fs::rename(&world, target.root.join("held")).unwrap();
        if original == ".minecraft" {
            fs::create_dir(&visible).unwrap();
        } else {
            fs::rename(&visible, &hidden).unwrap();
        }
        assert_eq!(target.directory(true).unwrap_err(), INSTANCE_CHANGED);
        assert!(!visible.join("saves/Canopy").exists());
        assert!(!hidden.join("saves/Canopy").exists());
        target.world_identity.clear();
        target.kind = "mod";
        target.folder = active.join("mods");
        assert_eq!(target.directory(true).unwrap_err(), INSTANCE_CHANGED);
        if original == "minecraft" {
            fs::create_dir(&visible).unwrap();
            assert_eq!(target.directory(true).unwrap_err(), INSTANCE_CHANGED);
            assert!(!target.folder.exists());
        }
    }
}

#[test]
fn world_download_refuses_replaced_world_and_linked_destination() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let mut target = catalog(&engine, "datapack");
    let world = target.root.join("minecraft/saves/Canopy");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat"), b"fixture").unwrap();
    let stat = world.snapshot().unwrap();
    target.world_identity = format!("{}:{}", stat.dev(), stat.ino());
    target.folder = world.join("datapacks");
    target.folder_identity = Some(folder_identity(&target.root, &target.folder).unwrap());
    let held = target.root.join("held");
    fs::rename(&world, &held).unwrap();
    assert!(target.directory(true).is_err());
    assert!(!world.exists());
    fs::create_dir(&world).unwrap();
    fs::write(world.join("level.dat"), b"fixture").unwrap();
    assert!(target.directory(true).is_err());
    assert!(!target.folder.exists());
    fs::remove_dir_all(&world).unwrap();
    fs::rename(&held, &world).unwrap();
    crate::platform_fs::symlink(target.root.join("minecraft/mods"), &target.folder).unwrap();
    assert!(target.directory(true).is_err());
    assert!(target.folder.is_symlink());
    #[cfg(windows)]
    fs::remove_dir(&target.folder).unwrap();
    #[cfg(not(windows))]
    fs::remove_file(&target.folder).unwrap();
    assert_eq!(target.directory(true).unwrap(), target.folder);
}

#[test]
fn metadata_round_trips_without_replacing_a_different_index() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let mut target = catalog(&engine, "mod");
    let name = "sample.jar";
    let path = target.folder.join(name);
    fs::write(&path, b"fixture data").unwrap();
    let hash = install::fingerprint(&path, true).unwrap();
    assert_eq!(hash.sha512.len(), 128);
    let file = Resource {
        project: json!({"title":"Sample \"quoted\" pack","slug":"sample","client_side":"required","server_side":"unsupported"}),
        version: json!({"project_id":"abc123","id":"version1","version_type":"release","loaders":["fabric"],"game_versions":["1.21.1","1.9","1.10","1.9"],"version_number":"1.0","dependencies":[{"project_id":"loader","dependency_type":"required"}]}),
        file: json!({"url":"https://cdn.modrinth.com/sample.jar","filename":name}),
        hash: hash.sha512,
        hash_type: "sha512",
    };
    target.save_index(&target.folder, &file, name).unwrap();
    let index = target.folder.join(".index/sample.pw.toml");
    let data = fs::read_to_string(&index).unwrap();
    let parsed = data.parse::<toml::Table>().unwrap();
    assert_eq!(
        parsed["x-prismlauncher-mc-versions"].as_array().unwrap(),
        &["1.9", "1.10", "1.21.1"].map(toml::Value::from)
    );
    assert_eq!(
        parsed["update"]["modrinth"]["mod-id"].as_str(),
        Some("abc123")
    );
    assert_eq!(
        parsed["download"]["hash"].as_str(),
        Some(file.hash.as_str())
    );
    let locked = data.replace("lock-update = false", "lock-update = true");
    fs::write(&index, &locked).unwrap();
    target.resource = Some(target.update_info(name).unwrap());
    target.save_index(&target.folder, &file, name).unwrap();
    assert_eq!(fs::read_to_string(&index).unwrap(), locked);
    target.resource = Some(target.update_info(name).unwrap());
    let held = target.root.join("original-index");
    fs::rename(&index, &held).unwrap();
    fs::copy(&held, &index).unwrap();
    let inode = index.snapshot().unwrap().ino();
    assert!(target.save_index(&target.folder, &file, name).is_err());
    target.resource = None;
    assert!(target.save_index(&target.folder, &file, name).is_err());
    assert_eq!(index.snapshot().unwrap().ino(), inode);
    assert_eq!(fs::read_to_string(&index).unwrap(), locked);
    target.resource = Some(target.update_info(name).unwrap());
    let mut different = file.clone();
    different.version["project_id"] = json!("another");
    assert!(target.save_index(&target.folder, &different, name).is_err());
    assert_eq!(fs::read_to_string(&index).unwrap(), locked);
    let link = target.folder.join("linked.jar");
    crate::platform_fs::symlink(path, &link).unwrap();
    assert!(install::fingerprint(&link, true).is_none());
    assert!(!valid_file("../escape.jar", "mod"));
    assert!(!valid_file("sample.jar", "resourcepack"));
}

pub(super) fn data_pack_replacement<'a>(
    engine: &'a Engine,
    request: &Target,
    archive: &Path,
    channel: Option<&str>,
) -> (Catalog<'a>, Source) {
    let world = request.world.as_ref().map(|world| WorldSelection {
        id: world.name.clone(),
        identity: world.identity.clone(),
    });
    let content = crate::content::ContentFolder::DataPacks(world);
    let source = Source {
        file: engine.content_for("Seed", &content).unwrap().items[0].file_selection(),
        sha512: install::fingerprint(archive, false).unwrap().sha512,
    };
    let selection = Selection::Replace {
        version: VersionRef {
            project_id: "fixture".into(),
            version_id: "one".into(),
        },
        source: source.clone(),
        channel: channel.map(str::to_owned),
    };
    let target = engine
        .download_catalog(request, Purpose::Install(&selection))
        .unwrap();
    (target, source)
}

#[test]
fn manual_data_pack_replacement_updates_only_an_existing_index() {
    for world in [false, true] {
        for (tracked, metadata) in [(false, true), (true, false), (true, true)] {
            let temp = tempfile::tempdir().unwrap();
            let home = temp.path().canonicalize().unwrap();
            let (engine, _) = Engine::open(home.join("data"), home).unwrap();
            let mut request = download_target(&engine, "datapacks");
            let saves = engine.data.join("instances/Seed/minecraft/saves");
            let global = saves.join("shared/packs");
            let local = saves.join("Canopy/datapacks");
            fs::create_dir_all(&global).unwrap();
            fs::create_dir_all(&local).unwrap();
            if world {
                let folder = local.parent().unwrap();
                let stat = folder.snapshot().unwrap();
                request.world = Some(World {
                    name: "Canopy".into(),
                    identity: format!("{}:{}", stat.dev(), stat.ino()),
                });
                let level = crate::nbt::Tag::Compound(crate::nbt::Compound::from([(
                    "Data".into(),
                    crate::nbt::Tag::Compound(Default::default()),
                )]));
                let mut gzip = flate2::write::GzEncoder::new(
                    fs::File::create(folder.join("level.dat")).unwrap(),
                    Default::default(),
                );
                use std::io::Write;
                gzip.write_all(&crate::nbt::encode(&level).unwrap())
                    .unwrap();
                gzip.finish().unwrap();
            }
            let (folder, neighbor) = if world {
                (local, global)
            } else {
                (global, local)
            };
            let name = "Custom.zip.disabled";
            let archive = folder.join(name);
            fs::write(&archive, b"original").unwrap();
            fs::write(neighbor.join(name), b"other").unwrap();
            let hash = install::fingerprint(&archive, false).unwrap().sha512;
            let index = folder.join(".index/custom.pw.toml");
            if tracked {
                fs::create_dir(index.parent().unwrap()).unwrap();
                let saved_hash = if world { "0".repeat(128) } else { hash.clone() };
                fs::write(
                    &index,
                    format!(
                        r#"filename = "Custom.zip"
x-prismlauncher-lock-update = true
[download]
mode = "url"
url = "https://example.invalid/old.zip"
hash-format = "sha512"
hash = "{saved_hash}"
[update.modrinth]
mod-id = "fixture"
version = "old"
"#
                    ),
                )
                .unwrap();
            }
            if !metadata {
                fs::write(
                    engine.data.join("sheeplauncher.cfg"),
                    "ModMetadataDisabled=true\n",
                )
                .unwrap();
            }
            let (target, source) = data_pack_replacement(&engine, &request, &archive, None);
            assert_eq!(target.metadata, metadata);
            let initial_index = tracked.then(|| fs::read(&index).unwrap());
            let installed = download_fixture(&target, "new.zip", Some(&source), || {}).unwrap();
            assert!(!installed.metadata_warning);
            assert_eq!(installed.filename, name);
            assert_eq!(fs::read(&archive).unwrap(), b"fixture");
            assert_eq!(fs::read(neighbor.join(name)).unwrap(), b"other");
            assert!(!neighbor.join(".index").exists());
            assert!(!folder.join("new.zip").exists());
            assert!(!folder.join("Custom.zip").exists());
            assert_eq!(
                fs::read(target.root.join(installed.backup_path.unwrap())).unwrap(),
                b"original"
            );
            if tracked && metadata {
                let entry = fs::read_to_string(&index)
                    .unwrap()
                    .parse::<toml::Table>()
                    .unwrap();
                assert_eq!(entry["filename"].as_str(), Some("Custom.zip"));
                assert_eq!(entry["x-prismlauncher-lock-update"].as_bool(), Some(true));
                assert_eq!(entry["update"]["modrinth"]["version"].as_str(), Some("one"));
                assert_eq!(
                    entry["download"]["hash"].as_str(),
                    Some(hex::encode(sha2::Sha512::digest(b"fixture")).as_str())
                );
                assert_eq!(fs::read_dir(index.parent().unwrap()).unwrap().count(), 1);
            } else if let Some(initial) = initial_index {
                assert_eq!(fs::read(&index).unwrap(), initial);
            } else {
                assert!(!index.parent().unwrap().exists());
            }
        }
    }
}

#[test]
fn data_pack_channel_updates_create_or_refresh_an_index() {
    for tracked in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let request = download_target(&engine, "datapacks");
        let folder = engine
            .data
            .join("instances/Seed/minecraft/saves/shared/packs");
        fs::create_dir_all(&folder).unwrap();
        let name = "Local.zip";
        let archive = folder.join(name);
        fs::write(&archive, b"original").unwrap();
        let index = folder.join(".index/fixture.pw.toml");
        if tracked {
            fs::create_dir(index.parent().unwrap()).unwrap();
            fs::write(
                &index,
                r#"filename = "Local.zip"
[download]
[update.modrinth]
mod-id = "fixture"
version = "old"
"#,
            )
            .unwrap();
        }
        let (target, source) = data_pack_replacement(&engine, &request, &archive, Some("release"));
        let installed = download_fixture(&target, "new.zip", Some(&source), || {}).unwrap();
        assert!(!installed.metadata_warning);
        assert_eq!(fs::read(&archive).unwrap(), b"fixture");
        let entry = fs::read_to_string(&index)
            .unwrap()
            .parse::<toml::Table>()
            .unwrap();
        assert_eq!(entry["filename"].as_str(), Some(name));
        assert_eq!(entry["update"]["modrinth"]["version"].as_str(), Some("one"));
    }
}

#[test]
fn replacement_rejects_identical_archive_and_index_swaps_across_review_and_download() {
    for sidecar in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let request = download_target(&engine, "mods");
        let mut target = catalog(&engine, "mod");
        let name = "fixture.jar";
        let archive = target.folder.join(name);
        let index = target.folder.join(".index/fixture.pw.toml");
        fs::write(&archive, b"original").unwrap();
        fs::create_dir(index.parent().unwrap()).unwrap();
        fs::write(
            &index,
            r#"filename = "fixture.jar"
[download]
[update.modrinth]
mod-id = "fixture"
version = "old"
"#,
        )
        .unwrap();
        let selection = || {
            engine
                .content_for("Seed", &crate::content::ContentFolder::Mods)
                .unwrap()
                .items[0]
                .file_selection()
        };
        let source = Source {
            file: selection(),
            sha512: install::fingerprint(&archive, false).unwrap().sha512,
        };
        target.resource = Some(target.update_info(name).unwrap());
        target
            .selected_fingerprint(&source.file, Some(&source.sha512))
            .unwrap();
        let changed = if sidecar { &index } else { &archive };
        let saved = target.root.join("saved");
        let bytes = fs::read(changed).unwrap();
        let error = download_fixture(&target, name, Some(&source), || {
            fs::rename(changed, &saved).unwrap();
            fs::write(changed, &bytes).unwrap();
        })
        .unwrap_err();
        assert!(error.contains("changed during"), "{error}");
        assert!(!target.root.join(".sheep-resource-backups").exists());
        assert_eq!(fs::read(&archive).unwrap(), b"original");
        assert_eq!(fs::read(changed).unwrap(), bytes);
        assert_eq!(fs::read(&saved).unwrap(), bytes);
        assert_ne!(selection(), source.file);
        assert!(
            engine
                .instances_download_identify(Identify {
                    target: request.clone(),
                    file: source.file.clone(),
                })
                .err()
                .unwrap()
                .contains("changed")
        );
        assert!(
            engine
                .instances_download_review(Review {
                    target: request,
                    selection: Selection::Replace {
                        version: VersionRef {
                            project_id: "fixture".into(),
                            version_id: "one".into()
                        },
                        source,
                        channel: None,
                    },
                })
                .unwrap_err()
                .contains("changed")
        );
        target.resource = Some(target.update_info(name).unwrap());
        let source = Source {
            file: selection(),
            sha512: install::fingerprint(&archive, false).unwrap().sha512,
        };
        let installed = download_fixture(&target, name, Some(&source), || {}).unwrap();
        assert!(!installed.metadata_warning);
        assert_eq!(fs::read(&archive).unwrap(), b"fixture");
        assert_eq!(
            fs::read(target.root.join(installed.backup_path.unwrap())).unwrap(),
            b"original"
        );
        assert!(
            fs::read_to_string(&index)
                .unwrap()
                .contains(r#"version = "one""#)
        );
    }
}

#[test]
fn replacement_checks_the_hashed_file_before_publishing() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let dest = root.join("sample.jar");
    let staging = crate::storage::documents::Directory::open(root, "changed", "invalid").unwrap();
    let stage = install::Prepared::fixture(&staging, "verified", b"update");
    let held = root.join("original");
    fs::write(&dest, b"original").unwrap();

    let fingerprint = install::fingerprint(&dest, false).unwrap();
    fs::rename(&dest, &held).unwrap();
    fs::write(&dest, b"original").unwrap();
    let changed = "The selected file changed while creating its backup.";
    assert_eq!(
        fingerprint
            .replace(root, &dest, &stage, |_| Ok(()))
            .unwrap_err(),
        changed
    );
    assert_eq!(fs::read(&dest).unwrap(), b"original");
    assert_eq!(fs::read(root.join("verified")).unwrap(), b"update");
    let backups = root.join(".sheep-resource-backups");
    assert!(fs::read_dir(&backups).unwrap().next().is_none());

    let fingerprint = install::fingerprint(&dest, false).unwrap();
    fs::write(&dest, b"updated externally").unwrap();
    assert_eq!(
        fingerprint
            .replace(root, &dest, &stage, |_| Ok(()))
            .unwrap_err(),
        changed
    );
    assert_eq!(fs::read(&dest).unwrap(), b"updated externally");
    assert!(fs::read_dir(&backups).unwrap().next().is_none());

    let fingerprint = install::fingerprint(&dest, false).unwrap();
    let backup = fingerprint
        .replace(root, &dest, &stage, |_| Ok(()))
        .unwrap();
    assert_eq!(fs::read(&dest).unwrap(), b"update");
    assert_eq!(fs::read(root.join(backup)).unwrap(), b"updated externally");
}

#[test]
fn failed_replacement_keeps_the_backup_when_the_destination_disappears() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let dest = root.join("sample.jar");
    let staging = crate::storage::documents::Directory::open(root, "changed", "invalid").unwrap();
    let missing_stage = install::Prepared::fixture(&staging, "missing", b"update");
    fs::remove_file(root.join("missing")).unwrap();
    fs::write(&dest, b"original").unwrap();
    let fingerprint = install::fingerprint(&dest, false).unwrap();
    let unchanged = fingerprint
        .replace(root, &dest, &missing_stage, |_| Ok(()))
        .unwrap_err();
    assert_eq!(
        unchanged,
        "The verified download changed before installation."
    );
    let directory = root.join(".sheep-resource-backups");
    assert!(fs::read_dir(&directory).unwrap().next().is_none());

    let backup = directory.join("saved.jar");
    fs::hard_link(&dest, &backup).unwrap();
    fs::remove_file(&dest).unwrap();
    let stage = install::Prepared::fixture(&staging, "verified", b"update");
    let error = fingerprint
        .finish_replacement(&stage, &dest, &backup)
        .unwrap_err();
    assert_eq!(
        error,
        "Could not replace the selected file. The previous version is in .sheep-resource-backups/saved.jar."
    );
    assert_eq!(fs::read(&backup).unwrap(), b"original");
    assert_eq!(fs::read(root.join("verified")).unwrap(), b"update");
    assert!(!dest.exists());
}

#[test]
fn staged_install_rechecks_required_files_and_disabled_variants() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let target = catalog(&engine, "mod");
    let name = "Dep.jar";
    let path = target.folder.join(name);
    let disabled = target.folder.join("Dep.jar.disabled");
    fs::write(&path, b"original").unwrap();
    let hash = install::fingerprint(&path, true).unwrap();
    let resource = Resource {
        project: json!({"title":"Dependency"}),
        version: json!({"project_id":"dep","id":"one"}),
        file: json!({"filename":name}),
        hash: hash.sha512,
        hash_type: "sha512",
    };
    let satisfied = [(resource.clone(), name.to_owned())];
    assert!(target.recheck_dependencies(&[], &satisfied).is_ok());
    assert!(
        target
            .recheck_dependencies(std::slice::from_ref(&resource), &[])
            .is_err()
    );
    assert!(!install::alternate_exists(&target.folder, name));
    fs::rename(&path, &disabled).unwrap();
    assert!(target.recheck_dependencies(&[], &satisfied).is_err());
    assert!(install::alternate_exists(&target.folder, name));
    fs::write(&path, b"externally changed").unwrap();
    assert!(install::alternate_exists(
        &target.folder,
        "Dep.jar.disabled"
    ));
    assert!(target.recheck_dependencies(&[], &satisfied).is_err());
    assert_eq!(fs::read(&disabled).unwrap(), b"original");
    assert_eq!(fs::read(&path).unwrap(), b"externally changed");
}

fn metadata_version(hash: &str, project: &str) -> Value {
    json!({
        "project_id":project, "id":"release1", "version_type":"release",
        "version_number":"1.0", "game_versions":["1.21.1"], "loaders":["fabric"],
        "files":[
            {"primary":true,"filename":"another.jar","hashes":{"sha512":"0".repeat(128)},"url":"https://cdn.modrinth.com/another.jar"},
            {"filename":"origin.jar","hashes":{"sha512":hash},"url":"https://cdn.modrinth.com/origin.jar"}
        ]
    })
}

#[test]
fn pack_metadata_matches_verified_artifacts_and_preserves_user_sidecars() {
    let temp = tempfile::tempdir().unwrap();
    let mods = temp.path();
    let hash = "1".repeat(128);
    let conflict = "2".repeat(128);
    let wrong = "3".repeat(128);
    let unsafe_url = "4".repeat(128);
    let unknown = "5".repeat(128);
    let verified = BTreeMap::from([
        ("renamed.jar.disabled".to_owned(), hash.clone()),
        ("conflicting.jar".to_owned(), conflict.clone()),
        ("unmatched.jar".to_owned(), wrong.clone()),
        ("unsafe.jar".to_owned(), unsafe_url.clone()),
        ("unknown.jar".to_owned(), unknown.clone()),
    ]);
    let mut invalid = metadata_version(&unsafe_url, "unsafe");
    invalid["files"][1]["url"] = json!("https://cdn.modrinth.com.invalid/origin.jar");
    let lookup = json!({
        &hash:metadata_version(&hash, "sample"),
        &conflict:metadata_version(&conflict, "conflict"),
        &wrong:metadata_version(&hash,"wrong"),
        &unsafe_url:invalid
    });
    let index = mods.join(".index");
    fs::create_dir(&index).unwrap();
    fs::write(index.join("conflict.pw.toml"), "local").unwrap();
    pack_metadata::save_pack_metadata(
        mods,
        &verified,
        |hashes| {
            assert_eq!(hashes.len(), verified.len());
            Ok(lookup.clone())
        },
        |ids| {
            assert_eq!(ids, &BTreeSet::from(["sample", "conflict"]));
            Ok(json!([
                {"id":"sample","title":"Pack mod","project_type":"mod","slug":"slug"},
                {"id":"conflict","title":"Another","project_type":"mod","slug":"conflict"},
                {"id":"wrong","title":"Wrong","project_type":"mod","slug":"wrong"}
            ]))
        },
        &|| false,
    )
    .unwrap();
    let entries = crate::content::resources::metadata::indexes(mods, "mods", true).unwrap();
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry.filename, "renamed.jar");
    assert_eq!(entry.project, "sample");
    assert_eq!(entry.hash, hash);
    assert!(entry.locked);
    let data = fs::read_to_string(index.join("slug.pw.toml"))
        .unwrap()
        .parse::<toml::Table>()
        .unwrap();
    assert_eq!(
        data["download"]["url"].as_str(),
        Some("https://cdn.modrinth.com/origin.jar")
    );
    assert_eq!(
        fs::read_to_string(index.join("conflict.pw.toml")).unwrap(),
        "local"
    );
}

#[test]
fn pack_metadata_skips_failed_version_lookups_and_aborts_on_project_failure_or_cancel() {
    let temp = tempfile::tempdir().unwrap();
    let hash = "1".repeat(128);
    let verified = BTreeMap::from([("sample.jar".to_owned(), hash.clone())]);
    let versions = |_: &BTreeSet<&str>| Ok(json!({&hash:metadata_version(&hash,"sample")}));
    let cancelled = std::cell::Cell::new(false);
    let run = |cancel| {
        pack_metadata::save_pack_metadata(
            temp.path(),
            &verified,
            versions,
            |_| {
                cancelled.set(cancel);
                Err("project failed".into())
            },
            &|| cancelled.get(),
        )
    };
    pack_metadata::save_pack_metadata(
        temp.path(),
        &verified,
        |_| Err("missing".into()),
        |_| panic!(),
        &|| false,
    )
    .unwrap();
    assert_eq!(run(false).unwrap_err(), "project failed");
    assert_eq!(run(true).unwrap_err(), "Aborted");
    assert!(!temp.path().join(".index").exists());
}

#[test]
fn pack_metadata_ignores_non_mods_and_respects_metadata_settings() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let target = catalog(&engine, "mod");
    let game = target.folder.parent().unwrap();
    let hash = "1".repeat(128);
    engine
        .modrinth_pack_metadata(
            game,
            [
                ("resourcepacks/other.zip", hash.as_str()),
                ("mods/nested/other.jar", hash.as_str()),
                ("mods/missing.jar", hash.as_str()),
            ]
            .into_iter(),
            &|| false,
        )
        .unwrap();
    fs::write(
        engine.data.join("sheeplauncher.cfg"),
        "ModMetadataDisabled=true\n",
    )
    .unwrap();
    fs::write(target.folder.join("fixture.jar"), "fixture").unwrap();
    engine
        .modrinth_pack_metadata(
            game,
            [("mods/fixture.jar", hash.as_str())].into_iter(),
            &|| false,
        )
        .unwrap();
    assert!(!target.folder.join(".index").exists());
}

#[test]
fn pack_metadata_bounds_bulk_requests_and_deduplicates_ids() {
    let temp = tempfile::tempdir().unwrap();
    let verified = (0..101)
        .map(|i| (format!("mod{i}.jar"), format!("{i:0128x}")))
        .collect::<BTreeMap<_, _>>();
    let requests = std::cell::RefCell::new(Vec::new());
    let projects = std::cell::Cell::new(0);
    pack_metadata::save_pack_metadata(
        temp.path(),
        &verified,
        |hashes| {
            requests.borrow_mut().push(hashes.len());
            Ok(Value::Object(
                hashes
                    .iter()
                    .map(|hash| (hash.to_string(), metadata_version(hash, "project")))
                    .collect(),
            ))
        },
        |ids| {
            assert_eq!(ids, &BTreeSet::from(["project"]));
            projects.set(projects.get() + 1);
            Ok(json!([]))
        },
        &|| false,
    )
    .unwrap();
    assert_eq!(*requests.borrow(), [100, 1]);
    assert_eq!(projects.get(), 2);
}

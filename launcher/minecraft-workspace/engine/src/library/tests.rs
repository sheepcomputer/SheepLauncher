use super::*;
use crate::read_config;
use serde_json::json;
use std::os::unix::fs::{PermissionsExt, symlink};
use tempfile::TempDir;

mod roots;

fn fixture() -> (TempDir, Engine) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let (engine, _) = Engine::open(root.join("data"), home).unwrap();
    let source = engine.data.join("instances/Seed");
    fs::create_dir_all(source.join(".minecraft")).unwrap();
    fs::write(source.join("instance.cfg"),
        "InstanceType=OneSix\nname=Seed\niconKey=grass\nlastLaunchTime=1700000000123\ntotalTimePlayed=420\nOverrideConsole=true\nShowConsole=true\n").unwrap();
    fs::write(
        source.join("mmc-pack.json"),
        json!({"formatVersion":1,"components":[
            {"uid":"net.minecraft","version":"1.21.1","important":true},
            {"uid":"net.fabricmc.fabric-loader","version":"0.16.0"}
        ]})
        .to_string(),
    )
    .unwrap();
    (temp, engine)
}

fn fields(values: serde_json::Value) -> crate::SettingsValues {
    serde_json::from_value(values).unwrap()
}

fn list(engine: &Engine) -> Library {
    engine.load_library().unwrap()
}

#[test]
fn shutdown_waits_for_active_changes_and_rejects_late_writes() {
    use std::time::{Duration, Instant};
    let (_temp, engine) = fixture();
    let engine = engine.for_editor(&list(&engine).instances[0]);
    let config = engine.data.join("instances/Seed/instance.cfg");
    let original = fs::read(&config).unwrap();
    let guard = engine.library_mutation().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let closing = engine.clone();
    let worker = std::thread::spawn(move || {
        closing.shutdown();
        tx.send(()).unwrap();
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while !engine.stopping() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(matches!(
        rx.recv_timeout(Duration::from_millis(100)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    drop(guard);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.join().unwrap();
    assert_eq!(
        engine
            .instances_settings_update(fields(
                json!({"OverrideCommands":true,"WrapperCommand":"env"})
            ))
            .unwrap_err(),
        "The launcher is closing."
    );
    assert_eq!(fs::read(config).unwrap(), original);
}

#[test]
fn library_refresh_reads_new_profile_and_inherited_settings_together() {
    let (_temp, engine) = fixture();
    let original = list(&engine).instances.remove(0);
    assert!(original.supports_resource_packs);
    assert!(!original.supports_texture_packs);
    let patch = original.path.join("patches");
    fs::create_dir(&patch).unwrap();
    fs::write(
        patch.join("net.minecraft.json"),
        r#"{"+traits":["texturepacks"]}"#,
    )
    .unwrap();
    engine
        .settings_update(Config::from([
            ("MaxMemAlloc".into(), "3088".into()),
            ("LaunchMaximized".into(), "true".into()),
        ]))
        .unwrap();
    let refreshed = list(&engine);
    let record = &refreshed.instances[0];
    assert_eq!(record.uuid, original.uuid);
    assert_eq!(refreshed.default_max_mib, 3088);
    assert!(record.launch_maximized);
    assert!(!record.supports_resource_packs);
    assert!(record.supports_texture_packs);
    let cfg = original.path.join("instance.cfg");
    let mut raw = read_config(&cfg).unwrap();
    raw.insert("OverrideWindow".into(), "true".into());
    raw.insert("LaunchMaximized".into(), "false".into());
    write_config(&cfg, &raw).unwrap();
    fs::remove_file(patch.join("net.minecraft.json")).unwrap();
    let next = list(&engine).instances.remove(0);
    assert!(!next.launch_maximized);
    assert!(next.supports_resource_packs);
    assert!(!next.supports_texture_packs);
}

#[test]
fn editor_requests_cannot_follow_a_replacement_instance() {
    for replace_directory in [false, true] {
        let (_temp, engine) = fixture();
        let original = list(&engine).instances.remove(0);
        let editor = engine.for_editor(&original);
        let path = original.path.clone();
        let config = path.join("instance.cfg");
        let notes = editor.instance_details(()).unwrap().notes.unwrap();
        let save_settings = || {
            editor.instances_settings_update(fields(
                json!({"OverrideCommands":true,"WrapperCommand":"env"}),
            ))
        };
        if replace_directory {
            let backup = engine.data.join("previous");
            fs::rename(&path, &backup).unwrap();
            fs::create_dir_all(path.join(".minecraft")).unwrap();
            fs::copy(backup.join("instance.cfg"), &config).unwrap();
            fs::copy(backup.join("mmc-pack.json"), path.join("mmc-pack.json")).unwrap();
        } else {
            let mut next = read_config(&config).unwrap();
            next.insert("uuid".into(), Uuid::new_v4().simple().to_string());
            write_config(&config, &next).unwrap();
        }
        let replacement = list(&engine).instances.remove(0);
        let before = fs::read(&config).unwrap();
        assert!(!original.same_instance(&replacement));
        assert!(!editor.editing(&replacement));
        assert!(
            editor
                .instances_versions_catalog(("net.minecraft".into(), false))
                .unwrap_err()
                .contains("changed")
        );
        for choice in [None, Some(crate::Profiler::Disabled)] {
            assert!(
                editor
                    .instances_profiler(choice)
                    .unwrap_err()
                    .contains("changed")
            );
        }
        assert!(
            editor
                .instances_memory(None)
                .unwrap_err()
                .contains("changed")
        );
        assert!(
            editor
                .instances_icon("grass".into())
                .unwrap_err()
                .contains("changed")
        );
        assert!(
            editor
                .instances_copy(CopyRequest {
                    name: "Unwanted".into(),
                    ..Default::default()
                })
                .unwrap_err()
                .contains("changed")
        );
        assert!(!path.with_file_name("Unwanted").exists());
        #[cfg(target_os = "macos")]
        assert!(
            matches!(editor.instances_shortcut_options("Seed".into()), Err(e) if e.contains("changed"))
        );
        let parent = path.parent().unwrap();
        let permissions = fs::metadata(parent).unwrap().permissions();
        fs::set_permissions(parent, fs::Permissions::from_mode(0o500)).unwrap();
        let removal = editor.instances_remove(None);
        fs::set_permissions(parent, permissions).unwrap();
        assert!(matches!(removal, Err(e) if e.contains("changed")));
        assert!(save_settings().unwrap_err().contains("changed"));
        assert!(
            editor
                .save_notes(InstanceNotes {
                    text: "old draft".into(),
                    revision: notes.revision
                })
                .unwrap_err()
                .contains("changed")
        );
        assert_eq!(fs::read(&config).unwrap(), before);
        let fresh = engine.for_editor(&replacement);
        fresh
            .instances_settings_update(fields(
                json!({"OverrideCommands":true,"WrapperCommand":"env"}),
            ))
            .unwrap();
        assert_eq!(read_config(&config).unwrap()["WrapperCommand"], "env");
    }
}

#[test]
fn legacy_window_and_visibility_overrides_inherit_independently_until_edited() {
    let (_temp, engine) = fixture();
    let engine = engine.for_editor(&list(&engine).instances[0]);
    let path = engine.instance("Seed").unwrap();
    let cfg = path.join("instance.cfg");
    let mut raw = read_config(&cfg).unwrap();
    raw.insert("OverrideWindow".into(), "true".into());
    raw.insert("MinecraftWinHeight".into(), "613".into());
    raw.insert("QuitAfterGameStop".into(), "true".into());
    write_config(&cfg, &raw).unwrap();
    let current = || engine.instances_settings(()).unwrap();
    let editor = current();
    assert_eq!(editor.values["OverrideWindow"], true);
    assert_eq!(editor.values["QuitAfterGameStop"], false);
    assert_eq!(editor.values["MinecraftWinHeight"], 613);
    let updated = engine
        .instances_settings_update(fields(json!({"CloseAfterLaunch":true})))
        .unwrap();
    assert_eq!(updated.values["QuitAfterGameStop"], false);
    let mut raw = read_config(&cfg).unwrap();
    assert_eq!(raw["OverrideMiscellaneous"], "true");
    assert_eq!(raw["QuitAfterGameStop"], "false");
    raw.remove("OverrideWindow");
    raw.insert("MinecraftWinHeight".into(), "377".into());
    raw.insert("LaunchMaximized".into(), "true".into());
    write_config(&cfg, &raw).unwrap();
    let editor = current();
    assert_eq!(editor.values["OverrideWindow"], true);
    assert_eq!(editor.values["CloseAfterLaunch"], true);
    assert_eq!(
        editor.values["MinecraftWinHeight"],
        editor.defaults["MinecraftWinHeight"]
    );
    let view = &list(&engine).instances[0];
    assert!(view.window_size.is_none());
    assert!(!view.launch_maximized);
    engine
        .instances_settings_update(fields(json!({"MinecraftWinWidth":713})))
        .unwrap();
    let raw = read_config(&cfg).unwrap();
    assert_eq!(raw["OverrideWindow"], "true");
    assert_eq!(
        raw["MinecraftWinHeight"],
        editor.defaults["MinecraftWinHeight"].to_string()
    );
    assert_eq!(raw["MinecraftWinWidth"], "713");
    assert_eq!(raw["CloseAfterLaunch"], "true");
    assert_eq!(raw["LaunchMaximized"], "false");
}

#[test]
fn library_refresh_shares_only_unpatched_metadata_for_one_scan() {
    let (_temp, engine) = fixture();
    let instances = engine.data.join("instances");
    let seed = instances.join("Seed");
    let shared = engine.data.join("meta/net.minecraft");
    fs::create_dir_all(&shared).unwrap();
    let version = shared.join("1.21.1.json");
    let manifest = fs::read(seed.join("mmc-pack.json")).unwrap();
    for n in 0..15 {
        let instance = instances.join(format!("Copy{n}"));
        fs::create_dir(&instance).unwrap();
        fs::write(
            instance.join("instance.cfg"),
            format!("name=Copy{n}\nInstanceType=OneSix\n"),
        )
        .unwrap();
        fs::write(instance.join("mmc-pack.json"), &manifest).unwrap();
    }
    fs::create_dir(seed.join("patches")).unwrap();
    fs::write(
        seed.join("patches/net.minecraft.json"),
        r#"{"+traits":["texturepacks"]}"#,
    )
    .unwrap();
    fs::write(
        &version,
        json!({"traits":["no-texturepacks"],"notes":"x".repeat(128*1024)}).to_string(),
    )
    .unwrap();
    let first = list(&engine);
    assert_eq!(first.instances.len(), 16);
    for item in first.instances {
        assert!(!item.supports_resource_packs);
        assert_eq!(item.supports_texture_packs, item.id == "Seed");
    }
    fs::write(&version, r#"{"traits":[]}"#).unwrap();
    for item in list(&engine).instances {
        assert_eq!(item.supports_resource_packs, item.id != "Seed");
        assert_eq!(item.supports_texture_packs, item.id == "Seed");
    }
}

#[test]
fn library_and_local_profile_use_first_component_versions_loaders_and_traits() {
    let (_temp, engine) = fixture();
    let path = engine.instance("Seed").unwrap();
    let pack = path.join("mmc-pack.json");
    let original = json!({"formatVersion":1,"components":[
        {"uid":false},
        {"uid":"../invalid"},
        {"uid":"net.minecraft","version":"1.20.1","cachedVersion":"1.21.1","important":true},
        {"uid":"net.minecraftforge","version":"47.2.0","disabled":true},
        {"uid":"net.fabricmc.fabric-loader","version":"0.16.0"},
        {"uid":"net.minecraft","version":"1.19.4"},
        {"uid":"net.minecraftforge","version":"47.3.0"},
        {"uid":"net.fabricmc.fabric-loader","version":"0.16.1"},
        {"uid":"net.fabricmc.fabric-loader","version":"0.16.2","disabled":true}
    ]})
    .to_string();
    fs::write(&pack, &original).unwrap();
    for (uid, version, trait_name) in [
        (
            "net.minecraft",
            "1.21.1",
            "feature:is_quick_play_singleplayer",
        ),
        ("net.minecraft", "1.19.4", "texturepacks"),
        ("net.minecraftforge", "47.3.0", "no-texturepacks"),
        ("net.fabricmc.fabric-loader", "0.16.0", "fabric-first"),
        ("net.fabricmc.fabric-loader", "0.16.1", "fabric-later"),
    ] {
        let folder = engine.data.join("meta").join(uid);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join(format!("{version}.json")),
            json!({"+traits":[trait_name]}).to_string(),
        )
        .unwrap();
    }
    let record = list(&engine).instances.remove(0);
    assert_eq!(record.version.as_deref(), Some("1.21.1"));
    assert_eq!(record.loaders, ["fabric"]);
    assert!(record.supports_resource_packs);
    assert!(!record.supports_texture_packs);
    let profile = engine.local_profile(&path);
    assert_eq!(profile.version, "1.21.1");
    assert_eq!(profile.supported_loaders(), ["fabric"]);
    assert!(profile.quick_play());
    assert!(profile.traits.contains("fabric-first"));
    assert_eq!(profile.traits.len(), 2);
    assert_eq!(fs::read_to_string(pack).unwrap(), original);
}

#[test]
fn required_components_keep_quick_play_and_loader_capabilities() {
    let (_temp, engine) = fixture();
    let path = engine.instance("Seed").unwrap();
    fs::create_dir(path.join("patches")).unwrap();
    fs::write(
        path.join("patches/net.minecraft.json"),
        json!({"+traits":["feature:is_quick_play_singleplayer"]}).to_string(),
    )
    .unwrap();
    fs::write(path.join("mmc-pack.json"), json!({"formatVersion":1,"components":[
        {"uid":"net.minecraft","version":"1.20.1","important":true,"disabled":true},
        {"uid":"net.fabricmc.fabric-loader","version":"1","dependencyOnly":true,"disabled":true},
        {"uid":"net.minecraftforge","version":"1","disabled":true}
    ]}).to_string()).unwrap();
    let profile = engine.local_profile(&path);
    assert!(profile.quick_play());
    assert_eq!(profile.supported_loaders(), ["fabric"]);
}

#[test]
fn groups_use_qstring_order_independently_of_json_key_order() {
    let (_temp, engine) = fixture();
    let file = engine.data.join("instgroups.json");
    for (first, last) in [("Zulu", "Alpha"), ("Alpha", "Zulu")] {
        let group = r#"{"instances":["Seed"]}"#;
        std::fs::write(&file, format!(
            r#"{{"formatVersion":"1","groups":{{"{first}":{group},"Ｚ":{{"instances":[]}},"🐑":{{"instances":[]}},"{last}":{group}}}}}"#
        )).unwrap();
        let view = list(&engine);
        assert_eq!(view.groups, ["Alpha", "Zulu", "🐑", "Ｚ"]);
        assert_eq!(view.instances[0].group.as_deref(), Some("Zulu"));
    }
}

#[test]
fn library_salvages_valid_groups_but_rejects_corrupt_edits() {
    let (_temp, engine) = fixture();
    let file = engine.data.join("instgroups.json");
    let mixed = br#"{"formatVersion":1,"groups":{
        "":{"instances":["Seed"]},"Array":[],"Null":null,"Number":4,
        "Missing":{},"Wrong":{"instances":"Seed"},"Empty":{"instances":[]},
        "Hill":{"icon":"grass","instances":[null,3,"Seed",false,{}]}
    }}"#;
    let hill = ["Hill"];
    for (bytes, expected) in [
        (mixed.as_slice(), &["Empty", "Hill"][..]),
        (
            br#"{"formatVersion":"1","groups":{"Hill":{"instances":["Seed",17]}}}"#,
            &hill,
        ),
        (
            br#"{"formatVersion":1,"groups":{"Hill":{"instances":["Seed"]},"Broken":null}}"#,
            &hill,
        ),
        (
            br#"{"formatVersion":2,"groups":{"Hill":{"instances":["Seed"]}}}"#,
            &[],
        ),
        (br#"{"formatVersion":1,"groups":[]}"#, &[]),
        (b"[]", &[]),
        (b"{", &[]),
    ] {
        fs::write(&file, bytes).unwrap();
        for _ in 0..2 {
            let library = list(&engine);
            assert_eq!(library.instances.len(), 1);
            assert_eq!(library.groups, expected);
            assert_eq!(
                library.instances[0].group.as_deref(),
                expected.last().copied()
            );
            if bytes == mixed {
                assert_eq!(library.group_icons["Hill"], "grass");
            }
            let position = engine
                .instances_creation_position(("Zulu".into(), "Hill".into()))
                .unwrap();
            assert_eq!(position, usize::from(!expected.is_empty()));
        }
        assert!(engine.read_groups().is_err());
        assert!(
            engine
                .edit_group(GroupChange::Create("New".into()))
                .is_err()
        );
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
}

#[test]
fn library_rejects_unsafe_group_snapshots() {
    let (_temp, engine) = fixture();
    let file = engine.data.join("instgroups.json");
    let outside = engine.home.join("groups.json");
    let groups = br#"{"formatVersion":1,"groups":{"Untrusted":{"instances":["Seed"]}}}"#;
    fs::write(&outside, groups).unwrap();
    let check = || {
        let library = list(&engine);
        assert_eq!(library.instances.len(), 1);
        assert_eq!(library.instances[0].id, "Seed");
        assert!(library.instances[0].group.is_none());
        assert!(library.groups.is_empty());
        assert_eq!(
            engine
                .instances_creation_position(("Zulu".into(), String::new()))
                .unwrap(),
            1
        );
        assert!(engine.read_groups().is_err());
        assert!(
            engine
                .edit_group(GroupChange::Create("New".into()))
                .is_err()
        );
    };
    symlink(&outside, &file).unwrap();
    check();
    assert_eq!(fs::read_link(&file).unwrap(), outside);
    assert_eq!(fs::read(&outside).unwrap(), groups);
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    check();
    fs::remove_dir(&file).unwrap();
    let size = 16 * 1024 * 1024 + 1;
    fs::File::create(&file).unwrap().set_len(size).unwrap();
    check();
    assert_eq!(fs::metadata(&file).unwrap().len(), size);
}

#[test]
#[cfg(target_os = "macos")]
fn localized_names_order_cards_and_creation_positions() {
    let (_temp, engine) = fixture();
    let root = engine.data.join("instances");
    for (id, name) in [
        ("Seed", "Pack 10"),
        ("Twin", "pack 2"),
        ("Third", "Éclair"),
        ("Fourth", "e\u{301}CLAIR"),
    ] {
        let folder = root.join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("instance.cfg"), format!("name={name}\n")).unwrap();
    }
    for mode in ["Name", "Playtime"] {
        engine
            .settings_update(Config::from([("InstSortMode".into(), mode.into())]))
            .unwrap();
        let rows = list(&engine).instances;
        assert_eq!(rows.len(), 4);
        assert!(
            rows[..2]
                .iter()
                .all(|row| matches!(row.id.as_str(), "Third" | "Fourth"))
        );
        assert_eq!(rows[2].name, "pack 2");
        assert_eq!(rows[3].name, "Pack 10");
        for (name, expected) in [("ÉCLAIR", 2), ("Pack 2", 3), ("pack 9", 3), ("pack 10", 4)] {
            assert_eq!(
                engine
                    .instances_creation_position((name.into(), String::new()))
                    .unwrap(),
                expected
            );
        }
    }
}

#[test]
fn tied_launches_preserve_directory_order_and_first_root_precedence() {
    let (_temp, engine) = fixture();
    engine
        .settings_update(Config::from([
            ("InstSortMode".into(), "LastLaunch".into()),
            ("AdditionalInstanceDirs".into(), r#"["extra"]"#.into()),
        ]))
        .unwrap();
    let root = engine.data.join("instances");
    for id in ["Zulu", "Alpha", "Middle", "Beta", "Omega"] {
        let folder = root.join(id);
        fs::create_dir(&folder).unwrap();
        fs::write(
            folder.join("instance.cfg"),
            "name=Same\nlastLaunchTime=1700000000123\n",
        )
        .unwrap();
    }
    let duplicate = engine.data.join("extra/Seed");
    fs::create_dir_all(&duplicate).unwrap();
    fs::write(duplicate.join("instance.cfg"), "name=Second\n").unwrap();
    let expected: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|id| root.join(id).join("instance.cfg").is_file())
        .collect();
    let rows = list(&engine).instances;
    assert_eq!(
        rows.iter().map(|row| &row.id).collect::<Vec<_>>(),
        expected.iter().collect::<Vec<_>>()
    );
    assert_eq!(
        rows.iter().find(|row| row.id == "Seed").unwrap().path,
        root.join("Seed")
    );
    let mut sorted = expected;
    sorted.sort();
    assert_eq!(
        engine
            .instance_folders()
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        sorted
    );
}

#[test]
fn library_changes_persist_with_distinct_copy_identity_and_order() {
    let (_temp, engine) = fixture();
    let view = list(&engine);
    let first = &view.instances[0];
    assert_eq!(first.last_launch, 1700000000123_u64);
    assert_eq!(first.play_time, 420);
    assert_eq!(first.play_time_label, "7min 0s");
    assert_eq!(first.loaders, ["fabric"]);
    assert_eq!(
        first.game_root,
        engine.data.join("instances/Seed/.minecraft")
    );
    assert!(first.min_mib.is_none());
    assert!(!first.locked);
    for (name, group, position) in [
        ("Alpha", "", 0),
        ("seed", "", 1),
        ("Zulu", "", 1),
        ("Zulu", "Other", 0),
    ] {
        let placed = engine
            .instances_creation_position((name.into(), group.into()))
            .unwrap();
        assert_eq!(placed, position);
    }
    let edit = engine.for_editor(first);
    edit.instances_memory(Some(MemoryLimits {
        minimum_mib: Some(256),
        maximum_mib: 2048,
    }))
    .unwrap();
    assert_eq!(list(&engine).instances[0].min_mib, Some(256));
    for (minimum_mib, maximum_mib) in [
        (Some(0), 2048),
        (Some(512), 511),
        (None, 0),
        (None, u32::MAX),
    ] {
        assert!(
            edit.instances_memory(Some(MemoryLimits {
                minimum_mib,
                maximum_mib
            }))
            .is_err()
        );
    }
    assert_eq!(list(&engine).instances[0].max_mib, Some(2048));
    edit.instances_memory(Some(MemoryLimits {
        minimum_mib: None,
        maximum_mib: 128,
    }))
    .unwrap();
    assert_eq!(list(&engine).instances[0].min_mib, Some(128));
    edit.instances_memory(None).unwrap();
    assert!(list(&engine).instances[0].min_mib.is_none());
    engine
        .edit_group(GroupChange::Create("Before".into()))
        .unwrap();
    engine
        .edit_group(GroupChange::Create("Empty".into()))
        .unwrap();
    engine
        .edit_group(GroupChange::Assign {
            instance: "Seed".into(),
            group: "Before".into(),
        })
        .unwrap();
    let source = list(&engine)
        .instances
        .into_iter()
        .find(|row| row.id == "Seed")
        .unwrap();
    engine
        .for_editor(&source)
        .instances_copy(CopyRequest {
            name: "Duplicate".into(),
            excluded: [CopyPart::Playtime].into(),
            ..Default::default()
        })
        .unwrap();
    engine
        .edit_group(GroupChange::Rename {
            from: "Before".into(),
            to: "After".into(),
        })
        .unwrap();
    engine
        .edit_group(GroupChange::Icon {
            name: "After".into(),
            key: "grass".into(),
        })
        .unwrap();
    let (engine, _) = Engine::open(engine.data.clone(), engine.home.clone()).unwrap();
    let view = list(&engine);
    assert_eq!(view.groups, ["After", "Empty"]);
    assert_eq!(view.group_icons["After"], "grass");
    let copy = &view.instances[0];
    assert_eq!(copy.group.as_deref(), Some("After"));
    assert_eq!(copy.name, "Duplicate");
    assert_ne!(copy.uuid, first.uuid);
    assert_eq!(copy.last_launch, 0);
    assert_eq!(copy.play_time, 0);
    let renamed = engine
        .for_editor(copy)
        .rename_instance(RenameInstance {
            name: "Seed".into(),
            rename_folder: true,
        })
        .unwrap();
    assert_eq!(renamed, "Seed(1)");
    assert_eq!(engine.read_groups().unwrap().group_of("Seed(1)"), "After");
    let mut stale = list(&engine)
        .instances
        .into_iter()
        .find(|row| row.id == renamed)
        .unwrap();
    stale.uuid = "stale".into();
    assert!(
        engine
            .for_editor(&stale)
            .rename_instance(RenameInstance {
                name: "Ignored".into(),
                rename_folder: false
            })
            .is_err()
    );
    engine
        .edit_group(GroupChange::Remove("After".into()))
        .unwrap();
    assert_eq!(list(&engine).groups, ["Empty"]);
}

#[test]
fn editor_rename_preserves_identity_and_refuses_reused_directories() {
    let (_temp, engine) = fixture();
    let row = list(&engine).instances.remove(0);
    let editor = engine.for_editor(&row);
    let change = |name: &str, rename_folder| RenameInstance {
        name: name.into(),
        rename_folder,
    };
    assert!(engine.rename_instance(change("Unbound", false)).is_err());
    assert!(editor.rename_instance(change("   ", true)).is_err());
    assert_eq!(
        editor
            .rename_instance(change(" Name only ", false))
            .unwrap(),
        "Seed"
    );
    let renamed = list(&engine).instances.remove(0);
    assert_eq!(renamed.name, "Name only");
    assert!(renamed.same_instance(&row));
    assert_eq!(
        editor.rename_instance(change("Moved", true)).unwrap(),
        "Moved"
    );
    let moved = list(&engine).instances.remove(0);
    assert_eq!(moved.uuid, row.uuid);
    assert_eq!(moved.directory_identity, row.directory_identity);
    assert_eq!(moved.name, "Moved");
    fs::create_dir_all(row.path.join(".minecraft")).unwrap();
    let original = fs::read(moved.path.join("instance.cfg")).unwrap();
    fs::write(row.path.join("instance.cfg"), &original).unwrap();
    assert!(editor.rename_instance(change("Stale", false)).is_err());
    assert_eq!(fs::read(row.path.join("instance.cfg")).unwrap(), original);
    let current = engine.for_editor(&moved);
    assert_eq!(
        current.rename_instance(change("Next", false)).unwrap(),
        "Moved"
    );
    assert_eq!(
        read_config(&moved.path.join("instance.cfg")).unwrap()["name"],
        "Next"
    );
}

#[test]
fn failed_environment_writes_restore_group_files_without_overwriting_later_edits() {
    let (_temp, engine) = fixture();
    let file = engine.data.join("instgroups.json");
    let before = br#"{"formatVersion":"1","extra":true, "groups":{"A":{"instances":["Seed"]}}}"#;
    let fail = |change: &GroupChange| -> Reply<()> {
        assert_eq!(change, &GroupChange::Create("B".into()));
        assert!(engine.read_groups()?.names().contains(&"B".into()));
        Err("Environment save failed".into())
    };
    for initial in [None, Some(before.as_slice())] {
        if let Some(data) = initial {
            fs::write(&file, data).unwrap();
        }
        let edit = GroupChange::Create(" B ".into());
        assert_eq!(
            engine.edit_group_and_save((edit, fail)).unwrap_err(),
            "Environment save failed"
        );
        assert_eq!(fs::read(&file).ok().as_deref(), initial);
    }
    for edit in [
        GroupChange::Rename {
            from: "A".into(),
            to: "B".into(),
        },
        GroupChange::Remove("A".into()),
    ] {
        let fail = |_: &GroupChange| -> Reply<()> { Err("Save failed".into()) };
        assert_eq!(
            engine.edit_group_and_save((edit, fail)).unwrap_err(),
            "Save failed"
        );
        assert_eq!(fs::read(&file).unwrap(), before);
    }
    let next = br#"{"formatVersion":"1","groups":{"B":{"instances":["Seed"]}}}"#;
    let conflict = |_: &GroupChange| -> Reply<()> {
        fs::write(&file, next).unwrap();
        Err("Environment save failed".into())
    };
    let result = engine.edit_group_and_save((GroupChange::Create("B".into()), conflict));
    assert!(result.unwrap_err().contains("Could not restore"));
    assert_eq!(fs::read(&file).unwrap(), next);
}

#[test]
fn failed_environment_save_preserves_identical_group_replacements() {
    for existing in [false, true] {
        let (_temp, engine) = fixture();
        let file = engine.data.join("instgroups.json");
        if existing {
            engine.edit_group(GroupChange::Create("A".into())).unwrap();
        }
        let mut replacement = None;
        let fail = |_: &GroupChange| -> Reply<()> {
            let bytes = fs::read(&file).unwrap();
            fs::remove_file(&file).unwrap();
            fs::write(&file, &bytes).unwrap();
            replacement = Some((identity(&fs::metadata(&file).unwrap()), bytes));
            Err("Environment save failed".into())
        };
        let error = engine
            .edit_group_and_save((GroupChange::Create("B".into()), fail))
            .unwrap_err();
        assert!(error.contains("Environment save failed"));
        assert!(error.contains("Could not restore"));
        let (expected, bytes) = replacement.unwrap();
        assert_eq!(identity(&fs::metadata(&file).unwrap()), expected);
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
}

#[test]
fn failed_environment_save_preserves_groups_after_directory_replacement() {
    for existing in [false, true] {
        let (temp, engine) = fixture();
        let file = engine.data.join("instgroups.json");
        let moved = temp.path().join("moved");
        if existing {
            engine.edit_group(GroupChange::Create("A".into())).unwrap();
        }
        let fail = |_: &GroupChange| -> Reply<()> {
            fs::rename(&engine.data, &moved).unwrap();
            fs::create_dir(&engine.data).unwrap();
            fs::rename(moved.join("instgroups.json"), &file).unwrap();
            Err("Environment save failed".into())
        };
        let error = engine
            .edit_group_and_save((GroupChange::Create("B".into()), fail))
            .unwrap_err();
        assert!(error.contains("Could not restore"));
        assert!(
            engine
                .read_groups()
                .unwrap()
                .names()
                .contains(&"B".to_owned())
        );
        assert!(!moved.join("instgroups.json").exists());
        assert_eq!(fs::read_dir(&engine.data).unwrap().count(), 1);
    }
}

#[test]
fn failed_environment_save_refuses_to_follow_a_relinked_group_directory() {
    let (temp, engine) = fixture();
    let moved = temp.path().join("moved");
    let fail = |_: &GroupChange| -> Reply<()> {
        fs::rename(&engine.data, &moved).unwrap();
        symlink(&moved, &engine.data).unwrap();
        Err("Environment save failed".into())
    };
    let error = engine
        .edit_group_and_save((GroupChange::Create("B".into()), fail))
        .unwrap_err();
    assert!(error.contains("Could not restore"));
    let bytes = fs::read(moved.join("instgroups.json")).unwrap();
    assert!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["groups"]["B"].is_object()
    );
}

#[test]
fn group_save_rejects_linked_files_and_directories_before_calling_save() {
    let (temp, engine) = fixture();
    let file = engine.data.join("instgroups.json");
    let target = temp.path().join("target");
    let bytes = br#"{"formatVersion":"1","groups":{}}"#;
    fs::write(&target, bytes).unwrap();
    let reject = || {
        let save = |_: &GroupChange| -> Reply<()> { panic!("Unexpected save") };
        assert!(
            engine
                .edit_group_and_save((GroupChange::Create("B".into()), save))
                .is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), bytes);
    };
    symlink(&target, &file).unwrap();
    reject();
    fs::remove_file(&file).unwrap();
    fs::hard_link(&target, &file).unwrap();
    reject();
    fs::remove_file(&file).unwrap();
    let moved = temp.path().join("moved");
    fs::rename(&engine.data, &moved).unwrap();
    symlink(&moved, &engine.data).unwrap();
    reject();
    assert!(!moved.join("instgroups.json").exists());
}

#[test]
fn failed_environment_save_preserves_a_newer_revision_of_the_same_group_file() {
    let (_temp, engine) = fixture();
    let file = engine.data.join("instgroups.json");
    let fail = |_: &GroupChange| -> Reply<()> {
        File::open(&file)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        Err("Environment save failed".into())
    };
    let error = engine
        .edit_group_and_save((GroupChange::Create("B".into()), fail))
        .unwrap_err();
    assert!(error.contains("Could not restore"));
    assert_eq!(
        fs::metadata(&file).unwrap().modified().unwrap(),
        std::time::UNIX_EPOCH
    );
}

#[test]
fn unchanged_group_rename_keeps_the_group_file_and_skips_environment_writes() {
    let (_temp, engine) = fixture();
    engine
        .edit_group(GroupChange::Create("Hill".into()))
        .unwrap();
    let path = engine.data.join("instgroups.json");
    let original = fs::read(&path).unwrap();
    let before = identity(&path.metadata().unwrap());
    let rename = |from: &str, to: &str| GroupChange::Rename {
        from: from.to_owned(),
        to: to.to_owned(),
    };
    for to in ["Hill", "  Hill "] {
        assert_eq!(
            engine
                .edit_group_and_save((rename("Hill", to), |_| panic!()))
                .unwrap(),
            rename("Hill", "Hill")
        );
        assert_eq!(identity(&path.metadata().unwrap()), before);
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    assert!(engine.edit_group(rename("Absent", "Absent")).is_err());
}

#[test]
fn group_save_reports_normalized_names_and_rejects_stale_or_conflicting_edits() {
    let (_temp, engine) = fixture();
    let original = list(&engine).instances.remove(0);
    let editor = engine.for_editor(&original);
    let queued = engine
        .queue(Engine::edit_group, GroupChange::Create("  Hill  ".into()))
        .unwrap();
    assert_eq!(
        queued.recv_blocking().unwrap().unwrap(),
        GroupChange::Create("Hill".into())
    );
    let move_to = |group: &str| GroupChange::Assign {
        instance: original.id.clone(),
        group: group.into(),
    };
    assert_eq!(
        editor.edit_group(move_to(" Hill ")).unwrap(),
        move_to("Hill")
    );
    engine
        .edit_group(GroupChange::Create("Empty".into()))
        .unwrap();
    let groups = engine.data.join("instgroups.json");
    let saved = fs::read(&groups).unwrap();
    for invalid in [
        GroupChange::Create("Empty".into()),
        GroupChange::Create("  ".into()),
        GroupChange::Create("🐑".repeat(65)),
        GroupChange::Rename {
            from: "Hill".into(),
            to: " Empty ".into(),
        },
        GroupChange::Rename {
            from: "Absent".into(),
            to: "New".into(),
        },
        GroupChange::Remove("Unknown".into()),
        GroupChange::Icon {
            name: "Hill".into(),
            key: "../other".into(),
        },
        move_to("line\nbreak"),
    ] {
        assert!(engine.edit_group(invalid).is_err());
        assert_eq!(fs::read(&groups).unwrap(), saved);
    }
    let staging = engine.library.creating.lock().unwrap();
    assert!(
        engine
            .edit_group(GroupChange::Remove("Empty".into()))
            .is_err()
    );
    drop(staging);
    assert_eq!(fs::read(&groups).unwrap(), saved);
    let replaced = original.path.with_file_name("Replaced");
    fs::rename(&original.path, &replaced).unwrap();
    fs::create_dir_all(original.path.join(".minecraft")).unwrap();
    fs::copy(
        replaced.join("instance.cfg"),
        original.path.join("instance.cfg"),
    )
    .unwrap();
    assert!(editor.edit_group(move_to("Empty")).is_err());
    assert_eq!(fs::read(&groups).unwrap(), saved);
    engine.edit_group(move_to("")).unwrap();
    let view = list(&engine);
    assert_eq!(view.groups, ["Empty", "Hill"]);
    assert!(
        view.instances
            .iter()
            .all(|instance| instance.group.is_none())
    );
}

#[test]
fn settings_transactions_are_validated_and_redacted() {
    let (_temp, engine) = fixture();
    let defaults = engine.global_snapshot(false).unwrap();
    assert_eq!(defaults.values["ResourceManagement"], "true");
    assert_eq!(defaults.values["InactiveInstanceFPS"], "30");
    let updated = engine
        .settings_update(crate::Config::from([
            ("RequestTimeout".into(), "27".into()),
            ("ProxyPass".into(), "synthetic-password".into()),
            ("ResourceManagement".into(), "false".into()),
            ("ActiveInstanceFPS".into(), "120".into()),
            ("InactiveInstanceFPS".into(), "45".into()),
            ("HiddenInstanceFPS".into(), "10".into()),
            (
                "ResourceURLOverride".into(),
                "http://example.invalid:80/cache?custom=1#section".into(),
            ),
            (
                "LegacyFMLLibsURLOverride".into(),
                "http://[::1]:8080/cache".into(),
            ),
            ("JvmArgs".into(), "-Dfirst=true\n-Dsecond=true".into()),
            ("PinnedJavaPaths".into(), json!({"invalid":""}).to_string()),
        ]))
        .unwrap();
    assert_eq!(updated.values["ProxyPass"], "••••••••");
    assert!(
        !updated
            .values
            .values()
            .any(|value| value.contains("synthetic-password"))
    );
    assert_eq!(
        updated.values["ResourceURLOverride"],
        "https://example.invalid:80/cache/?custom=1#section"
    );
    assert_eq!(
        updated.values["LegacyFMLLibsURLOverride"],
        "http://[::1]:8080/cache/"
    );
    assert_eq!(updated.values["JvmArgs"], "-Dfirst=true -Dsecond=true");
    let raw = engine.global().unwrap();
    for changes in [
        json!({"RequestTimeout":"5","ProxyPort":"66000"}),
        json!({"JvmArgs":"-Xmx4G"}),
        json!({"InstanceDir":"../home"}),
        json!({"InstanceDir":"assets"}),
        json!({"MinMemAlloc":"1048576"}),
        json!({"ActiveInstanceFPS":"-1"}),
        json!({"InactiveInstanceFPS":"1001"}),
        json!({"HiddenInstanceFPS":"0","ResourceManagement":"true"}),
        json!({"MuteBackgroundInstances":"maybe"}),
        json!({"accounts":"unsupported"}),
    ] {
        assert!(
            engine
                .settings_update(serde_json::from_value(changes).unwrap())
                .is_err()
        );
        assert_eq!(engine.global().unwrap(), raw);
    }
    engine
        .settings_update(crate::Config::from([(
            "ProxyPass".into(),
            "••••••••".into(),
        )]))
        .unwrap();
    assert_eq!(engine.global().unwrap()["ProxyPass"], "synthetic-password");
    engine
        .settings_update(crate::Config::from([("ProxyPass".into(), "".into())]))
        .unwrap();
    assert_eq!(engine.global().unwrap()["ProxyPass"], "");
}

#[test]
fn instance_overrides_validate_atomically_and_preview_is_read_only() {
    let (_temp, engine) = fixture();
    let engine = engine.for_editor(&list(&engine).instances[0]);
    let get = || engine.instances_settings(()).unwrap();
    let values = get();
    assert_eq!(values.values["OverrideMemory"], false);
    assert_eq!(values.values["ShowConsole"], true);
    assert!(values.capabilities.pane_window_managed);
    let changes = fields(
        json!({"OverrideMemory":true,"MinMemAlloc":3072,"MaxMemAlloc":512,
        "OverrideEnv":true,"Env":{"EDITOR_TEST":"test value"},"OverrideGameTime":true,"CountGameTime":false,
        "ShowConsole":false,"OverrideWindow":true,"MinecraftWinWidth":1920}),
    );
    let preview = engine.instance_settings_preview(&changes).unwrap();
    assert_eq!(preview.values["MaxMemAlloc"], 3072);
    assert_eq!(get().values["OverrideMemory"], false);
    let updated = engine.instances_settings_update(changes).unwrap();
    assert_eq!(updated.values["Env"]["EDITOR_TEST"], "test value");
    assert_eq!(updated.values["MinMemAlloc"], 512);
    let rows = list(&engine);
    let view = &rows.instances[0];
    assert_eq!(view.max_mib, Some(3072));
    assert!(!view.count_game_time);
    assert!(!view.console.unwrap()[0]);
    assert_eq!(view.window_size, Some([1920, 480]));
    assert!(rows.global_playtime.is_none());
    let config = engine.instance("Seed").unwrap().join("instance.cfg");
    let saved = fs::read(&config).unwrap();
    for invalid in [
        json!({"MaxMemAlloc":4096,"Env":[]}),
        json!({"OverrideWindow":1}),
        json!({"JvmArgs":"-version:17"}),
        json!({"ModDownloadLoaders":["forge","forge"]}),
        json!({"GlobalDataPacksPath":"../outside"}),
        json!({"UseAccountForInstance":true,"InstanceAccountId":"ffffffffffffffffffffffffffffffff"}),
        json!({"JoinServerOnLaunch":true,"JoinWorldOnLaunch":"missing"}),
    ] {
        assert!(engine.instances_settings_update(fields(invalid)).is_err());
        assert_eq!(fs::read(&config).unwrap(), saved);
    }
    let cleared = engine
        .instances_settings_update(fields(
            json!({"OverrideMemory":false,"OverrideWindow":false}),
        ))
        .unwrap();
    assert_eq!(
        cleared.values["MaxMemAlloc"],
        values.defaults["MaxMemAlloc"]
    );
    let config = read_config(&config).unwrap();
    assert!(!config.contains_key("MinMemAlloc"));
    assert!(!config.contains_key("MinecraftWinWidth"));
    assert_eq!(config["OverrideMiscellaneous"], "false");
}

#[test]
fn notes_are_revision_checked_and_locked_files_are_protected() {
    let (_temp, engine) = fixture();
    let path = engine.instance("Seed").unwrap();
    let game = path.join(".minecraft");
    fs::create_dir_all(game.join("mods")).unwrap();
    fs::write(game.join("mods/a.jar.disabled"), b"mod").unwrap();
    fs::create_dir(game.join("logs")).unwrap();
    fs::write(game.join("logs/latest.log"), b"sample\0\n").unwrap();
    assert!(engine.instance_details(()).is_err());
    let editor = engine.for_editor(&list(&engine).instances[0]);
    let details = editor.instance_details(()).unwrap();
    assert_eq!(
        details.mods,
        [ModSummary {
            name: "a.jar.disabled".into(),
            enabled: false
        }]
    );
    assert_eq!(details.latest_log, "sample\n");
    assert_eq!(editor.latest_instance_log(()).unwrap(), details.latest_log);
    let mut save = details.notes.unwrap();
    save.text = "line 1\nline 2".into();
    let saved = editor.save_notes(save.clone()).unwrap();
    assert!(editor.save_notes(save).is_err());
    let lock = engine.lock_instance("Seed").unwrap();
    assert!(list(&engine).instances[0].locked);
    assert!(
        editor
            .save_notes(InstanceNotes {
                text: "changed".into(),
                revision: saved.revision.clone()
            })
            .is_err()
    );
    drop(lock);
    assert_eq!(editor.instance_details(()).unwrap().notes.unwrap(), saved);
    assert_eq!(saved.text, "line 1\nline 2");
    fs::remove_dir_all(&game).unwrap();
    symlink(&engine.home, &game).unwrap();
    assert!(editor.instance_details(()).is_err());
    assert!(editor.latest_instance_log(()).is_err());
    assert!(
        editor
            .instances_copy(CopyRequest {
                name: "Unsafe".into(),
                ..Default::default()
            })
            .is_err()
    );
}

#[test]
fn library_refresh_survives_a_missing_secondary_folder_without_allowing_incomplete_edits() {
    let (_temp, engine) = fixture();
    engine
        .settings_update(crate::Config::from([(
            "AdditionalInstanceDirs".into(),
            r#"["other"]"#.into(),
        )]))
        .unwrap();
    let extra = engine.data.join("other");
    let held = engine.home.join("held");
    fs::create_dir(extra.join("Oak")).unwrap();
    fs::write(
        extra.join("Oak/instance.cfg"),
        "InstanceType=OneSix\nname=Oak\n",
    )
    .unwrap();
    assert_eq!(list(&engine).instances.len(), 2);
    let saved = fs::read(engine.data.join("sheeplauncher.cfg")).unwrap();
    fs::rename(&extra, &held).unwrap();
    let library = list(&engine);
    assert_eq!(library.instances.len(), 1);
    assert_eq!(library.instances[0].id, "Seed");
    assert!(engine.instance_folders().is_err());
    assert_eq!(engine.instances_creation_roots(()).unwrap().roots.len(), 1);
    assert!(!extra.exists());
    assert_eq!(
        fs::read(engine.data.join("sheeplauncher.cfg")).unwrap(),
        saved
    );
    fs::rename(&held, &extra).unwrap();
    assert_eq!(list(&engine).instances.len(), 2);
    assert_eq!(engine.instance_folders().unwrap().len(), 2);
    fs::rename(&extra, &held).unwrap();
    symlink(&held, &extra).unwrap();
    assert!(engine.load_library().is_err());
}

#[test]
fn creation_sources_filter_unusable_roots_and_track_template_identity() {
    let (_temp, engine) = fixture();
    let template = engine.data.join("instance-template");
    let primary = engine.data.join("instances");
    let other = engine.data.join("other");
    assert!(engine.instances_template(()).unwrap().is_none());
    engine
        .settings_update(crate::Config::from([(
            "AdditionalInstanceDirs".into(),
            "[\"other\"]".into(),
        )]))
        .unwrap();
    let roots = engine.instances_creation_roots(()).unwrap();
    assert!(roots.last_used.is_empty());
    assert!(roots.roots[0].primary);
    assert!(!roots.roots[1].primary);
    fs::set_permissions(&primary, fs::Permissions::from_mode(0o500)).unwrap();
    let roots = engine.instances_creation_roots(()).unwrap();
    fs::set_permissions(&primary, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(roots.roots.len(), 1);
    assert_eq!(roots.roots[0].path, other.to_str().unwrap());
    assert!(!roots.roots[0].primary);

    symlink(&other, &template).unwrap();
    assert!(engine.instances_template(()).unwrap().is_none());
    fs::remove_file(&template).unwrap();
    fs::create_dir(&template).unwrap();
    let first = engine.instances_template(()).unwrap().unwrap();
    fs::rename(&template, engine.data.join("old-template")).unwrap();
    fs::create_dir(&template).unwrap();
    let second = engine.instances_template(()).unwrap().unwrap();
    assert_ne!(first, second);
    symlink(&engine.home, other.join(".tmp")).unwrap();
    assert!(engine.instances_template(()).unwrap().is_none());
}

#[test]
fn folder_rename_rollback_does_not_follow_a_replacement_or_a_relinked_parent() {
    let (_temp, engine) = fixture();
    let source = engine.instance("Seed").unwrap();
    let destination = source.with_file_name("NewName");
    let moved = source.with_file_name("Kept");
    let lock = engine.lock_instance("Seed").unwrap();
    move_instance_directory(&lock, &source, &destination).unwrap();
    fs::rename(&destination, &moved).unwrap();
    fs::create_dir(&destination).unwrap();
    fs::write(destination.join("witness"), "unrelated").unwrap();
    assert!(move_instance_directory(&lock, &destination, &source).is_err());
    assert!(!source.exists());
    assert_eq!(
        fs::read_to_string(destination.join("witness")).unwrap(),
        "unrelated"
    );
    let linked = engine.home.join("linked");
    symlink(source.parent().unwrap(), &linked).unwrap();
    assert!(move_instance_directory(&lock, &moved, &linked.join("Seed")).is_err());
    assert!(moved.join("instance.cfg").is_file());
    move_instance_directory(&lock, &moved, &source).unwrap();
    assert!(source.join("instance.cfg").is_file());
}

#[test]
fn creation_uses_configured_root_and_rechecks_template_and_staging() {
    let (_temp, engine) = fixture();
    let root = engine.data.join("second");
    let template = engine.data.join("instance-template");
    fs::create_dir(&template).unwrap();
    fs::write(template.join("options.txt"), b"options").unwrap();
    engine
        .settings_update(crate::Config::from([
            ("AdditionalInstanceDirs".into(), "[\"second\"]".into()),
            (
                "DownloadGameFilesDuringInstanceCreation".into(),
                "false".into(),
            ),
        ]))
        .unwrap();
    let roots = engine.instances_creation_roots(()).unwrap();
    assert_eq!(roots.roots[1].path, root.to_str().unwrap());
    let revision = engine.instances_template(()).unwrap().unwrap();
    let settings = CreationSettings {
        name: "Test".into(),
        group: "Mine".into(),
        root: Some(root.to_str().unwrap().to_owned()),
        template_id: Some(revision),
        ..Default::default()
    };
    let create = || {
        engine.create_local(
            &settings,
            "1.21.1",
            Some(("net.fabricmc.fabric-loader", "2.0")),
        )
    };
    let index = engine.data.join("meta/net.minecraft");
    let loader = engine.data.join("meta/net.fabricmc.fabric-loader");
    for (uid, folder) in [
        ("net.minecraft", &index),
        ("net.fabricmc.fabric-loader", &loader),
    ] {
        fs::create_dir_all(folder).unwrap();
        let version = if uid == "net.minecraft" {
            "1.21.1"
        } else {
            "2.0"
        };
        fs::write(
            folder.join("index.json"),
            json!({"formatVersion":1,"uid":uid,"name":uid,"versions":[
                {"version":version,"type":"release","releaseTime":"2024-08-08T00:00:00Z"}
            ]})
            .to_string(),
        )
        .unwrap();
    }
    assert_eq!(create().unwrap().id, "Test");
    assert_eq!(
        fs::read(root.join("Test/minecraft/options.txt")).unwrap(),
        b"options"
    );
    assert_eq!(
        engine.instances_creation_roots(()).unwrap().last_used,
        root.to_str().unwrap()
    );
    symlink(&engine.home, template.join("outside")).unwrap();
    assert!(create().is_err());
    assert!(!root.join("Test(1)").exists());
    fs::remove_file(template.join("outside")).unwrap();
    fs::rename(&template, engine.data.join("old")).unwrap();
    fs::create_dir(&template).unwrap();
    assert!(create().is_err());
    fs::remove_dir(root.join(".tmp")).unwrap();
    symlink(&engine.home, root.join(".tmp")).unwrap();
    assert_eq!(engine.instances_creation_roots(()).unwrap().roots.len(), 1);
    assert!(create().is_err());
}

#[test]
fn copy_filters_and_linked_saves_protect_source_metadata() {
    let (_temp, engine) = fixture();
    let source = engine.instance("Seed").unwrap();
    let game = source.join(".minecraft");
    for directory in [
        "mods",
        "mods-backup",
        "config",
        "saves",
        "resourcepacks",
        "shaderpacks",
        "screenshots",
    ] {
        fs::create_dir_all(game.join(directory)).unwrap();
        fs::write(game.join(directory).join("check"), b"original").unwrap();
    }
    let editor = engine.for_editor(&list(&engine).instances[0]);
    assert!(
        engine
            .instances_copy(CopyRequest {
                name: "Unbound".into(),
                ..Default::default()
            })
            .is_err()
    );
    let new_id = editor
        .instances_copy(CopyRequest {
            name: "Filtered".into(),
            excluded: [CopyPart::Mods, CopyPart::Screenshots].into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(new_id, "Filtered");
    let library = list(&engine);
    let copy = library
        .instances
        .iter()
        .find(|row| row.id == new_id)
        .unwrap();
    assert_eq!(copy.play_time, 420);
    let filtered = engine.instance("Filtered").unwrap().join(".minecraft");
    assert!(!filtered.join("mods").exists() && !filtered.join("config").exists());
    assert!(!filtered.join("screenshots").exists());
    assert!(filtered.join("mods-backup/check").exists());
    for options in [
        CopyRequest {
            mode: CopyMode::HardLinks,
            ..Default::default()
        },
        CopyRequest {
            mode: CopyMode::SymbolicLinks,
            private_saves: true,
            ..Default::default()
        },
        CopyRequest {
            mode: CopyMode::SymbolicLinks,
            recursive: true,
            private_saves: true,
            excluded: [CopyPart::Saves].into(),
            ..Default::default()
        },
        CopyRequest {
            mode: CopyMode::Files,
            recursive: true,
            ..Default::default()
        },
        CopyRequest {
            mode: CopyMode::SymbolicLinks,
            excluded: [CopyPart::Mods].into(),
            ..Default::default()
        },
    ] {
        assert!(
            editor
                .instances_copy(CopyRequest {
                    name: "Invalid".into(),
                    ..options
                })
                .is_err()
        );
        assert!(!source.with_file_name("Invalid").exists());
    }
    for (name, mode) in [
        ("Hard", CopyMode::HardLinks),
        ("Sym", CopyMode::SymbolicLinks),
    ] {
        editor
            .instances_copy(CopyRequest {
                name: name.into(),
                mode,
                recursive: true,
                private_saves: true,
                ..Default::default()
            })
            .unwrap();
        let dest = engine.instance(name).unwrap();
        let copied = dest.join(".minecraft");
        assert_ne!(
            identity(&fs::metadata(dest.join("instance.cfg")).unwrap()),
            identity(&fs::metadata(source.join("instance.cfg")).unwrap())
        );
        assert_eq!(
            identity(&fs::metadata(copied.join("mods/check")).unwrap()),
            identity(&fs::metadata(game.join("mods/check")).unwrap())
        );
        assert_ne!(
            identity(&fs::metadata(copied.join("saves/check")).unwrap()),
            identity(&fs::metadata(game.join("saves/check")).unwrap())
        );
        assert_eq!(
            read_config(&dest.join("instance.cfg")).unwrap()["linkedInstances"],
            "[\"Seed\"]"
        );
        let permissions = copied.join("allowed_symlinks.txt");
        if name == "Sym" {
            assert_eq!(
                fs::read_to_string(permissions).unwrap(),
                format!("{}\n", game.display())
            );
        } else {
            assert!(!permissions.exists());
        }
    }
    let seed = list(&engine)
        .instances
        .into_iter()
        .find(|row| row.id == "Seed")
        .unwrap();
    assert!(
        matches!(engine.for_editor(&seed).instances_remove(None), Err(e) if e.contains("linked"))
    );
    let error = engine
        .for_editor(&seed)
        .rename_instance(RenameInstance {
            name: "Moved".into(),
            rename_folder: true,
        })
        .unwrap_err();
    assert!(error.contains("linked"));
}

#[test]
fn failed_trash_requires_current_identity_and_preserves_symlink_targets() {
    let (_temp, engine) = fixture();
    let path = engine.instance("Seed").unwrap();
    let parent = path.parent().unwrap();
    let witness = engine.data.join("witness");
    fs::write(&witness, b"keep").unwrap();
    symlink(&witness, path.join(".minecraft/outside")).unwrap();
    let writable = |enabled| {
        fs::set_permissions(
            parent,
            fs::Permissions::from_mode(if enabled { 0o700 } else { 0o500 }),
        )
        .unwrap()
    };
    let editor = engine.for_editor(&list(&engine).instances.remove(0));
    let request = || {
        let Removal::Confirm(token) = editor.instances_remove(None).unwrap() else {
            panic!("Permanent removal must require confirmation");
        };
        token
    };
    let confirm = |token| editor.instances_remove(Some(token));
    writable(false);
    let token = request();
    writable(true);
    let original = engine.data.join("original");
    fs::rename(&path, &original).unwrap();
    fs::create_dir(&path).unwrap();
    fs::create_dir(path.join(".minecraft")).unwrap();
    fs::copy(original.join("instance.cfg"), path.join("instance.cfg")).unwrap();
    let expired =
        "The instance changed or this confirmation expired. Try moving it to the Trash again.";
    assert_eq!(confirm(token).err().as_deref(), Some(expired));
    assert!(path.join("instance.cfg").is_file() && original.join("instance.cfg").is_file());
    fs::rename(&path, engine.data.join("replacement")).unwrap();
    fs::rename(&original, &path).unwrap();
    assert_eq!(confirm(token).err().as_deref(), Some(expired));
    writable(false);
    let token = request();
    writable(true);
    let config = path.join("instance.cfg");
    let mut raw = read_config(&config).unwrap();
    let mut replaced = raw.clone();
    replaced.insert("uuid".into(), uuid::Uuid::new_v4().simple().to_string());
    write_config(&config, &replaced).unwrap();
    assert_eq!(confirm(token).err().as_deref(), Some(expired));
    assert_eq!(read_config(&config).unwrap(), replaced);
    write_config(&config, &raw).unwrap();
    writable(false);
    let token = request();
    writable(true);
    raw.insert("notes".into(), "Changed".into());
    write_config(&config, &raw).unwrap();
    assert_eq!(confirm(token).err().as_deref(), Some(expired));
    assert!(path.is_dir());
    writable(false);
    let token = request();
    assert!(confirm(token).is_err());
    writable(true);
    assert!(matches!(
        confirm(token),
        Ok(Removal::Removed { warning: None })
    ));
    assert!(!path.exists());
    assert_eq!(fs::read(&witness).unwrap(), b"keep");
}

#[test]
fn permanent_removal_rejects_replaced_shortcuts_after_the_trash_prompt() {
    let (_temp, engine) = fixture();
    let path = engine.instance("Seed").unwrap();
    let cfg = path.join("instance.cfg");
    let app = engine.home.join("Seed.app");
    let moved = engine.home.join("Before.app");
    let script = app.join("Contents/MacOS/Run.command");
    let uuid = uuid::Uuid::new_v4().simple().to_string();
    let content = format!(
        "#!/bin/bash\nexec \"test\" \"--launch\" \"{uuid}\" \"--data\" \"{}\"\n",
        engine.data.display()
    );
    let create = || {
        fs::create_dir_all(script.parent().unwrap()).unwrap();
        fs::write(&script, &content).unwrap();
    };
    create();
    let mut config = read_config(&cfg).unwrap();
    config.insert("uuid".into(), uuid);
    config.insert(
        "shortcuts".into(),
        json!([{"name":"Seed","target":2,"filePath":app}]).to_string(),
    );
    write_config(&cfg, &config).unwrap();
    let editor = engine.for_editor(&list(&engine).instances.remove(0));
    let parent = path.parent().unwrap();
    let request = || {
        fs::set_permissions(parent, fs::Permissions::from_mode(0o500)).unwrap();
        let response = editor.instances_remove(None);
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).unwrap();
        let Removal::Confirm(token) = response.unwrap() else {
            panic!("Expected permanent removal prompt");
        };
        token
    };
    let token = request();
    fs::rename(&app, &moved).unwrap();
    create();
    assert!(editor.instances_remove(Some(token)).is_err());
    assert!(path.is_dir());
    assert!(moved.is_dir());
    assert_eq!(fs::read_to_string(&script).unwrap(), content);
    let token = request();
    fs::write(&script, content.replace("\"test\"", "\"else\"")).unwrap();
    assert!(editor.instances_remove(Some(token)).is_err());
    assert!(path.is_dir() && app.is_dir());
    let token = request();
    fs::rename(&app, engine.home.join("Elsewhere.app")).unwrap();
    assert!(editor.instances_remove(Some(token)).is_err());
    assert!(path.is_dir());
    let token = request();
    fs::rename(&moved, &app).unwrap();
    assert!(editor.instances_remove(Some(token)).is_err());
    assert!(path.is_dir() && app.is_dir());
    let token = request();
    assert!(matches!(
        editor.instances_remove(Some(token)),
        Ok(Removal::Removed { warning: None })
    ));
    assert!(!path.exists() && !app.exists());
    assert!(engine.home.join("Elsewhere.app").is_dir());
}

#[test]
fn icon_import_is_atomic_and_replacement_keeps_original_on_failure() {
    let (_temp, engine) = fixture();
    let sample = engine.home.join("sample.png");
    let replacement = engine.home.join("replacement.png");
    let red = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
    let blue = image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 255, 255]));
    red.save(&sample).unwrap();
    blue.save(&replacement).unwrap();
    let installed = engine.data.join("icons/sample.png");
    let import = |paths| engine.instances_icons_import(paths);
    assert!(import(vec![sample.clone(), engine.home.join("missing.png")]).is_err());
    assert!(!installed.exists());
    let catalog = import(vec![sample.clone()]).unwrap();
    assert_eq!(catalog.first_imported.as_deref(), Some("sample"));
    assert!(import(vec![sample.clone()]).is_err());
    let selected = &catalog.icons[0];
    let replace = |path: &Path| engine.instances_icons_replace((selected.clone(), path.to_owned()));
    assert!(replace(&engine.home.join("missing.png")).is_err());
    assert_eq!(image::open(&installed).unwrap().into_rgba8(), red);
    let updated = replace(&replacement).unwrap();
    assert_eq!(updated.icons[0].key, selected.key);
    assert_ne!(&updated.icons[0], selected);
    assert!(replace(&sample).is_err());
    assert!(engine.instances_icons_remove(selected.clone()).is_err());
    assert_eq!(image::open(&installed).unwrap().into_rgba8(), blue);
    assert_eq!(image::open(&sample).unwrap().into_rgba8(), red);
    let external = engine.home.join("external.png");
    fs::copy(&installed, &external).unwrap();
    fs::rename(&external, &installed).unwrap();
    assert!(
        engine
            .instances_icons_replace((updated.icons[0].clone(), sample.clone()))
            .is_err()
    );
    assert_eq!(image::open(&installed).unwrap().into_rgba8(), blue);
    let fresh = engine.instances_icons_list(()).unwrap().icons.remove(0);
    red.save(&installed).unwrap();
    assert!(
        engine
            .instances_icons_replace((fresh, replacement))
            .is_err()
    );
    assert_eq!(image::open(&installed).unwrap().into_rgba8(), red);
    let svg = engine.home.join("shape.svg");
    fs::write(&svg,r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="10"><rect width="16" height="10" fill="red"/></svg>"#).unwrap();
    import(vec![svg]).unwrap();
    assert_eq!(
        image::open(engine.data.join("icons/shape.png"))
            .unwrap()
            .width(),
        16
    );
}

#[test]
fn profiler_selection_checks_tool_layout_and_pins_identity() {
    let (_temp, engine) = fixture();
    use crate::{Profiler, ProfilerPath};
    let editor = engine.for_editor(&list(&engine).instances[0]);
    let tool = engine.home.join("JProfiler");
    let bin = tool.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("jprofiler"), b"").unwrap();
    fs::write(bin.join("agent.jar"), b"").unwrap();
    let checked = engine
        .settings_profiler_check(ProfilerPath {
            profiler: Profiler::JProfiler,
            path: tool.to_string_lossy().into_owned(),
            browse: false,
        })
        .unwrap();
    assert_eq!(Path::new(&checked), tool);
    engine
        .settings_update(crate::Config::from([
            ("JProfilerPath".into(), tool.to_string_lossy().into_owned()),
            ("JProfilerPort".into(), "42043".into()),
        ]))
        .unwrap();
    assert!(
        editor
            .instances_profiler(Some(Profiler::JProfiler))
            .is_err()
    );
    let choices = editor.instances_profiler(None).unwrap();
    assert!(choices.both_unavailable());
    assert_eq!(choices.selected, Some(Profiler::Disabled));
    fs::write(bin.join("jpenable"), b"").unwrap();
    fs::set_permissions(bin.join("jpenable"), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        editor
            .instances_profiler(Some(Profiler::JProfiler))
            .unwrap()
            .selected,
        Some(Profiler::JProfiler)
    );
    assert_eq!(
        engine.profiler_command("jprofiler", 123).unwrap()[1..],
        ["-d", "123", "--gui", "-p", "42043"]
    );
    assert_eq!(
        editor.instances_profiler(None).unwrap().selected,
        Some(Profiler::JProfiler)
    );
    let mut stale = list(&engine).instances.remove(0);
    stale.uuid = "stale".into();
    assert!(
        engine
            .for_editor(&stale)
            .instances_profiler(Some(Profiler::Disabled))
            .is_err()
    );
    assert_eq!(
        editor.instances_profiler(None).unwrap().selected,
        Some(Profiler::JProfiler)
    );
}

#[test]
fn hidden_instances_are_distinct_from_the_staging_directory() {
    let (_temp, engine) = fixture();
    let root = engine.data.join("instances");
    fs::rename(root.join("Seed"), root.join(".Hidden")).unwrap();
    fs::create_dir_all(root.join(".tmp")).unwrap();
    fs::copy(
        root.join(".Hidden/instance.cfg"),
        root.join(".tmp/instance.cfg"),
    )
    .unwrap();
    let rows = list(&engine);
    assert_eq!(rows.instances.len(), 1);
    assert_eq!(rows.instances[0].id, ".Hidden");
    assert!(engine.instance(".tmp").is_err());
    assert!(engine.instance(".Hidden").is_ok());
}

#[test]
fn simultaneous_global_edits_preserve_unrelated_preferences() {
    use std::sync::Barrier;
    let (_temp, engine) = fixture();
    let gate = Barrier::new(4);
    let engine = &engine;
    let gate = &gate;
    std::thread::scope(|scope| {
        scope.spawn(move || {
            gate.wait();
            engine
                .settings_update(crate::Config::from([(
                    "InstSortMode".into(),
                    "Playtime".into(),
                )]))
                .unwrap();
        });
        scope.spawn(move || {
            gate.wait();
            engine
                .instances_ftb_app_list(Some(engine.home.clone()))
                .unwrap();
        });
        scope.spawn(move || {
            gate.wait();
            engine
                .java_select(crate::JavaSelection {
                    path: String::new(),
                    preserve_automatic: false,
                })
                .unwrap();
        });
        scope.spawn(move || {
            gate.wait();
            engine.packs_set_disclosure_filter(Vec::new()).unwrap();
        });
    });
    let saved = engine.global().unwrap();
    assert_eq!(saved["JavaPath"], "");
    assert_eq!(saved["AutomaticJavaSwitch"], "true");
    assert_eq!(saved["InstSortMode"], "Playtime");
    assert_eq!(saved["DisclosureFilter"], "[]");
    assert_eq!(saved["FTBAppInstancesPath"], engine.home.to_string_lossy());
}

#[test]
fn text_settings_keep_their_type_when_global_values_look_like_flags() {
    let (_temp, engine) = fixture();
    let engine = engine.for_editor(&list(&engine).instances[0]);
    engine
        .settings_update(crate::Config::from([
            ("PreLaunchCommand".into(), "true".into()),
            ("WrapperCommand".into(), "false".into()),
            ("ProxyPort".into(), "00080".into()),
        ]))
        .unwrap();
    let get = || engine.instances_settings(()).unwrap();
    assert_eq!(get().values["PreLaunchCommand"], "true");
    assert_eq!(get().values["WrapperCommand"], "false");
    assert_eq!(engine.global().unwrap()["ProxyPort"], "80");
    engine
        .instances_settings_update(fields(
            json!({"OverrideCommands":true,"PreLaunchCommand":"echo synthetic"}),
        ))
        .unwrap();
    assert_eq!(get().values["PreLaunchCommand"], "echo synthetic");
    let invalid = engine.instances_settings_update(fields(json!({"WrapperCommand":true})));
    assert_eq!(
        invalid.unwrap_err(),
        "WrapperCommand: Expected text of at most 64 KiB."
    );
    assert_eq!(get().values["WrapperCommand"], "false");
}

#[test]
fn active_library_rediscovers_a_restored_secondary_folder() {
    use std::time::{Duration, Instant};
    let (_temp, setup) = fixture();
    setup
        .settings_update(crate::Config::from([(
            "AdditionalInstanceDirs".into(),
            r#"["collection/other"]"#.into(),
        )]))
        .unwrap();
    let root = setup.data.join("collection/other");
    let held = setup.home.join("held");
    fs::create_dir(root.join("Oak")).unwrap();
    fs::write(
        root.join("Oak/instance.cfg"),
        "InstanceType=OneSix\nname=Oak\n",
    )
    .unwrap();
    fs::rename(&root, &held).unwrap();
    let (engine, events) = Engine::open(setup.data.clone(), setup.home.clone()).unwrap();
    fs::remove_dir(&root).unwrap();
    assert_eq!(list(&engine).instances.len(), 1);
    while events.try_recv().is_ok() {}
    fs::rename(&held, &root).unwrap();
    let wait_for_count = |size| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            if let Ok(crate::Event::LibraryChanged) = events.try_recv()
                && list(&engine).instances.len() == size
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Library did not update to {size} rows"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    wait_for_count(2);
    fs::rename(&root, &held).unwrap();
    wait_for_count(1);
    fs::rename(&held, &root).unwrap();
    wait_for_count(2);
    fs::rename(root.join("Oak"), engine.home.join("Oak")).unwrap();
    wait_for_count(1);
}

#[test]
fn active_library_tracks_additions_removals_and_completed_entries_across_roots() {
    use std::time::{Duration, Instant};
    let (_tmp, engine) = fixture();
    let (engine, events) = Engine::open(engine.data.clone(), engine.home.clone()).unwrap();
    engine
        .settings_update(crate::Config::from([(
            "AdditionalInstanceDirs".into(),
            "[\"other\"]".into(),
        )]))
        .unwrap();
    let _ = list(&engine);
    let wait_for = |name: &str, present: bool| {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if let Ok(crate::Event::LibraryChanged) = events.try_recv() {
                let snapshot = list(&engine);
                if snapshot.instances.iter().any(|row| row.id == name) == present {
                    return;
                }
            }
            assert!(
                Instant::now() < deadline,
                "Library did not discover change for {name}"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    while events.try_recv().is_ok() {}
    let external = engine.data.join("other/External");
    fs::create_dir(&external).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    while events.try_recv().is_err() {
        assert!(Instant::now() < deadline, "New folder was not observed");
        std::thread::sleep(Duration::from_millis(25));
    }
    let rows = list(&engine);
    assert!(!rows.instances.iter().any(|row| row.id == "External"));
    fs::write(
        external.join("instance.cfg"),
        "InstanceType=OneSix\nname=External\n",
    )
    .unwrap();
    wait_for("External", true);
    let moved = engine.data.join("instances/Moved");
    fs::rename(external, &moved).unwrap();
    wait_for("Moved", true);
    fs::rename(&moved, engine.home.join("archived")).unwrap();
    wait_for("Moved", false);
    let roots = engine.data.join("instances");
    let incomplete = roots.join("Incomplete");
    let staged = roots.join("Seed/staged");
    let added = roots.join("Added");
    fs::create_dir(&incomplete).unwrap();
    fs::create_dir(&staged).unwrap();
    fs::write(
        staged.join("instance.cfg"),
        "InstanceType=OneSix\nname=Added\n",
    )
    .unwrap();
    for _ in 0..4 {
        fs::rename(&staged, &added).unwrap();
        wait_for("Added", true);
        fs::rename(&added, &staged).unwrap();
        wait_for("Added", false);
    }
    fs::rename(&incomplete, engine.home.join("previous")).unwrap();
    fs::create_dir(&incomplete).unwrap();
    assert!(
        !list(&engine)
            .instances
            .iter()
            .any(|row| row.id == "Incomplete")
    );
    while events.try_recv().is_ok() {
        let _ = list(&engine);
    }
    fs::write(
        incomplete.join("instance.cfg"),
        "InstanceType=OneSix\nname=Completed\n",
    )
    .unwrap();
    wait_for("Incomplete", true);
    engine.shutdown();
    assert!(engine.library.watch.lock().unwrap().is_none());
}

#[test]
fn saved_count_game_time_survives_inheritance_until_explicit_reset() {
    let (_temp, engine) = fixture();
    let engine = engine.for_editor(&list(&engine).instances[0]);
    let file = engine.instance("Seed").unwrap().join("instance.cfg");
    let mut config = read_config(&file).unwrap();
    config.insert("CountGameTime".into(), "false".into());
    write_config(&file, &config).unwrap();
    let snapshot = engine.instances_settings(()).unwrap();
    assert_eq!(snapshot.values["OverrideGameTime"], false);
    assert_eq!(snapshot.values["CountGameTime"], false);
    assert_eq!(snapshot.defaults["CountGameTime"], true);
    let rows = list(&engine);
    assert!(!rows.instances[0].count_game_time);
    assert_eq!(rows.instances[0].play_time, 420);
    assert!(rows.global_playtime.is_none());
    let save = |changes| engine.instances_settings_update(fields(changes)).unwrap();
    save(json!({"CountGameTime":true,"OverrideConsole":false}));
    assert_eq!(read_config(&file).unwrap()["CountGameTime"], "false");
    assert_eq!(
        save(json!({"OverrideGameTime":true})).values["CountGameTime"],
        false
    );
    save(json!({"OverrideGameTime":false}));
    assert!(!read_config(&file).unwrap().contains_key("CountGameTime"));
    assert_eq!(list(&engine).global_playtime.as_deref(), Some("7min 0s"));
}

#[test]
fn instance_text_limits_apply_to_utf8_bytes_before_writing() {
    let (_temp, engine) = fixture();
    let engine = engine.for_editor(&list(&engine).instances[0]);
    let file = engine.instance("Seed").unwrap().join("instance.cfg");
    let save = |command: &str| {
        engine.instances_settings_update(fields(json!({
            "OverrideCommands":true, "PreLaunchCommand":command
        })))
    };
    let valid = "é".repeat(32768);
    assert_eq!(save(&valid).unwrap().values["PreLaunchCommand"], valid);
    let previous = fs::read(&file).unwrap();
    for invalid in ["é".repeat(32769), "🐑".repeat(16385)] {
        assert_eq!(
            save(&invalid).unwrap_err(),
            "PreLaunchCommand: Expected text of at most 64 KiB."
        );
        assert_eq!(fs::read(&file).unwrap(), previous);
    }
}

#[test]
fn custom_data_keeps_existing_workspace_named_roots_and_their_bookmarks() {
    let (_temp, engine) = fixture();
    let data = engine.data.clone();
    let home = engine.home.clone();
    let primary = data.join("workspace/Library");
    let extra = data.join("workspace/Extras");
    fs::create_dir_all(&primary).unwrap();
    fs::create_dir_all(extra.join("Other")).unwrap();
    fs::copy(
        data.join("instances/Seed/instance.cfg"),
        extra.join("Other/instance.cfg"),
    )
    .unwrap();
    fs::rename(data.join("instances/Seed"), primary.join("Seed")).unwrap();
    let prefs = data.join("sheeplauncher.cfg");
    let config = r#"[General]
ConfigVersion=1.3
InstanceDir=workspace/Library
AdditionalInstanceDirs=[\"workspace/Extras\"]
InstanceDirBookmark=@ByteArray(synthetic-root)
"#;
    fs::write(&prefs, config).unwrap();
    drop(engine);
    for _ in 0..2 {
        let (engine, _) = Engine::open(data.clone(), home.clone()).unwrap();
        assert_eq!(engine.roots().unwrap(), [primary.clone(), extra.clone()]);
        assert_eq!(engine.instance("Seed").unwrap(), primary.join("Seed"));
        assert_eq!(engine.instance("Other").unwrap(), extra.join("Other"));
        assert_eq!(list(&engine).instances.len(), 2);
        assert_eq!(fs::read_to_string(&prefs).unwrap(), config);
        assert_eq!(
            engine.global().unwrap()["InstanceDirBookmark"],
            "@ByteArray(synthetic-root)"
        );
        engine.shutdown();
    }
}

#[test]
fn startup_preserves_unix_library_names_and_retries_unreadable_roots() {
    let (_temp, engine) = fixture();
    let data = engine.data.clone();
    let home = engine.home.clone();
    engine.shutdown();
    drop(engine);
    let prefs = data.join("sheeplauncher.cfg");
    let root = data.join(r"Custom\Games");
    let second = data.join(r"Other\Instances");
    fs::rename(data.join("instances"), &root).unwrap();
    fs::create_dir_all(second.join("Oak")).unwrap();
    fs::write(
        second.join("Oak/instance.cfg"),
        "InstanceType=OneSix\nname=Oak\n",
    )
    .unwrap();
    let settings = Config::from([
        ("InstanceDir".into(), r"Custom\Games".into()),
        (
            "AdditionalInstanceDirs".into(),
            json!([r"Other\Instances"]).to_string(),
        ),
        ("InstanceDirBookmark".into(), "@ByteArray(synthetic)".into()),
    ]);
    write_config(&prefs, &settings).unwrap();
    let saved = fs::read(&prefs).unwrap();
    for attempt in 0..2 {
        if attempt == 1 && unsafe { libc::geteuid() } != 0 {
            let original = fs::metadata(&second).unwrap().permissions();
            fs::set_permissions(&second, fs::Permissions::from_mode(0o000)).unwrap();
            let result = Engine::open(data.clone(), home.clone());
            fs::set_permissions(&second, original).unwrap();
            assert!(result.err().unwrap().contains("folder access"));
            assert_eq!(fs::read(&prefs).unwrap(), saved);
        }
        let (app, _) = Engine::open(data.clone(), home.clone()).unwrap();
        assert_eq!(app.roots().unwrap(), [root.clone(), second.clone()]);
        assert_eq!(app.instance("Seed").unwrap(), root.join("Seed"));
        assert_eq!(app.instance("Oak").unwrap(), second.join("Oak"));
        assert!(!data.join("instances").exists());
        assert_eq!(fs::read(&prefs).unwrap(), saved);
        app.shutdown();
    }
}

#[test]
fn default_workspace_conflicts_never_erase_saved_instance_locations() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let data = home.join("Library/Application Support/SheepLauncher");
    let (engine, _) = Engine::open(data.clone(), home.clone()).unwrap();
    let cfg = crate::Config::from([
        ("InstanceDir".into(), "Library".into()),
        (
            "AdditionalInstanceDirs".into(),
            json!(["Workspace/Library"]).to_string(),
        ),
    ]);
    let error = engine.settings_update(cfg.clone()).err().unwrap();
    assert!(error.contains("overlaps Sheep"));
    assert!(!data.join("Library").exists());
    assert!(!data.join("Workspace").exists());
    assert!(engine.global().unwrap().is_empty());
    engine.shutdown();
    drop(engine);
    let prefs = data.join("sheeplauncher.cfg");
    write_config(&prefs, &cfg).unwrap();
    let before = fs::read(&prefs).unwrap();
    let error = Engine::open(data.clone(), home).err().unwrap();
    assert!(error.contains("overlaps Sheep"));
    assert_eq!(fs::read(&prefs).unwrap(), before);
    assert!(!data.join("Workspace").exists());
    assert!(!data.join("Library").exists());
}

#[test]
fn startup_refuses_an_instance_as_a_library_root_and_recovers_on_retry() {
    let (_temp, engine) = fixture();
    let data = engine.data.clone();
    let home = engine.home.clone();
    engine.shutdown();
    drop(engine);
    let prefs = data.join("sheeplauncher.cfg");
    write_config(
        &prefs,
        &Config::from([("InstanceDir".into(), "instances".into())]),
    )
    .unwrap();
    let saved = fs::read(&prefs).unwrap();
    let marker = data.join("instances/instance.cfg");
    fs::create_dir(&marker).unwrap();
    let error = Engine::open(data.clone(), home.clone()).err().unwrap();
    assert_eq!(error, crate::storage::ROOT_ERROR);
    assert_eq!(fs::read(&prefs).unwrap(), saved);
    assert!(!data.join("live.check").exists());
    fs::remove_dir(marker).unwrap();
    let (engine, _) = Engine::open(data.clone(), home).unwrap();
    engine.record_startup();
    assert_eq!(list(&engine).instances[0].id, "Seed");
    assert_eq!(fs::read(&prefs).unwrap(), saved);
    assert!(data.join("live.check").is_file());
}

#[test]
fn assigning_an_instance_id_and_saving_preferences_preserve_qt_fields() {
    let (_temp, engine) = fixture();
    let prefs = engine.data.join("sheeplauncher.cfg");
    let local = engine.data.join("instances/Seed/instance.cfg");
    let opaque = r#"Future="@ByteArray(\0\xfe\0;=)"
Fields=One, "Two, Three"
[Plugin]
Layout=@Variant(\0\0\0\n\0\0\0\x02\0Q)
[%25Plugin]
Template=@ByteArray(first)
[25Plugin]
Template=@ByteArray(second)
"#;
    for file in [&prefs, &local] {
        let original = fs::read_to_string(file).unwrap_or_default();
        fs::write(
            file,
            format!("[General]\nConfigVersion=1.3\n{original}{opaque}"),
        )
        .unwrap();
    }
    let before = fs::read(&prefs).unwrap();
    let first = list(&engine);
    assert_eq!(fs::read(&prefs).unwrap(), before);
    assert!(!first.instances[0].uuid.is_empty());
    engine
        .settings_update(Config::from([(
            "ShowGameTimeWithoutDays".into(),
            "true".into(),
        )]))
        .unwrap();
    assert_eq!(first.instances[0].uuid, list(&engine).instances[0].uuid);
    for file in [&prefs, &local] {
        let saved = fs::read_to_string(file).unwrap();
        for entry in opaque.lines() {
            assert!(saved.lines().any(|line| line == entry), "{entry}");
        }
    }
}

#[test]
fn literal_duplicates_load_once_and_nested_roots_do_not_reset_preferences() {
    let (_temp, engine) = fixture();
    let data = engine.data.clone();
    let home = engine.home.clone();
    let prefs = data.join("sheeplauncher.cfg");
    fs::rename(data.join("instances"), data.join("Library")).unwrap();
    let mut cfg = Config::from([
        ("InstanceDir".into(), "Library".into()),
        (
            "AdditionalInstanceDirs".into(),
            json!(["Library", "Archive"]).to_string(),
        ),
        ("InstanceDirBookmark".into(), "@ByteArray(existing)".into()),
    ]);
    assert_eq!(
        engine
            .settings_update(Config::from([
                ("InstanceDir".into(), cfg["InstanceDir"].clone()),
                (
                    "AdditionalInstanceDirs".into(),
                    cfg["AdditionalInstanceDirs"].clone()
                ),
            ]))
            .err()
            .unwrap(),
        crate::storage::ROOT_ERROR
    );
    engine.shutdown();
    drop(engine);
    write_config(&prefs, &cfg).unwrap();
    let before = fs::read(&prefs).unwrap();
    let (app, _) = Engine::open(data.clone(), home.clone()).unwrap();
    assert_eq!(
        app.roots().unwrap(),
        vec![data.join("Library"), data.join("Archive")]
    );
    assert_eq!(list(&app).instances.len(), 1);
    assert_eq!(app.instance("Seed").unwrap(), data.join("Library/Seed"));
    assert_eq!(fs::read(&prefs).unwrap(), before);
    assert!(!data.join("instances").exists());
    app.shutdown();
    drop(app);

    for (primary, extra) in [("Library", "Library/child"), ("Library/child", "Library")] {
        cfg.insert("InstanceDir".into(), primary.into());
        cfg.insert("AdditionalInstanceDirs".into(), json!([extra]).to_string());
        write_config(&prefs, &cfg).unwrap();
        let before = fs::read(&prefs).unwrap();
        let error = Engine::open(data.clone(), home.clone()).err().unwrap();
        assert!(error.contains("overlap"));
        assert_eq!(fs::read(&prefs).unwrap(), before);
        assert!(!data.join("instances").exists());
        assert!(!data.join("Library/child").exists());
        assert!(data.join("Library/Seed/instance.cfg").is_file());
    }
}

#[test]
fn overlapping_root_aliases_are_checked_after_creation_and_on_restart() {
    let (_temp, engine) = fixture();
    let data = engine.data.clone();
    let home = engine.home.clone();
    let folded = data.join("Instances").exists();
    let settings = engine.settings_update(crate::Config::from([
        ("InstanceDir".into(), "NewRoot".into()),
        (
            "AdditionalInstanceDirs".into(),
            "[\"newroot/child\"]".into(),
        ),
    ]));
    assert_eq!(settings.is_err(), folded);
    if folded {
        assert_eq!(engine.roots().unwrap(), vec![data.join("instances")]);
    } else {
        assert_eq!(
            engine.roots().unwrap(),
            vec![data.join("NewRoot"), data.join("newroot/child")]
        );
    }

    let mut persisted = engine.global().unwrap();
    persisted.insert("InstanceDir".into(), "Startup".into());
    persisted.insert(
        "AdditionalInstanceDirs".into(),
        json!(["startup"]).to_string(),
    );
    persisted.insert("InstSortMode".into(), "Playtime".into());
    persisted.insert("InstanceDirBookmark".into(), "@ByteArray(synthetic)".into());
    let path = data.join("sheeplauncher.cfg");
    write_config(&path, &persisted).unwrap();
    let before = fs::read(&path).unwrap();
    drop(engine);
    let (reopened, _) = Engine::open(data.clone(), home.clone()).unwrap();
    assert_eq!(reopened.global().unwrap()["InstSortMode"], "Playtime");
    assert_eq!(fs::read(&path).unwrap(), before);
    if folded {
        assert_eq!(reopened.roots().unwrap(), vec![data.join("Startup")]);
        fs::rename(data.join("instances/Seed"), data.join("Startup/Seed")).unwrap();
        assert_eq!(list(&reopened).instances.len(), 1);
        assert_eq!(
            reopened.instance("Seed").unwrap(),
            data.join("Startup/Seed")
        );
        reopened.shutdown();
        drop(reopened);
        for (primary, extra) in [("Startup", "startup/child"), ("startup/child", "Startup")] {
            persisted.insert("InstanceDir".into(), primary.into());
            persisted.insert("AdditionalInstanceDirs".into(), json!([extra]).to_string());
            write_config(&path, &persisted).unwrap();
            let saved = fs::read(&path).unwrap();
            let error = Engine::open(data.clone(), home.clone()).err().unwrap();
            assert!(error.contains("overlap"));
            assert_eq!(fs::read(&path).unwrap(), saved);
            assert!(!data.join("Startup/child").exists());
        }
    } else {
        assert_eq!(
            reopened.roots().unwrap(),
            vec![data.join("Startup"), data.join("startup")]
        );
    }
}

#[test]
fn creation_rejects_reserved_names_before_staging_or_loading_metadata() {
    let (_temp, engine) = fixture();
    let before = list(&engine);
    for invalid in [".", "..", "  .  ", ".Tmp", "   "] {
        let settings = CreationSettings {
            name: invalid.into(),
            group: "Games".into(),
            ..Default::default()
        };
        let error = "Choose a valid instance name and group.";
        assert_eq!(Engine::creation_labels(&settings).unwrap_err(), error);
        assert_eq!(
            engine.create_local(&settings, "1.21.1", None).unwrap_err(),
            error
        );
    }
    assert_eq!(list(&engine), before);
    assert!(!engine.data.join("instances/.tmp").exists());
    assert!(!engine.data.join("meta").exists());
}

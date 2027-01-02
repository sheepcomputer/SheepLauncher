use super::*;
use serde_json::json;
use std::os::unix::fs::{PermissionsExt, symlink};

fn fixture() -> (tempfile::TempDir, Engine) {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    (temp, engine)
}

fn fake_runtime(root: &Path) -> PathBuf {
    let folder = root.join("fixture");
    fs::create_dir_all(folder.join("bin")).unwrap();
    let binary = folder.join("bin/java");
    fs::write(&binary, b"fixture only").unwrap();
    fs::set_permissions(binary, fs::Permissions::from_mode(0o700)).unwrap();
    folder
}

#[test]
fn minecraft_discovery_walks_runtime_bundles_without_duplicate_or_unrelated_probes() {
    let (_dir, engine) = fixture();
    let root = engine
        .home
        .join("Library/Application Support/minecraft/runtime");
    let bundle = root.join("java-runtime/mac-os-arm64/java-runtime/Vendor.jdk/Contents/Home/jre");
    let java = fake_runtime(&bundle).join("bin/java");
    let sibling = fake_runtime(&root.join("older")).join("bin/java");
    fake_runtime(&root.join("older/fixture/nested"));
    fs::create_dir_all(root.join("empty/subdir")).unwrap();
    symlink(&root, root.join("loop")).unwrap();
    symlink(&bundle, root.join("alias")).unwrap();
    let other = fake_runtime(&engine.home.join("outside"));
    symlink(other, root.join("external")).unwrap();
    let all = engine.java_candidates(false, &|| false).unwrap();
    let mut found = all
        .into_iter()
        .filter(|p| p.starts_with(&engine.home))
        .collect::<Vec<_>>();
    found.sort();
    assert_eq!(found, [java, sibling]);
    let managed = engine.java_candidates(true, &|| false).unwrap();
    assert!(managed.iter().all(|p| !p.starts_with(&root)));
    assert_eq!(
        engine.java_candidates(false, &|| true).unwrap_err(),
        "Aborted"
    );
}

#[test]
fn resetting_a_configured_java_path_preserves_implicit_and_explicit_preferences() {
    let (_dir, engine) = fixture();
    let config = engine.data.join("sheeplauncher.cfg");
    for (explicit, expected) in [
        (Config::new(), [false, false, false]),
        (
            Config::from([("AutomaticJavaDownload".into(), "true".into())]),
            [false, true, true],
        ),
        (
            Config::from([
                ("AutomaticJavaSwitch".into(), "true".into()),
                ("AutomaticJavaUpdate".into(), "true".into()),
            ]),
            [true, false, true],
        ),
    ] {
        let mut original = explicit;
        original.insert("JavaPath".into(), "test-java".into());
        write_config(&config, &original).unwrap();
        engine
            .java_select(JavaSelection {
                path: String::new(),
                preserve_automatic: true,
            })
            .unwrap();
        let saved = engine.global().unwrap();
        assert_eq!(saved["JavaPath"], "");
        let keys = [
            "AutomaticJavaSwitch",
            "AutomaticJavaDownload",
            "AutomaticJavaUpdate",
        ];
        assert_eq!(keys.map(|key| flag(&saved, key)), expected);
        assert_eq!(
            keys.map(|key| flag(&engine.effective_global().unwrap(), key)),
            expected
        );
    }
}

fn remove_fixture(engine: &Engine) -> Reply<Option<String>> {
    let root = engine.java_dir()?;
    let expected = engine
        .managed_java(&root, &root.join("fixture/bin/java"))
        .ok_or("Invalid fixture")?;
    engine.remove_runtime(&expected)
}

#[test]
fn removal_retires_only_the_deleted_java_hash_and_preserves_manual_replacements() {
    let (_temp, engine) = fixture();
    let root = engine.java_dir().unwrap();
    let target = fake_runtime(&root);
    let hash = "a".repeat(40);
    engine
        .save_runtime_hash("fixture", None, Some(&hash))
        .unwrap();
    engine
        .save_runtime_hash("sibling", None, Some(&hash))
        .unwrap();
    assert!(remove_fixture(&engine).unwrap().is_none());
    assert!(!target.exists());
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    let replacement = fake_runtime(&root);
    fs::write(replacement.join(".sheep-installed"), b"").unwrap();
    let (reopened, _) = Engine::open(engine.data.clone(), engine.home.clone()).unwrap();
    let config = reopened.global().unwrap();
    assert_eq!(install::automatic_hash(&config, "fixture"), None);
    assert_eq!(install::automatic_hash(&config, "sibling"), Some(hash));
    let identity = directory_identity(&replacement);
    let result = reopened
        .automatic_runtime(
            &json!({"name":"fixture", "checksum":{"hash":"b".repeat(40)}}),
            true,
            &|| false,
            |_| panic!("A manual replacement must not be updated"),
        )
        .unwrap();
    assert!(matches!(result, install::AutomaticRuntime::Ready(_)));
    assert_eq!(directory_identity(&replacement), identity);
}

#[test]
fn removal_does_not_republish_partial_files_after_cleanup_fails() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let (_temp, engine) = fixture();
    let root = engine.java_dir().unwrap();
    let target = fake_runtime(&root);
    let id = directory_identity(&target);
    engine
        .save_runtime_hash("fixture", None, Some(&"a".repeat(40)))
        .unwrap();
    let blocked = target.join("bin");
    let mode = fs::metadata(&blocked).unwrap().permissions();
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o500)).unwrap();
    let result = remove_fixture(&engine);
    let leftover = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
    fs::set_permissions(leftover.join("bin"), mode).unwrap();
    assert!(!target.exists());
    let name = leftover.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with(".sheep-java-remove-"));
    assert_eq!(directory_identity(&leftover), id);
    assert!(java::managed_candidates(&root).is_empty());
    assert_eq!(
        install::automatic_hash(&engine.global().unwrap(), "fixture"),
        None
    );
    assert!(result.unwrap().unwrap().contains(name));
}

#[test]
fn removal_rechecks_the_moved_tree_before_retiring_its_hash() {
    let (_temp, engine) = fixture();
    let root = engine.java_dir().unwrap();
    let target = fake_runtime(&root);
    let exe = target.join("bin/java");
    let hash = "a".repeat(40);
    engine
        .save_runtime_hash("fixture", None, Some(&hash))
        .unwrap();
    let selected = engine.managed_java(&root, &exe).unwrap();
    let before = install::runtime_tree(&target, &|| false).unwrap();
    fs::rename(&exe, root.join("backup")).unwrap();
    fs::copy(root.join("backup"), &exe).unwrap();
    let identity = crate::library::identity(&fs::metadata(&exe).unwrap());
    assert!(engine.retire_runtime(&root, &selected, &before).is_err());
    assert_eq!(
        crate::library::identity(&fs::metadata(&exe).unwrap()),
        identity
    );
    assert_eq!(
        install::automatic_hash(&engine.global().unwrap(), "fixture"),
        Some(hash)
    );
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
}

#[test]
fn removal_rolls_back_when_java_hash_cannot_be_saved() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let (_temp, engine) = fixture();
    let root = engine.java_dir().unwrap();
    let target = fake_runtime(&root);
    let identity = directory_identity(&target);
    let hash = "a".repeat(40);
    engine
        .save_runtime_hash("fixture", None, Some(&hash))
        .unwrap();
    let mode = fs::metadata(&engine.data).unwrap().permissions();
    fs::set_permissions(&engine.data, fs::Permissions::from_mode(0o500)).unwrap();
    let result = remove_fixture(&engine);
    fs::set_permissions(&engine.data, mode).unwrap();
    assert!(result.is_err());
    assert_eq!(directory_identity(&target), identity);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    assert_eq!(
        install::automatic_hash(&engine.global().unwrap(), "fixture"),
        Some(hash)
    );
    remove_fixture(&engine).unwrap();
}

#[test]
fn removal_rejects_a_replaced_folder_binary_or_marker_after_prompt() {
    let (_temp, engine) = fixture();
    let root = engine.data.join("custom");
    engine
        .settings_update(crate::Config::from([("JavaDir".into(), "custom".into())]))
        .unwrap();
    let target = fake_runtime(&root);
    let marker = target.join(".sheep-installed");
    let binary = target.join("bin/java");
    fs::write(&marker, b"").unwrap();
    let initial = engine.managed_java(&root, &binary).unwrap();
    fs::rename(&target, root.join("original")).unwrap();
    fake_runtime(&root);
    fs::write(&marker, b"").unwrap();
    assert!(engine.remove_runtime(&initial).is_err());
    assert!(target.is_dir());
    let replacement = engine.managed_java(&root, &binary).unwrap();
    fs::rename(&binary, target.join("held")).unwrap();
    fs::copy(target.join("held"), &binary).unwrap();
    assert!(engine.remove_runtime(&replacement).is_err());
    let current = engine.managed_java(&root, &binary).unwrap();
    fs::remove_file(&marker).unwrap();
    assert!(engine.remove_runtime(&current).is_err());
    assert_eq!(fs::read(&binary).unwrap(), b"fixture only");
    fs::write(&marker, b"").unwrap();
    remove_fixture(&engine).unwrap();
    assert!(!target.exists());
    assert!(root.join("original/bin/java").is_file());
}

#[test]
fn managed_directory_aliases_keep_the_real_installation_path() {
    let (_temp, engine) = fixture();
    let root = engine.java_dir().unwrap();
    let folder = fake_runtime(&root);
    let home = folder.join("Contents/Home");
    fs::create_dir_all(&home).unwrap();
    fs::rename(folder.join("bin"), home.join("bin")).unwrap();
    symlink("Contents/Home/bin", folder.join("bin")).unwrap();
    let binary = folder.join("bin/java");
    let alias = root.join("current");
    symlink(&folder, &alias).unwrap();
    let alias_binary = alias.join("bin/java");

    assert_eq!(
        java::prioritize_managed_candidates(&root, vec![alias_binary.clone(), binary.clone()]),
        [binary.clone(), alias_binary]
    );
    assert_eq!(
        engine.java_candidates(true, &|| false).unwrap(),
        std::slice::from_ref(&binary)
    );
    let installation = engine.managed_java(&root, &binary).unwrap();
    engine.remove_runtime(&installation).unwrap();
    assert!(!folder.exists());
    assert!(alias.is_symlink());
}

#[test]
fn managed_discovery_preserves_unique_nested_aliases_but_excludes_external_targets() {
    let (_temp, engine) = fixture();
    let root = engine.java_dir().unwrap();
    let nested = fake_runtime(&root.join("vendor/Contents"));
    let external = fake_runtime(&engine.data.join("external"));
    let alias = root.join("current");
    symlink(nested, &alias).unwrap();
    symlink(external, root.join("outside")).unwrap();

    let binary = alias.join("bin/java");
    assert_eq!(
        engine.java_candidates(true, &|| false).unwrap(),
        std::slice::from_ref(&binary)
    );
    assert!(engine.managed_java(&root, &binary).is_none());
}

#[test]
fn removal_validates_managed_identity_and_preserves_link_targets() {
    let (_temp, engine) = fixture();
    let root = engine.data.join("java");
    let target = fake_runtime(&root);
    let custom = engine.data.join("custom");
    let other = fake_runtime(&custom);
    let outsider = engine.data.join("other");
    fs::write(&outsider, b"outside").unwrap();
    symlink(&outsider, target.join("external")).unwrap();
    let mut escaped = engine
        .managed_java(&root, &target.join("bin/java"))
        .unwrap();
    escaped.id = "../custom".into();
    assert!(engine.remove_runtime(&escaped).is_err());
    remove_fixture(&engine).unwrap();
    assert!(!target.exists());
    assert_eq!(fs::read(&outsider).unwrap(), b"outside");
    assert!(other.exists());
    engine
        .settings_update(crate::Config::from([("JavaDir".into(), "custom".into())]))
        .unwrap();
    assert!(remove_fixture(&engine).is_err());
    assert!(other.exists());
    symlink(&outsider, other.join(".sheep-installed")).unwrap();
    assert!(remove_fixture(&engine).is_err());
    fs::remove_file(other.join(".sheep-installed")).unwrap();
    fs::write(other.join(".sheep-installed"), b"").unwrap();
    fs::rename(&other, custom.join("moved")).unwrap();
    symlink(custom.join("moved"), &other).unwrap();
    assert!(remove_fixture(&engine).is_err());
    fs::remove_file(&other).unwrap();
    fs::rename(custom.join("moved"), &other).unwrap();
    fs::rename(&custom, engine.data.join("held")).unwrap();
    symlink(engine.data.join("held"), &custom).unwrap();
    assert!(remove_fixture(&engine).is_err());
    assert!(other.exists());
    fs::remove_file(&custom).unwrap();
    fs::rename(engine.data.join("held"), &custom).unwrap();
    remove_fixture(&engine).unwrap();
    assert!(!other.exists());
}

#[test]
fn removal_rejects_a_changed_managed_root_while_waiting_for_settings() {
    let (_temp, engine) = fixture();
    let first = fake_runtime(&engine.data.join("java"));
    let second = fake_runtime(&engine.data.join("custom"));
    fs::write(second.join(".sheep-installed"), b"").unwrap();
    let guard = engine.library.mutations.lock().unwrap();
    let worker = engine.clone();
    let selection = engine
        .managed_java(first.parent().unwrap(), &first.join("bin/java"))
        .unwrap();
    let handle = std::thread::spawn(move || worker.remove_runtime(&selection));
    while engine.runtime.installation.try_lock().is_ok() {
        std::thread::yield_now();
    }
    let mut settings = engine.global().unwrap();
    settings.insert("JavaDir".into(), "custom".into());
    write_config(&engine.data.join("sheeplauncher.cfg"), &settings).unwrap();
    drop(guard);
    assert!(handle.join().unwrap().is_err());
    assert!(first.is_dir());
    assert!(second.is_dir());
}

#[cfg(target_os = "macos")]
#[test]
fn pinned_macos_java_shim_is_saved_as_unavailable() {
    let (_temp, engine) = fixture();
    let pins = json!({"17":"/usr/bin/java"}).to_string();
    let result = engine
        .settings_update(Config::from([("PinnedJavaPaths".into(), pins.clone())]))
        .unwrap();
    assert!(!result.pinned_java_resolved.unwrap()["17"]);
    assert_eq!(engine.global().unwrap()["PinnedJavaPaths"], pins);
    assert!(engine.resolve_java("/usr/bin/java").is_none());
}

#[test]
fn java_paths_resolve_against_data_without_rewriting_pins_or_saved_settings() {
    let (_temp, engine) = fixture();
    let cwd = std::env::current_dir().unwrap();
    let binary = engine.data.join("synthetic");
    let plain = engine.data.join(".synthetic/plain");
    fs::create_dir_all(plain.parent().unwrap()).unwrap();
    fs::write(&binary, b"fixture").unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(&plain, b"fixture").unwrap();
    let pins = json!({"17":"./synthetic","21":".synthetic/plain","25":"synthetic","8":"sh"});
    let save = || {
        engine
            .settings_update(crate::Config::from([(
                "PinnedJavaPaths".into(),
                pins.to_string(),
            )]))
            .unwrap()
    };
    let initial = save();
    assert_eq!(
        serde_json::to_value(initial.pinned_java_resolved.unwrap()).unwrap(),
        json!({"17":true,"21":false,"25":false,"8":true})
    );
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(save().pinned_java_resolved.unwrap()["21"]);
    assert_eq!(
        engine.global().unwrap()["PinnedJavaPaths"],
        pins.to_string()
    );
    assert_eq!(engine.resolve_java("./synthetic").unwrap(), binary);
    assert_eq!(engine.resolve_java(".synthetic/plain").unwrap(), plain);
    assert!(engine.resolve_java("./missing").is_none());
    assert!(engine.resolve_java("./synthetic\0").is_none());
    assert!(engine.resolve_java(".synthetic/").is_none());

    let mut global = engine.global().unwrap();
    global.insert("JavaPath".into(), "./synthetic".into());
    write_config(&engine.data.join("sheeplauncher.cfg"), &global).unwrap();
    let list = engine.java_runtimes().unwrap();
    assert_eq!(Path::new(&list.selected), binary);
    assert_eq!(list.paths[0], binary);
    assert_eq!(engine.global().unwrap()["JavaPath"], "./synthetic");
    assert_eq!(engine.java_candidates(false, &|| false).unwrap()[0], binary);
    let instance = engine.data.join("instances/Seed");
    fs::create_dir_all(&instance).unwrap();
    fs::write(
        instance.join("instance.cfg"),
        "name=Seed\nInstanceType=OneSix\n",
    )
    .unwrap();
    let editor = engine.for_editor(&engine.load_library().unwrap().instances[0]);
    let settings = editor
        .instances_settings_update(
            serde_json::from_value(json!({
                "OverrideJavaLocation":true,"JavaPath":".synthetic/plain"
            }))
            .unwrap(),
        )
        .unwrap();
    assert_eq!(settings.values["JavaPath"], ".synthetic/plain");
    let result = engine.settings_java_test(JavaTest {
        path: ".synthetic/plain".into(),
        args: "-Xmx1024m".into(),
        min_memory: 512,
        max_memory: 1024,
    });
    assert!(result.unwrap_err().contains("JVM memory option"));
    assert_eq!(std::env::current_dir().unwrap(), cwd);
}

fn selection_profile() -> crate::metadata::Profile {
    crate::metadata::Profile {
        components: Vec::new(),
        minecraft: json!({}),
        majors: vec![17, 21],
        java_name: "fixture".into(),
    }
}

fn synthetic_probe(path: &Path) -> Result<Java, String> {
    Ok(Java {
        path: path.into(),
        version: "21".into(),
        arch: "aarch64".into(),
        vendor: "Synthetic".into(),
        runtime_home: None,
        warnings: String::new(),
    })
}

fn selection(override_path: &str, offline: bool) -> java::Selection<'_> {
    java::Selection {
        override_path,
        preferred_path: None,
        offline,
        report: &|_, _| {},
    }
}

#[test]
fn java_compatibility_diagnostics_do_not_block_supported_heaps_or_explicit_opt_outs() {
    let (_temp, engine) = fixture();
    let profile = selection_profile();
    let binary = fake_runtime(&engine.data.join("other")).join("bin/java");
    for (major, arch, max, ignore, succeeds, levels) in [
        ("17", "x86", "2048", false, true, vec![]),
        ("17", "x86", "2049", false, true, vec!["ERROR"]),
        ("17", "aarch64", "4096", false, true, vec![]),
        ("8", "x86", "4096", false, false, vec!["ERROR"]),
        ("8", "x86", "4096", true, true, vec!["ERROR", "WARNING"]),
        ("8", "amd64", "4096", true, true, vec!["WARNING"]),
    ] {
        let messages = std::cell::RefCell::new(Vec::new());
        let report = |level: &str, message: &str| {
            match level {
                "ERROR" => assert!(message.contains("2048MiB")),
                "WARNING" => assert!(message.contains("Java major version is incompatible")),
                _ => panic!("unexpected Java diagnostic"),
            }
            messages.borrow_mut().push(level.to_owned());
        };
        let settings = Config::from([
            ("IgnoreJavaCompatibility".into(), ignore.to_string()),
            ("MaxMemAlloc".into(), max.into()),
        ]);
        let result = engine.select_java(
            &settings,
            &profile,
            java::Selection {
                override_path: binary.to_str().unwrap(),
                preferred_path: None,
                offline: false,
                report: &report,
            },
            &|| false,
            |path| {
                Ok(Java {
                    version: major.into(),
                    arch: arch.into(),
                    ..synthetic_probe(path)?
                })
            },
        );
        assert_eq!(result.is_ok(), succeeds);
        if let Err(error) = result {
            assert!(error.contains("Incompatible Java major version"));
        }
        assert_eq!(messages.into_inner(), levels);
    }
}

#[test]
fn preferred_java_falls_back_to_compatible_managed_runtime_but_explicit_choices_win() {
    let (_temp, engine) = fixture();
    let preferred = fake_runtime(&engine.data.join("preferred")).join("bin/java");
    let managed = fake_runtime(&engine.java_dir().unwrap()).join("bin/java");
    let mut profile = selection_profile();
    let probe = |path: &Path| {
        Ok(Java {
            version: if path == preferred { "17" } else { "21" }.into(),
            ..synthetic_probe(path)?
        })
    };
    let select = |settings: &Config, profile: &crate::metadata::Profile, explicit: &str| {
        engine.select_java(
            settings,
            profile,
            java::Selection {
                preferred_path: Some(&preferred),
                ..selection(explicit, true)
            },
            &|| false,
            probe,
        )
    };
    let mut settings = Config::new();
    assert!(java::preferred_path(&settings, Some(Path::new("relative/java"))).is_none());
    #[cfg(target_os = "macos")]
    assert!(java::preferred_path(&settings, Some(Path::new("/usr/bin/java"))).is_none());
    assert_eq!(select(&settings, &profile, "").unwrap().path, preferred);
    profile.majors = vec![21];
    assert_eq!(select(&settings, &profile, "").unwrap().path, managed);
    assert!(select(&settings, &profile, preferred.to_str().unwrap()).is_err());
    settings.insert("OverrideJavaLocation".into(), "true".into());
    settings.insert("JavaPath".into(), preferred.to_str().unwrap().into());
    assert!(select(&settings, &profile, "").is_err());
    settings.insert("JavaPath".into(), managed.to_str().unwrap().into());
    assert_eq!(select(&settings, &profile, "").unwrap().path, managed);
    settings.insert("AutomaticJava".into(), "true".into());
    assert_eq!(select(&settings, &profile, "").unwrap().path, managed);
    let java = engine
        .select_java(
            &settings,
            &profile,
            java::Selection {
                preferred_path: Some(&preferred),
                ..selection("", true)
            },
            &|| false,
            |path| {
                if path == preferred {
                    Err("Could not start java".into())
                } else {
                    probe(path)
                }
            },
        )
        .unwrap();
    assert_eq!(java.path, managed);
    profile.majors = vec![8];
    assert!(select(&settings, &profile, "").is_err());
}

#[test]
fn automatic_pins_are_reselected_without_persisting_a_local_override() {
    let (_temp, engine) = fixture();
    let instance = engine.data.join("instances/Seed");
    fs::create_dir_all(&instance).unwrap();
    let config = instance.join("instance.cfg");
    let contents = b"name=Seed
InstanceType=OneSix
";
    fs::write(&config, contents).unwrap();
    let profile = selection_profile();
    for folder in ["first", "second"] {
        let binary = fake_runtime(&engine.data.join(folder)).join("bin/java");
        engine
            .settings_update(crate::Config::from([
                ("AutomaticJavaSwitch".into(), "true".into()),
                ("AutomaticJavaDownload".into(), "false".into()),
                ("PinnedJavaPaths".into(), json!({"21":binary}).to_string()),
            ]))
            .unwrap();
        let settings = engine.effective_settings(&instance).unwrap();
        let java = engine
            .select_java(
                &settings,
                &profile,
                selection("", false),
                &|| false,
                synthetic_probe,
            )
            .unwrap();
        assert_eq!(java.path, binary);
        assert_eq!(fs::read(&config).unwrap(), contents);
    }
    let settings = engine.effective_settings(&instance).unwrap();
    let explicit = engine.data.join("first/fixture/bin/java");
    let java = engine
        .select_java(
            &settings,
            &profile,
            selection(explicit.to_str().unwrap(), false),
            &|| false,
            synthetic_probe,
        )
        .unwrap();
    assert_eq!(java.path, explicit);
    assert!(
        engine
            .select_java(
                &settings,
                &profile,
                selection("", false),
                &|| true,
                |_| panic!()
            )
            .is_err()
    );
}

fn java_index(folder: &Path, majors: &[u64]) {
    let versions = majors
        .iter()
        .map(|major| json!({"version": format!("java{major}"), "releaseTime": "2025-01-01"}))
        .collect::<Vec<_>>();
    fs::write(
        folder.join("index.json"),
        json!({"formatVersion": 1, "uid": MOJANG, "versions": versions}).to_string(),
    )
    .unwrap();
}

#[test]
fn auto_java_http_failure_reports_only_the_terminal_manifest_or_file() {
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader, Write};
    let platform = install::platform();
    if platform.is_empty() {
        return;
    }
    for (file, installed) in [(false, false), (true, false), (true, true)] {
        let (_temp, mut engine) = fixture();
        engine.launch_failure = Some(Arc::default());
        let meta = engine.data.join("meta").join(MOJANG);
        fs::create_dir_all(&meta).unwrap();
        java_index(&meta, &[17]);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let manifest = json!({"files":{"bin/java":{"type":"file","executable":true,
            "downloads":{"raw":{"url":format!("{base}/runtime?private=file#fragment"),"sha1":"a".repeat(40)}}}}})
            .to_string();
        let runtime = json!({"name":"fixture","runtimeOS":platform,"downloadType":"manifest",
            "url":format!("{base}/manifest?private=manifest#fragment"),
            "checksum":{"hash":hex::encode(Sha256::digest(manifest.as_bytes()))}});
        fs::write(
            meta.join("java17.json"),
            json!({
                "formatVersion":1,"uid":MOJANG,"version":"java17","runtimes":[runtime]
            })
            .to_string(),
        )
        .unwrap();
        let root = engine.java_dir().unwrap();
        if installed {
            let target = fake_runtime(&root);
            fs::write(target.join(".sheep-installed"), b"").unwrap();
            engine
                .save_runtime_hash("fixture", None, Some(&"b".repeat(40)))
                .unwrap();
        }
        let server = std::thread::spawn(move || {
            for index in 0..=usize::from(file) {
                let (mut stream, _) = listener.accept().unwrap();
                let mut head = String::new();
                let mut reader = BufReader::new(&stream);
                while !head.ends_with("\r\n\r\n") {
                    assert_ne!(reader.read_line(&mut head).unwrap(), 0);
                }
                if file && index == 0 {
                    write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{manifest}", manifest.len()).unwrap();
                } else {
                    stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
                }
            }
        });
        let result = engine.launch_runtime(
            &selection_profile(),
            true,
            false,
            &|| false,
            &|_, _| {},
            |runtime, present| engine.automatic_runtime(runtime, present, &|| false, |_| panic!()),
        );
        server.join().unwrap();
        if installed {
            assert_eq!(result.unwrap(), Some(root.join("fixture/bin/java")));
            assert!(engine.take_launch_failure().is_none());
            assert_eq!(
                fs::read(root.join("fixture/bin/java")).unwrap(),
                b"fixture only"
            );
        } else {
            assert_eq!(
                result.unwrap_err(),
                "Could not download Java. HTTP 404 Not Found"
            );
            let name = if file { "runtime" } else { "manifest" };
            assert_eq!(
                engine.take_launch_failure().unwrap(),
                crate::DownloadFailure {
                    file: name.into(),
                    url: format!("{base}/{name}"),
                    reason: "HTTP 404 Not Found".into(),
                    error_code: "404".into(),
                }
            );
            assert!(!root.join("fixture").exists());
        }
        assert_eq!(fs::read_dir(root).unwrap().count(), usize::from(installed));
    }
}

#[test]
fn failed_java_major_uses_the_next_compatible_runtime_or_the_configured_path() {
    let (_temp, engine) = fixture();
    let mut profile = selection_profile();
    profile.majors.insert(0, 8);
    let runtime = fake_runtime(&engine.data.join("java"));
    fs::write(runtime.join(".sheep-installed"), b"").unwrap();
    let configured = fake_runtime(&engine.data.join("configured")).join("bin/java");
    let hash = "a".repeat(40);
    let mut global = engine.global().unwrap();
    global.insert("AutomaticJavaSwitch".into(), "true".into());
    global.insert("AutomaticJavaDownload".into(), "true".into());
    global.insert("AutomaticJavaUpdate".into(), "true".into());
    global.insert(
        "AutomaticJavaHashes".into(),
        json!({"fixture":hash}).to_string(),
    );
    write_config(&engine.data.join("sheeplauncher.cfg"), &global).unwrap();
    let settings = Config::from([
        ("JavaPath".into(), configured.to_str().unwrap().into()),
        ("AutomaticJava".into(), "true".into()),
    ]);
    let meta = engine.data.join("meta").join(MOJANG);
    fs::create_dir_all(&meta).unwrap();
    let platform = install::platform();
    if platform.is_empty() {
        return;
    }
    java_index(&meta, &[17, 21]);
    fs::write(meta.join("java8.json"), b"invalid metadata").unwrap();
    for (major, checksum) in [(17, "invalid"), (21, hash.as_str())] {
        let version = format!("java{major}");
        let data = json!({"formatVersion":1,"uid":MOJANG,"version":version,
            "runtimes":[{"runtimeOS":platform,"name":"fixture","downloadType":"manifest",
                "checksum":{"hash":checksum}}]});
        fs::write(meta.join(format!("{version}.json")), data.to_string()).unwrap();
    }
    let mut attempted = Vec::new();
    let next = engine
        .launch_runtime(
            &profile,
            true,
            false,
            &|| false,
            &|_, _| {},
            |candidate, present| {
                assert!(present);
                attempted.push(text(&candidate["checksum"]["hash"]).to_owned());
                Ok(if candidate["checksum"]["hash"] == hash {
                    install::AutomaticRuntime::Ready(configured.clone())
                } else {
                    install::AutomaticRuntime::DownloadFailed("first build unavailable".into())
                })
            },
        )
        .unwrap();
    assert_eq!(attempted, ["invalid", hash.as_str()]);
    assert_eq!(next, Some(configured.clone()));
    let stopped = std::sync::atomic::AtomicBool::new(false);
    let result = engine.launch_runtime(
        &profile,
        true,
        false,
        &|| stopped.load(Ordering::Relaxed),
        &|_, _| {},
        |candidate, _| {
            assert_eq!(candidate["checksum"]["hash"], "invalid");
            stopped.store(true, Ordering::Relaxed);
            Ok(install::AutomaticRuntime::DownloadFailed(
                "cancelled".into(),
            ))
        },
    );
    assert_eq!(result.unwrap_err(), "Aborted");
    let select = || {
        engine
            .select_java(
                &settings,
                &profile,
                selection("", false),
                &|| false,
                synthetic_probe,
            )
            .unwrap()
            .path
    };
    assert_eq!(select(), runtime.join("bin/java"));
    fs::remove_dir_all(&runtime).unwrap();
    java_index(&meta, &[21]);
    fs::write(
        meta.join("java21.json"),
        json!({"formatVersion":1,"uid":MOJANG,"version":"java21","runtimes":[]}).to_string(),
    )
    .unwrap();
    assert_eq!(select(), configured);
    assert!(!runtime.exists());
    assert!(
        engine
            .select_java(
                &settings,
                &profile,
                selection("", false),
                &|| true,
                |_| panic!()
            )
            .is_err()
    );
}

#[test]
fn automatic_java_reports_catalog_and_install_failures_without_probing_an_unrelated_path() {
    if install::platform().is_empty() {
        return;
    }
    let (_temp, engine) = fixture();
    let mut profile = selection_profile();
    profile.majors = vec![17];
    let config = engine.data.join("sheeplauncher.cfg");
    let previous = "a".repeat(40);
    let mut global = Config::from([
        ("AutomaticJavaSwitch".into(), "TRUE".into()),
        ("AutomaticJavaDownload".into(), "True".into()),
        ("AutomaticJavaUpdate".into(), "tRuE".into()),
    ]);
    let configured = fake_runtime(&engine.data.join("configured")).join("bin/java");
    let settings = Config::from([("JavaPath".into(), configured.to_str().unwrap().into())]);
    let meta = engine.data.join("meta").join(MOJANG);
    let folder = engine.data.join("java");
    fs::create_dir_all(&meta).unwrap();
    fs::create_dir_all(&folder).unwrap();
    let warnings = std::cell::RefCell::new(Vec::new());
    let report = |level: &str, message: &str| {
        assert_eq!(level, "WARNING");
        warnings.borrow_mut().push(message.to_owned());
    };
    let select = || {
        engine.select_java(
            &settings,
            &profile,
            java::Selection {
                report: &report,
                ..selection("", false)
            },
            &|| false,
            |path| {
                assert_ne!(path, configured);
                Ok(Java {
                    version: "17".into(),
                    ..synthetic_probe(path)?
                })
            },
        )
    };
    for (kind, reason) in [
        (Some("archive"), "Missing Java download checksum."),
        (
            Some("unsupported"),
            "Could not determine Java download type!",
        ),
        (None, "Invalid metadata index."),
    ] {
        global.remove("AutomaticJavaHashes");
        write_config(&config, &global).unwrap();
        if let Some(kind) = kind {
            java_index(&meta, &[17]);
            let runtime = json!({"name":"fixture","runtimeOS":install::platform(),
                "downloadType":kind,"checksum":{"hash":"invalid"}});
            fs::write(
                meta.join("java17.json"),
                json!({"formatVersion":1,"uid":MOJANG,
                "version":"java17","runtimes":[runtime]})
                .to_string(),
            )
            .unwrap();
        } else {
            fs::write(meta.join("index.json"), b"{}").unwrap();
        }
        let failure = select().err().expect("the first install must fail");
        assert!(failure.contains(reason), "{failure}");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        assert!(warnings.borrow().is_empty());
        let target = fake_runtime(&folder);
        fs::write(target.join(".sheep-installed"), b"").unwrap();
        let identity = directory_identity(&target).unwrap();
        global.insert(
            "AutomaticJavaHashes".into(),
            json!({"fixture":previous}).to_string(),
        );
        write_config(&config, &global).unwrap();
        let snapshot = fs::read(&config).unwrap();
        assert_eq!(select().unwrap().path, target.join("bin/java"));
        assert_eq!(warnings.borrow().len(), 1);
        assert!(warnings.borrow_mut().pop().unwrap().contains(reason));
        assert_eq!(fs::read(&config).unwrap(), snapshot);
        assert_eq!(directory_identity(&target), Some(identity));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(target).unwrap();
    }
}

#[test]
fn advertised_java_metadata_failure_warns_only_after_compatible_majors_are_exhausted() {
    if install::platform().is_empty() {
        return;
    }
    let (_temp, engine) = fixture();
    let profile = selection_profile();
    let installed = fake_runtime(&engine.data.join("java")).join("bin/java");
    let meta = engine.data.join("meta").join(MOJANG);
    fs::create_dir_all(&meta).unwrap();
    java_index(&meta, &[17, 21]);
    symlink("java21.json", meta.join("java17.json")).unwrap();
    let last = meta.join("java21.json");
    let write_runtimes = |runtimes: serde_json::Value| {
        fs::write(
            &last,
            json!({"formatVersion":1, "uid":MOJANG, "version":"java21", "runtimes":runtimes})
                .to_string(),
        )
        .unwrap();
    };
    let warnings = std::cell::RefCell::new(Vec::new());
    let report = |level: &str, message: &str| {
        assert_eq!(level, "WARNING");
        warnings.borrow_mut().push(message.to_owned());
    };
    let selected = || {
        engine
            .launch_runtime(&profile, true, false, &|| false, &report, |_, _| {
                panic!("no matching runtime")
            })
            .unwrap()
    };
    write_runtimes(json!([]));
    assert_eq!(selected().as_ref(), Some(&installed));
    assert_eq!(
        warnings.borrow_mut().drain(..).collect::<Vec<_>>(),
        ["Unable to check for Java updates. Could not load the Java 17 runtime list."]
    );
    write_runtimes(json!([{"name":"fixture","runtimeOS":install::platform()}]));
    let updated = engine.data.join("updated");
    assert_eq!(
        engine
            .launch_runtime(&profile, true, false, &|| false, &report, |_, present| {
                assert!(present);
                Ok(install::AutomaticRuntime::Ready(updated.clone()))
            })
            .unwrap(),
        Some(updated)
    );
    assert!(warnings.borrow().is_empty());
    fs::remove_file(meta.join("java17.json")).unwrap();
    java_index(&meta, &[21]);
    write_runtimes(json!({}));
    assert_eq!(selected().as_ref(), Some(&installed));
    assert!(
        warnings
            .borrow_mut()
            .pop()
            .unwrap()
            .contains("Java 21 runtime list")
    );
    fs::remove_file(&installed).unwrap();
    assert!(selected().is_none());
    assert_eq!(
        *warnings.borrow(),
        ["No compatible Java version was found. Using the default one."]
    );
}

#[test]
fn queued_java_cancel_precedes_validation_and_releases_the_operation() {
    let (_temp, engine) = fixture();
    let pause = engine.runtime.queue_pause.lock().unwrap();
    let params = JavaDownloadRequest {
        provider: MOJANG.into(),
        major: 17,
        id: "fixture".into(),
    };
    let (download, completed) = engine.queue_java_download(params.clone()).unwrap();
    assert!(engine.managing_java());
    assert!(engine.queue_java_download(params.clone()).is_err());
    assert!(
        engine
            .settings_update(crate::Config::from([("JavaDir".into(), "other".into())]))
            .is_err()
    );
    assert!(download.cancel());
    assert!(!download.cancel());
    drop(pause);
    assert_eq!(completed.recv_blocking().unwrap().unwrap(), None);
    assert!(!engine.managing_java());
    assert!(!engine.data.join("java").exists());
    let pause = engine.runtime.queue_pause.lock().unwrap();
    let (_, rejected) = engine.queue_java_download(params).unwrap();
    assert!(!download.cancel());
    drop(pause);
    assert!(rejected.recv_blocking().unwrap().is_err());
    assert!(!engine.managing_java());
    assert!(!download.cancel());
}

#[test]
fn publication_rejects_late_java_cancellation_and_shutdown_cancels_pending_work() {
    let (_temp, engine) = fixture();
    let pause = engine.runtime.queue_pause.lock().unwrap();
    let (download, completed) = engine
        .queue_java_download(JavaDownloadRequest {
            provider: String::new(),
            major: 0,
            id: String::new(),
        })
        .unwrap();
    download.begin_publication().unwrap();
    assert!(!download.cancel());
    drop(pause);
    assert!(completed.recv_blocking().unwrap().is_err());
    assert!(!engine.managing_java());
    let pause = engine.runtime.queue_pause.lock().unwrap();
    let (download, completed) = engine
        .queue_java_download(JavaDownloadRequest {
            provider: String::new(),
            major: 0,
            id: String::new(),
        })
        .unwrap();
    let closing = engine.clone();
    let shutdown = std::thread::spawn(move || closing.shutdown());
    let start = std::time::Instant::now();
    while !download.cancelled() {
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
        std::thread::yield_now();
    }
    assert!(!shutdown.is_finished());
    assert!(engine.begin_staging().is_err());
    drop(pause);
    shutdown.join().unwrap();
    assert!(!engine.managing_java());
    assert_eq!(completed.try_recv().unwrap().unwrap(), None);
    assert!(
        engine
            .queue_java_download(JavaDownloadRequest {
                provider: String::new(),
                major: 0,
                id: String::new()
            })
            .is_err()
    );
}

#[test]
fn java_publication_refuses_to_overwrite_a_late_destination() {
    let (_temp, engine) = fixture();
    let root = engine.data.join("java");
    let staged = fake_runtime(&root);
    let destination = root.join("external");
    fs::create_dir(&destination).unwrap();
    assert!(crate::library::rename_exclusive(&staged, &destination).is_err());
    assert!(destination.is_dir());
    assert_eq!(fs::read(staged.join("bin/java")).unwrap(), b"fixture only");
}

#[test]
fn java_catalog_preserves_provider_recommendations_and_instance_scope() {
    let (_temp, engine) = fixture();
    let provider = "net.adoptium.java";
    let index = |uid: &str, versions: &[&str]| {
        let root = engine.data.join("meta").join(uid);
        fs::create_dir_all(&root).unwrap();
        let versions: Vec<_> = versions
            .iter()
            .map(|version| json!({"version": version, "releaseTime": "2025-01-01"}))
            .collect();
        let data = json!({"formatVersion":1, "uid":uid, "versions":versions});
        fs::write(root.join("index.json"), data.to_string()).unwrap();
    };
    index(MOJANG, &["java21", "java17"]);
    index(provider, &["java21", "java11", "java17", "java11", "java0"]);
    let request = || JavaCatalogRequest {
        provider: Some(provider.into()),
        refresh: false,
    };
    let global = engine.settings_java_catalog(request()).unwrap();
    assert_eq!(global.provider.as_deref(), Some(provider));
    assert_eq!(global.majors, [11, 17, 21]);
    assert_eq!(global.recommended.as_deref(), Some(&[17, 21][..]));
    assert_eq!(global.pinnable.as_deref(), Some(&[8, 17, 21, 25][..]));
    let path = engine.data.join("instances/Seed");
    fs::create_dir_all(path.join("patches")).unwrap();
    fs::write(
        path.join("instance.cfg"),
        "name=Seed\nInstanceType=OneSix\n",
    )
    .unwrap();
    let instance = || {
        engine
            .instances_java_catalog(("Seed".into(), request()))
            .unwrap()
    };
    assert_eq!(instance().recommended, Some(global.majors.clone()));
    fs::write(
        path.join("mmc-pack.json"),
        json!({"components":[{"uid":"net.minecraft","version":"fixture"}]}).to_string(),
    )
    .unwrap();
    let patch = path.join("patches/net.minecraft.json");
    fs::write(&patch, json!({"compatibleJavaMajors":[8, 11]}).to_string()).unwrap();
    let scoped = instance();
    assert_eq!(scoped.recommended, Some(vec![11]));
    assert!(scoped.pinnable.is_none());
    for data in [json!({}), json!({"compatibleJavaMajors":[]})] {
        fs::write(&patch, data.to_string()).unwrap();
        assert_eq!(instance().recommended, Some(global.majors.clone()));
    }
    fs::write(&patch, json!({"compatibleJavaMajors":[25]}).to_string()).unwrap();
    assert_eq!(instance().recommended, Some(Vec::new()));
    fs::write(&patch, b"invalid").unwrap();
    assert!(instance().recommended.is_none());
    fs::write(
        engine.data.join("meta").join(provider).join("index.json"),
        b"{}",
    )
    .unwrap();
    let failed = engine.settings_java_catalog(request()).unwrap();
    assert_eq!(failed.error.as_deref(), Some("Invalid metadata index."));
    assert_eq!(failed.providers.len(), 4);
    assert!(failed.majors.is_empty());
}

#[test]
fn java_downloads_return_sorted_local_builds_with_matching_install_ids() {
    let (_temp, engine) = fixture();
    let root = engine.data.join("meta").join(MOJANG);
    fs::create_dir_all(&root).unwrap();
    let index = json!({"formatVersion":1,"uid":MOJANG,"versions":[{"version":"java17","releaseTime":"2025-01-01"}]});
    fs::write(root.join("index.json"), index.to_string()).unwrap();
    let runtime = |name: &str, build: u32, platform: &str| {
        json!({
            "name":name, "version":{"major":17,"build":build}, "runtimeOS":platform,
            "downloadType":"archive", "packageType":"JDK", "releaseTime":"2025-01-01T12:00:00Z"
        })
    };
    let mut unspecified = runtime("base", 1, install::platform());
    unspecified.as_object_mut().unwrap().remove("packageType");
    let data = json!({"formatVersion":1, "uid":MOJANG, "version":"java17", "runtimes":[
        unspecified, runtime("older",1,install::platform()), runtime("other",3,"other"),
        runtime("newer",2,install::platform())
    ]});
    fs::write(root.join("java17.json"), data.to_string()).unwrap();
    let builds = engine
        .settings_java_downloads(JavaBuildRequest {
            provider: MOJANG.into(),
            major: 17,
            refresh: false,
        })
        .unwrap();
    assert_eq!(builds.len(), 3);
    assert_eq!(builds[2].id, "base|17.0.0.1|");
    assert!(builds[2].package_type.is_empty());
    assert_eq!(builds[0].id, "newer|17.0.0.2|JDK");
    assert_eq!(builds[0].version, "17.0.0.2");
    assert_eq!(builds[0].released, "2025-01-01");
    assert_eq!(builds[1].name, "older");
}

#[test]
fn tied_java_downloads_use_release_instants_then_natural_names() {
    let (_temp, engine) = fixture();
    let root = engine.data.join("meta").join(MOJANG);
    fs::create_dir_all(&root).unwrap();
    let index = json!({"formatVersion":1,"uid":MOJANG,"versions":[{"version":"java21","releaseTime":"2025-01-01"}]});
    fs::write(root.join("index.json"), index.to_string()).unwrap();
    let runtime = |name: &str, release: &str| {
        json!({
            "name":name, "version":{"major":21,"build":9}, "runtimeOS":install::platform(),
            "downloadType":"archive", "packageType":"JDK", "releaseTime":release
        })
    };
    let data = json!({"formatVersion":1, "uid":MOJANG, "version":"java21","runtimes":[
        runtime("JDK2","2026-01-01T01:00:00Z"),
        runtime("jdk10","2026-01-01T01:00:00Z"),
        runtime("jdk9","2026-01-01T02:00:00+01:00"),
        runtime("older","2026-01-01T02:30:00+02:00"),
        runtime("newer","2025-12-31T22:00:00-05:00")
    ]});
    fs::write(root.join("java21.json"), data.to_string()).unwrap();
    let builds = engine
        .settings_java_downloads(JavaBuildRequest {
            provider: MOJANG.into(),
            major: 21,
            refresh: false,
        })
        .unwrap();
    assert_eq!(
        builds.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(),
        ["newer", "jdk10", "jdk9", "JDK2", "older"]
    );
    assert_eq!(builds[1].id, "jdk10|21.0.0.9|JDK");
}

#[test]
fn invalid_java_major_fails_without_loading_metadata() {
    let (_temp, engine) = fixture();
    for major in [0, i32::MAX as u32 + 1] {
        assert!(
            engine
                .settings_java_downloads(JavaBuildRequest {
                    provider: MOJANG.into(),
                    major,
                    refresh: false,
                })
                .is_err()
        );
        let (_, result) = engine
            .queue_java_download(JavaDownloadRequest {
                provider: MOJANG.into(),
                major,
                id: "fixture".into(),
            })
            .unwrap();
        assert!(result.recv_blocking().unwrap().is_err());
    }
}

fn offer_runtime(engine: &Engine, payload: &[u8]) -> (String, std::thread::JoinHandle<()>) {
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader, Cursor, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "fixture/bin/java",
        zip::write::SimpleFileOptions::default().unix_permissions(0o755),
    )
    .unwrap();
    zip.write_all(payload).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let hash = hex::encode(Sha256::digest(&bytes));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/runtime", listener.local_addr().unwrap());
    let metadata = json!({
        "formatVersion":1, "uid":MOJANG, "version":"java21",
        "runtimes":[{
            "name":"fixture", "runtimeOS":install::platform(), "downloadType":"archive",
            "checksum":{"hash":hash}, "url":url
        }]
    });
    let meta = engine.data.join("meta").join(MOJANG);
    fs::create_dir_all(&meta).unwrap();
    java_index(&meta, &[21]);
    fs::write(meta.join("java21.json"), metadata.to_string()).unwrap();
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("Expected a checked runtime download: {e}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = String::new();
        let mut input = BufReader::new(&stream);
        while !request.ends_with("\r\n\r\n") {
            assert!(input.read_line(&mut request).unwrap() > 0);
        }
        assert!(request.starts_with("GET /runtime HTTP/"));
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        )
        .unwrap();
        stream.write_all(&bytes).unwrap();
    });
    (hash, server)
}

#[test]
fn unstartable_java_updates_keep_the_working_runtime_and_retry() {
    if install::platform().is_empty() {
        return;
    }
    let (_temp, engine) = fixture();
    let mut profile = selection_profile();
    profile.majors = vec![21];
    let config = engine.data.join("sheeplauncher.cfg");
    let target = fake_runtime(&engine.data.join("java"));
    let identity = directory_identity(&target).unwrap();
    let path = target.join("bin/java");
    fs::write(target.join(".sheep-installed"), b"").unwrap();
    let saved = Config::from([
        ("AutomaticJavaSwitch".into(), "true".into()),
        ("AutomaticJavaDownload".into(), "true".into()),
        ("AutomaticJavaUpdate".into(), "true".into()),
        (
            "AutomaticJavaHashes".into(),
            json!({"fixture":"a".repeat(40)}).to_string(),
        ),
    ]);
    write_config(&config, &saved).unwrap();
    let original = fs::read(&config).unwrap();
    let warnings = std::cell::RefCell::new(Vec::new());
    let report = |level: &str, message: &str| {
        assert_eq!(level, "WARNING");
        warnings.borrow_mut().push(message.to_owned());
    };
    let select = || {
        engine
            .select_java(
                &Config::new(),
                &profile,
                java::Selection {
                    report: &report,
                    ..selection("", false)
                },
                &|| false,
                |candidate| {
                    let bytes = fs::read(candidate).unwrap();
                    match bytes.as_slice() {
                        b"broken" => Err("missing library".into()),
                        b"wrong major" => Ok(Java {
                            version: "17".into(),
                            ..synthetic_probe(candidate)?
                        }),
                        b"replacement" | b"fixture only" => synthetic_probe(candidate),
                        _ => panic!("Unexpected probe"),
                    }
                },
            )
            .unwrap()
    };
    for (payload, reason) in [
        ("broken", "failed its startup check"),
        ("wrong major", "unexpected major version"),
    ] {
        let (_, server) = offer_runtime(&engine, payload.as_bytes());
        assert_eq!(select().path, path);
        server.join().unwrap();
        assert_eq!(warnings.borrow().len(), 1);
        assert!(warnings.borrow_mut().pop().unwrap().contains(reason));
        assert_eq!(fs::read(&config).unwrap(), original);
        assert_eq!(fs::read(&path).unwrap(), b"fixture only");
        assert_eq!(directory_identity(&target), Some(identity));
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
    }
    let (hash, server) = offer_runtime(&engine, b"replacement");
    if unsafe { libc::geteuid() } != 0 {
        let root = target.parent().unwrap();
        let original_mode = fs::metadata(root).unwrap().permissions();
        fs::set_permissions(root, fs::Permissions::from_mode(0o500)).unwrap();
        let fallback = select();
        fs::set_permissions(root, original_mode).unwrap();
        assert_eq!(fallback.path, path);
        assert!(
            warnings
                .borrow_mut()
                .pop()
                .unwrap()
                .contains("temporary Java download directory")
        );
        assert_eq!(fs::read(&config).unwrap(), original);
        assert_eq!(directory_identity(&target), Some(identity));
    }
    assert_eq!(select().path, path);
    server.join().unwrap();
    assert!(warnings.borrow().is_empty());
    assert_eq!(fs::read(&path).unwrap(), b"replacement");
    assert_ne!(directory_identity(&target), Some(identity));
    assert_eq!(
        install::automatic_hash(&engine.global().unwrap(), "fixture"),
        Some(hash)
    );
}

#[test]
fn java_update_falls_back_only_after_an_intact_rollback() {
    if install::platform().is_empty() {
        return;
    }
    let (_temp, engine) = fixture();
    let mut profile = selection_profile();
    profile.majors = vec![21];
    let config = engine.data.join("sheeplauncher.cfg");
    let target = fake_runtime(&engine.data.join("java"));
    let identity = directory_identity(&target);
    let path = target.join("bin/java");
    fs::write(target.join(".sheep-installed"), b"").unwrap();
    for altered in [false, true] {
        let mut saved = Config::from([
            ("AutomaticJavaDownload".into(), "true".into()),
            ("AutomaticJavaSwitch".into(), "true".into()),
            ("AutomaticJavaUpdate".into(), "true".into()),
            (
                "AutomaticJavaHashes".into(),
                json!({"fixture":"a".repeat(40)}).to_string(),
            ),
        ]);
        write_config(&config, &saved).unwrap();
        let (_, server) = offer_runtime(&engine, b"candidate");
        let warned = std::cell::Cell::new(false);
        let report = |level: &str, message: &str| {
            assert_eq!(level, "WARNING");
            assert!(message.contains("automatic Java selection changed"));
            warned.set(true);
        };
        let result = engine.select_java(
            &Config::new(),
            &profile,
            java::Selection {
                report: &report,
                ..selection("", false)
            },
            &|| false,
            |candidate| {
                if candidate != path {
                    if altered {
                        fs::write(target.join("changed"), b"keep").unwrap();
                    } else {
                        saved.insert(
                            "AutomaticJavaHashes".into(),
                            json!({"fixture":"b".repeat(40)}).to_string(),
                        );
                        write_config(&config, &saved).unwrap();
                    }
                }
                synthetic_probe(candidate)
            },
        );
        server.join().unwrap();
        if altered {
            assert!(
                result
                    .err()
                    .unwrap()
                    .contains("changed during installation")
            );
            assert_eq!(fs::read(target.join("changed")).unwrap(), b"keep");
        } else {
            assert_eq!(result.unwrap().path, path);
        }
        assert_ne!(warned.get(), altered);
        assert_eq!(directory_identity(&target), identity);
        assert_eq!(fs::read(&path).unwrap(), b"fixture only");
        assert_eq!(
            engine.global().unwrap()["AutomaticJavaHashes"],
            saved["AutomaticJavaHashes"]
        );
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
    }
}

#[test]
fn automatic_java_reuses_and_updates_a_download_without_an_instance_override() {
    if install::platform().is_empty() {
        return;
    }
    let (_temp, engine) = fixture();
    let mut profile = selection_profile();
    profile.majors = vec![21];
    let config = engine.data.join("sheeplauncher.cfg");
    let target = engine.data.join("java/fixture");
    let marker = target.join(".sheep-installed");
    let path = target.join("bin/java");
    let inherited = Config::new();
    let select = |settings: &Config, offline| {
        engine
            .select_java(
                settings,
                &profile,
                selection("", offline),
                &|| false,
                synthetic_probe,
            )
            .unwrap()
            .path
    };
    let (initial, download) = offer_runtime(&engine, b"first");
    assert_eq!(select(&inherited, false), path);
    download.join().unwrap();
    assert!(marker.is_file());
    let original = engine.global().unwrap();
    assert_eq!(install::automatic_hash(&original, "fixture"), Some(initial));
    assert!(!original.contains_key("AutomaticJava"));
    let identity = directory_identity(&target).unwrap();
    let unchanged = |settings, offline| {
        assert_eq!(select(settings, offline), path);
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert_eq!(directory_identity(&target), Some(identity));
    };
    unchanged(&inherited, false);
    let (latest, update) = offer_runtime(&engine, b"second");
    unchanged(&inherited, true);
    let manual = Config::from([
        ("OverrideJavaLocation".into(), "true".into()),
        ("JavaPath".into(), path.to_str().unwrap().into()),
    ]);
    unchanged(&manual, false);
    for (key, value) in [
        ("AutomaticJavaHashes", "{}".to_owned()),
        (
            "AutomaticJavaHashes",
            json!({"fixture":"invalid"}).to_string(),
        ),
        ("AutomaticJavaUpdate", "false".to_owned()),
        ("PinnedJavaPaths", json!({"21":path}).to_string()),
    ] {
        let mut changed = original.clone();
        changed.insert(key.into(), value);
        write_config(&config, &changed).unwrap();
        unchanged(&inherited, false);
    }
    write_config(&config, &original).unwrap();
    fs::remove_file(&marker).unwrap();
    unchanged(&inherited, false);
    fs::write(&marker, b"").unwrap();
    assert_eq!(select(&inherited, false), path);
    update.join().unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"second");
    assert_ne!(directory_identity(&target), Some(identity));
    assert_eq!(
        install::automatic_hash(&engine.global().unwrap(), "fixture"),
        Some(latest)
    );
}

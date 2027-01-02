use super::*;
use crate::Event;
use sha2::Digest;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

#[test]
fn command_expansion_and_overlay_follow_explicit_instance_environment() {
    let (_temp, mut job, _) = fixture();
    let java = std::path::Path::new("java");
    let key = "DYLD_INSERT_LIBRARIES";
    assert!(
        !job.environment_with_overlay(java, &[], Some(String::new()))
            .contains_key(key)
    );
    assert_eq!(
        job.environment_with_overlay(java, &[], Some("overlay".into()))[key],
        "overlay"
    );
    job.settings.insert(
        "Env".into(),
        json!({
            "DYLD_INSERT_LIBRARIES":"custom",
            "JAVA_HOME":"synthetic JDK",
            "INST_NAME":"preview",
        })
        .to_string(),
    );
    assert_eq!(
        job.environment_with_overlay(java, &[], Some("overlay".into()))[key],
        "custom"
    );
    let command = job
        .command("tool $JAVA_HOME ${INST_NAME} $JAVA_TOOL_OPTIONS", java, &[])
        .unwrap();
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        ["synthetic JDK", "preview", "$JAVA_TOOL_OPTIONS"]
    );
    assert!(
        command.get_envs().any(|(name, value)| name == "JAVA_HOME"
            && value == Some(std::ffi::OsStr::new("synthetic JDK")))
    );
}

#[test]
#[cfg(unix)]
fn wrapper_command_uses_expanded_paths_and_reports_the_unavailable_program() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp, mut job, events) = fixture();
    let java = Path::new("/bin/false");
    assert_eq!(
        job.wrapper_command("''", java, &[]).unwrap_err(),
        "The wrapper command is empty after expanding its arguments."
    );
    let folder = job.game.join("custom bin");
    fs::create_dir(&folder).unwrap();
    let program = folder.join("example-wrapper");
    job.settings.insert(
        "Env".into(),
        json!({"PATH":folder,"PROGRAM":"example-wrapper"}).to_string(),
    );
    for create in [false, true] {
        if create {
            fs::write(&program, b"test").unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert_eq!(
            job.wrapper_command("$PROGRAM local-argument", java, &[])
                .unwrap_err(),
            "The wrapper command \"example-wrapper\" couldn't be found."
        );
    }
    assert!(events.try_recv().is_err());
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    let cmd = job
        .wrapper_command("$PROGRAM \"$INST_DIR\" fixture-game-token", java, &[])
        .unwrap();
    assert_eq!(cmd.get_program(), "example-wrapper");
    assert_eq!(cmd.get_args().next(), Some(job.path.as_os_str()));
    let Event::Launch(event) = events.try_recv().unwrap() else {
        panic!()
    };
    assert!(
        matches!(event.state,LaunchState::Log {level:LogLevel::Launcher,message} if message=="Wrapper command is:\n$PROGRAM \"$INST_DIR\" <ACCESS TOKEN>\n\n")
    );
    let relative = job
        .wrapper_command("\"./custom bin/example-wrapper\"", java, &[])
        .unwrap();
    assert_eq!(relative.get_current_dir(), Some(job.game.as_ref()));
}

#[test]
fn environment_players_get_independent_startup_windows() {
    let (_first_dir, mut first, _) = fixture();
    let (_second_dir, mut second, _) = fixture();
    Arc::get_mut(&mut first.session).unwrap().ready = Some(first.game.join("ready"));
    Arc::get_mut(&mut second.session).unwrap().ready = Some(second.game.join("ready"));
    let submitted = Instant::now();
    let after_snapshot = submitted + Duration::from_secs(90);
    let second_start = after_snapshot + Duration::from_secs(60);
    let third_waits = |now| {
        [&first.session, &second.session]
            .iter()
            .any(|player| player.waiting_for_window(now))
    };
    assert!(first.session.waiting_for_window(after_snapshot));
    first.session.started.set(after_snapshot).unwrap();
    assert!(
        first
            .session
            .waiting_for_window(second_start - Duration::from_millis(1))
    );
    assert!(!first.session.waiting_for_window(second_start));
    assert!(third_waits(second_start));
    second.session.started.set(second_start).unwrap();
    assert!(third_waits(second_start + Duration::from_secs(59)));
    assert!(!third_waits(second_start + Duration::from_secs(60)));
    fs::write(second.game.join("ready"), []).unwrap();
    assert!(!third_waits(second_start));
    fs::remove_file(second.game.join("ready")).unwrap();
    second.session.stop();
    assert!(!third_waits(second_start));
}

#[test]
fn cancelled_environment_registrations_complete_in_submission_order() {
    let (_temp, job, events) = fixture();
    let engine = job.engine;
    let pause = engine.launches.queue_pause.lock().unwrap();
    let ids = ["first", "second", "third"];
    let receipts = ids.map(|id| {
        engine
            .queue_launch(
                LaunchRequest {
                    player: Some(LaunchPlayer {
                        environment_id: "group".into(),
                        player_id: id.into(),
                    }),
                    ..LaunchRequest::new(id, "Seed")
                },
                |_, _| {},
            )
            .unwrap()
    });
    for id in ids.into_iter().rev() {
        engine.launch_cancel(id.to_owned()).unwrap();
    }
    drop(pause);
    for (receipt, id) in receipts.into_iter().zip(ids) {
        assert_eq!(
            receipt.recv_blocking().unwrap().unwrap(),
            LaunchReceipt::accepted(id.into())
        );
        let Event::Launch(event) = events.recv_blocking().unwrap() else {
            panic!("Expected a launch event")
        };
        assert_eq!(event.state, LaunchState::aborted());
        assert_eq!(event.id, id);
    }
    assert!(!engine.any_running());
    assert!(
        engine
            .launches
            .queued
            .lock()
            .unwrap()
            .environments
            .is_empty()
    );
}

#[test]
#[cfg(unix)]
fn player_batch_cancellation() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let data = home.join("data");
    let source = data.join("instances/Seed");
    fs::create_dir_all(source.join(".minecraft")).unwrap();
    const UUID: &str = "1111111111114111811111111111111a";
    const GUEST: &str = "2222222222224222822222222222222b";
    const FIRST: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    const SECOND: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    const ENVIRONMENT: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    fs::write(
        source.join("instance.cfg"),
        format!("InstanceType=OneSix\nname=Seed\nuuid={UUID}\n"),
    )
    .unwrap();
    fs::write(source.join("mmc-pack.json"),json!({"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1","important":true}]}).to_string()).unwrap();
    fs::write(
        data.join("sheeplauncher.cfg"),
        "MetaURLOverride=http://127.0.0.1:1\n",
    )
    .unwrap();
    let file = File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(data.join("accounts.json"))
        .unwrap();
    serde_json::to_writer(file,&json!({"formatVersion":3,"accounts":[{
        "type":"MSA","active":false,"msa-client-id":"00000000-0000-4000-8000-000000000002",
        "profile":{"id":GUEST.to_uppercase(),"name":"FixtureGuest","skin":{"id":"","url":"","variant":"classic"},"capes":[]},
        "entitlement":{"ownsMinecraft":false,"canPlayMinecraft":false}
    }]})).unwrap();
    let (engine, events) = Engine::open(data.clone(), home).unwrap();
    let player = |id: &str, player: &str| LaunchRequest {
        instance_uuid: Some(UUID.into()),
        player: Some(LaunchPlayer {
            environment_id: ENVIRONMENT.into(),
            player_id: player.into(),
        }),
        profile_id: Some(GUEST.into()),
        ..LaunchRequest::new(id, "Seed")
    };
    let pause = engine.launches.pause.lock().unwrap();
    let first = engine
        .queue_launch(player("alpha", FIRST), |_, _| {})
        .unwrap();
    let second = engine
        .queue_launch(player("beta", SECOND), |_, _| {})
        .unwrap();
    assert_eq!(
        first.recv_blocking().unwrap().unwrap(),
        LaunchReceipt::accepted("alpha".into())
    );
    assert_eq!(
        second.recv_blocking().unwrap().unwrap(),
        LaunchReceipt::accepted("beta".into())
    );
    assert!(engine.launch_start(player("duplicate", FIRST)).is_err());
    assert!(
        engine
            .settings_update(crate::Config::from([(
                "InstanceDir".into(),
                "other".into()
            )]))
            .is_err()
    );
    for id in ["alpha", "beta"] {
        engine.launch_cancel(id.to_owned()).unwrap();
    }
    drop(pause);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..2 {
        let Event::Launch(event) = events.recv_blocking().unwrap() else {
            panic!("Expected a launch event")
        };
        assert_eq!(event.state, LaunchState::aborted());
        seen.insert(event.id);
    }
    assert_eq!(
        seen,
        ["alpha".to_owned(), "beta".to_owned()]
            .into_iter()
            .collect()
    );
    assert!(!engine.any_running());
    for player in [FIRST, SECOND] {
        let folder = File::open(
            data.join(".environment-players")
                .join(ENVIRONMENT)
                .join(player)
                .join(UUID),
        )
        .unwrap();
        folder.try_lock().unwrap();
    }
}

#[test]
fn disabled_patch_conflicts_leave_profile_untouched() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let source = engine.data.join("instances/Seed");
    fs::create_dir_all(source.join("patches")).unwrap();
    const PROFILE: &str = r#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1"},{"uid":"qa.first","version":"1","disabled":true},{"uid":"qa.second","version":"1"}]}"#;
    fs::write(source.join("mmc-pack.json"), PROFILE).unwrap();
    fs::write(
        source.join("patches/net.minecraft.json"),
        r#"{"uid":"net.minecraft","version":"1.20.1"}"#,
    )
    .unwrap();
    for (name, version) in [("qa.first", "1"), ("qa.second", "2")] {
        fs::write(
            source.join(format!("patches/{name}.json")),
            json!({"uid":name,"version":"1","requires":[{"uid":"qa.shared","equals":version}]})
                .to_string(),
        )
        .unwrap();
    }
    assert_eq!(
        engine.resolve_profile(&source, false).unwrap_err(),
        "Conflicting requirements detected during dependency checking!"
    );
    assert_eq!(
        fs::read_to_string(source.join("mmc-pack.json")).unwrap(),
        PROFILE
    );
}

pub(super) fn fixture() -> (tempfile::TempDir, Job, async_channel::Receiver<Event>) {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, events) = Engine::open(home.join("data"), home).unwrap();
    let path = engine.data.join("instances/Seed");
    let game = path.join(".minecraft");
    fs::create_dir_all(&game).unwrap();
    fs::create_dir_all(path.join("patches")).unwrap();
    fs::write(
        path.join("instance.cfg"),
        "name=Seed\nInstanceType=OneSix\n",
    )
    .unwrap();
    let lock = engine.lock_instance("Seed").unwrap();
    let session = Arc::new(Session {
        console: None,
        id: "test-launch".into(),
        instance: "Seed".into(),
        account: "1111111111114111811111111111111a".into(),
        temporary_offline: false,
        inherited_revision: Some(0),
        player: None,
        minimum_mib: AtomicU64::new(0),
        server: false,
        ready: None,
        resource_settings: None,
        started: OnceLock::new(),
        playtime: Mutex::default(),
        finished: AtomicBool::new(false),
        cancel: Arc::new(AtomicBool::new(false)),
        prompt: Mutex::new(None),
        process_started: AtomicBool::new(false),
        closing: AtomicBool::new(false),
        authenticated: AtomicBool::new(true),
    });
    let account = LaunchAccount {
        id: session.account.clone(),
        name: "Wool".into(),
        access_token: "fixture-game-token".into(),
        user_type: "msa",
        client_id: "fixture-client".into(),
        xuid: "fixture-xid".into(),
        offline: false,
        network_offline: false,
    };
    let game = GameDirectory::selected(&path, String::new()).unwrap();
    let job = Job {
        engine,
        session,
        path,
        game,
        params: LaunchRequest::new("test-launch", "Seed"),
        settings: Config::new(),
        account,
        failures: Vec::new(),
        failure_level: LogLevel::Error,
        exit_code: -1,
        lock,
    };
    (temp, job, events)
}

#[test]
#[cfg(unix)]
fn selected_game_icon_is_saved_without_following_links() {
    let (_temp, job, _events) = fixture();
    let key = "sheep-gradient:yuzu";
    fs::write(job.path.join("instance.cfg"), format!("iconKey={key}\n")).unwrap();
    let icon = job.game.join("icon.png");
    job.save_game_icon().unwrap();
    assert_eq!(
        image::open(&icon).unwrap().to_rgba8(),
        job.engine.icon_image(key).unwrap().to_rgba8()
    );
    let protected = job.path.join("protected");
    fs::write(&protected, b"original").unwrap();
    fs::remove_file(&icon).unwrap();
    std::os::unix::fs::symlink(&protected, &icon).unwrap();
    assert!(job.save_game_icon().is_err());
    assert_eq!(fs::read(protected).unwrap(), b"original");
    assert!(icon.is_symlink());
}

#[test]
fn editor_join_rejects_a_replaced_world_while_named_targets_remain_name_based() {
    let (_temp, job, _events) = fixture();
    let world = job.game.join("saves/Canopy");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat"), b"original").unwrap();
    let (dev, ino) = crate::library::directory_identity(&world).unwrap();
    let mut named = LaunchRequest::new("test", "Seed");
    named.quick_play = Some(QuickPlay::World("Canopy".into()));
    let mut selected = named.clone();
    selected.quick_play = Some(QuickPlay::SelectedWorld {
        name: "Canopy".into(),
        identity: format!("{dev}:{ino}"),
    });
    options::check_world(&job.engine, &job.game, &selected).unwrap();
    fs::rename(&world, job.game.join("parked")).unwrap();
    fs::create_dir(&world).unwrap();
    fs::write(world.join("level.dat"), b"replacement").unwrap();
    assert!(
        options::check_world(&job.engine, &job.game, &selected)
            .unwrap_err()
            .contains("world changed")
    );
    options::check_world(&job.engine, &job.game, &named).unwrap();
    fs::create_dir(job.game.parent().unwrap().join("minecraft")).unwrap();
    assert!(options::check_world(&job.engine, &job.game, &named).is_err());
}

#[test]
fn single_memory_edits_use_the_displayed_limits_of_existing_instances() {
    for (edit, min, max) in [
        (json!({"MaxMemAlloc":3072}), 512, 3072),
        (json!({"MinMemAlloc":1024}), 1024, 4096),
        (json!({"MaxMemAlloc":256}), 256, 512),
    ] {
        let (_temp, mut job, _events) = fixture();
        drop(job.lock);
        let engine = &job.engine;
        let cfg = job.path.join("instance.cfg");
        let mut seed = fs::read_to_string(&cfg).unwrap();
        seed.push_str("OverrideMemory=true\nMinMemAlloc=4096\nMaxMemAlloc=512\n");
        fs::write(&cfg, seed).unwrap();
        let editor = engine.for_editor(&engine.load_library().unwrap().instances[0]);
        let original = fs::read(&cfg).unwrap();
        let shown = editor.instances_settings(()).unwrap().values;
        assert_eq!(shown["MinMemAlloc"], 512);
        assert_eq!(shown["MaxMemAlloc"], 4096);
        let invalid = serde_json::from_value(json!({"MaxMemAlloc":7})).unwrap();
        assert!(editor.instances_settings_update(invalid).is_err());
        let changes = serde_json::from_value(edit).unwrap();
        let preview = editor.instance_settings_preview(&changes).unwrap();
        assert_eq!(fs::read(&cfg).unwrap(), original);
        assert_eq!(preview.values["MinMemAlloc"], min);
        assert_eq!(preview.values["MaxMemAlloc"], max);
        let saved = editor.instances_settings_update(changes).unwrap();
        assert_eq!(saved.values, preview.values);
        job.lock = engine.lock_instance("Seed").unwrap();
        let disk = crate::read_config(&cfg).unwrap();
        assert_eq!(disk["MinMemAlloc"], min.to_string());
        assert_eq!(disk["MaxMemAlloc"], max.to_string());
        job.settings = engine.effective_settings(&job.path).unwrap();
        let args = job.pre_load_java_args();
        assert!(args.contains(&format!("-Xms{min}m")));
        assert!(args.contains(&format!("-Xmx{max}m")));
    }
}

#[test]
fn native_script_and_console_preserve_options_without_exposing_session() {
    let (_temp, mut job, events) = fixture();
    let java = crate::runtime::Java {
        path: job.path.join("test-java"),
        version: "17.0.1".into(),
        arch: "aarch64".into(),
        vendor: "Fixture".into(),
        runtime_home: None,
        warnings: String::new(),
    };
    let cfg = &mut job.settings;
    for name in ["GLFW", "OpenAL", "SDL"] {
        let library = format!("lib{name}.dylib");
        fs::write(job.engine.data.join(&library), b"synthetic").unwrap();
        cfg.insert(format!("UseNative{name}"), "true".into());
        cfg.insert(format!("Custom{name}Path"), library);
    }
    for (key, value) in [
        ("name", "Synthetic instance"),
        ("MinMemAlloc", "4096"),
        ("MaxMemAlloc", "512"),
        ("OnlineFixes", "true"),
        ("JvmArgs", "-Dname=\"test value\" -Dpath='a b'"),
        ("OverrideCommands", "true"),
    ] {
        cfg.insert(key.into(), value.into());
    }
    job.params.window_size = Some([960, 480]);
    job.params.quick_play = Some(QuickPlay::World("Wool World".into()));
    let minecraft = json!({"uid":"net.minecraft","version":"1.20.1","name":"Minecraft","mainClass":"example.Main",
        "compatibleJavaMajors":[17],"minecraftArguments":"--username ${auth_player_name} --accessToken ${auth_access_token} --uuid ${auth_uuid}",
        "mainJar":{"name":"qa:fixture:1","MMC-hint":"local","MMC-filename":"fixture.jar"},
        "+traits":["legacyServices","feature:is_quick_play_singleplayer"],"+jvmArgs":["-Droot=${game_directory}", "-Dtoken=${auth_access_token}", "-Dsession=${auth_session}", "-Dxuid=${auth_xuid}", "-Duuid=${auth_uuid}"]});
    let profile = crate::metadata::Profile {
        minecraft: minecraft.clone(),
        components: vec![minecraft],
        majors: vec![17],
        java_name: String::new(),
    };
    let artifacts =
        super::prepare::Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
    let early = job.pre_load_java_args();
    let early_env = job.environment(&java.path, &early);
    assert_eq!(early_env["INST_JAVA_ARGS"], early.join(" "));
    assert!(early.contains(&"-Xms512m".into()) && early.contains(&"-Xmx4096m".into()));
    assert!(early.contains(&"-Dname=test value".into()));
    assert!(!early.iter().any(|item| item.starts_with("-Droot=")));
    if cfg!(target_os = "macos") {
        assert!(early.contains(&"-Xdock:icon=icon.png".into()));
        assert!(early.iter().any(|item| item.starts_with("-Xdock:name=")));
    }
    let args = job.java_args(&profile, &java, &artifacts);
    assert!(early.iter().all(|item| args.contains(item)));
    for name in ["GLFW", "OpenAL", "SDL"] {
        let path = job.engine.data.join(format!("lib{name}.dylib"));
        assert!(early.contains(&format!(
            "-Dorg.lwjgl.{}.libname={}",
            name.to_ascii_lowercase(),
            crate::runtime::java::argument_path(&path).display()
        )));
    }
    assert!(args.contains(&"-Dname=test value".into()));
    assert!(args.contains(&"-Xms512m".into()) && args.contains(&"-Xmx4096m".into()));
    assert!(args.contains(&"java.base/java.net=ALL-UNNAMED".into()));
    let environment = job.environment(&java.path, &args);
    for private in [
        &job.account.access_token,
        &job.account.id,
        &job.account.xuid,
    ] {
        assert!(!args.iter().any(|arg| arg.contains(private)));
        assert!(!environment["INST_JAVA_ARGS"].contains(private));
    }
    job.params.window_agent = Some(WindowAgent {
        fullscreen: false,
        path: job.path.join("agent.dylib"),
        window_id: 9,
        frontend_pid: 42,
        top_inset: 25.5,
    });
    job.params.tab_selection = Some(job.path.join("selection"));
    let session = Arc::get_mut(&mut job.session).unwrap();
    session.resource_settings = Some(job.path.join("policy"));
    session.ready = Some(job.path.join("ready"));
    let mut command = std::process::Command::new(&java.path);
    job.configure_window(&mut command, false);
    let expected_agent = format!(
        "-agentpath:{}=9,42,25.500000",
        job.path.join("agent.dylib").display()
    );
    assert!(command.get_args().any(|arg| arg == expected_agent.as_str()));
    for (key, filename) in [
        ("MINECRAFT_WORKSPACE_TAB_SELECTION", "selection"),
        ("SHEEP_RESOURCE_SETTINGS", "policy"),
        ("SHEEP_PLAYER_READY", "ready"),
    ] {
        let expected = job.path.join(filename);
        assert!(
            command
                .get_envs()
                .any(|(name, value)| name == key && value == Some(expected.as_os_str()))
        );
    }
    let script = job.launch_script(&profile, &artifacts).unwrap();
    assert!(script.contains("windowParams 960x480\n") && script.contains("worldName Wool World\n"));
    assert!(script.contains("param fixture-game-token\n"));
    assert!(!script.contains("param --fullscreen\n"));
    job.params.window_agent.as_mut().unwrap().fullscreen = true;
    let fullscreen = job.launch_script(&profile, &artifacts).unwrap();
    assert!(fullscreen.contains("param --fullscreen\n"));
    job.params.window_agent.as_mut().unwrap().fullscreen = false;
    job.log("INFO", &script);
    let Event::Launch(event) = events.recv_blocking().unwrap() else {
        panic!("Unexpected event")
    };
    let LaunchState::Log { message, .. } = event.state else {
        panic!("Expected a log event")
    };
    assert!(!message.contains("fixture-game-token") && !message.contains(&job.account.id));
    assert!(message.contains("<SESSION ID>") && message.contains("<ACCESS TOKEN>"));
    assert!(
        job.censor(&uuid::Uuid::parse_str(&job.account.id).unwrap().to_string())
            .contains("<PROFILE ID>")
    );
    let command = job
        .command(
            "test-wrapper \"$INST_MC_DIR\" ${INST_NAME}",
            &java.path,
            &args,
        )
        .unwrap();
    let values: Vec<_> = command.get_args().collect();
    assert_eq!(
        values,
        [
            crate::runtime::java::argument_path(&job.game).as_os_str(),
            std::ffi::OsStr::new("Synthetic instance")
        ]
    );
}

#[test]
fn uncached_component_http_failure_is_launch_scoped_and_redacted() {
    use std::io::{BufRead, BufReader, Write};
    let (_temp, mut job, _) = fixture();
    let manifest = json!({"formatVersion":1,"components":[
        {"uid":"net.minecraft","version":"1.20.1","important":true}
    ]})
    .to_string();
    fs::write(job.path.join("mmc-pack.json"), &manifest).unwrap();
    let cache = job.engine.data.join("meta/net.minecraft");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("index.json"), json!({
        "formatVersion":1,"uid":"net.minecraft","versions":[{"version":"1.20.1","releaseTime":"2025-01-01"}]
    }).to_string()).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let mut global = job.engine.global().unwrap();
    global.insert(
        "MetaURLOverride".into(),
        format!("{base}/fixture-game-token/"),
    );
    crate::write_config(&job.engine.data.join("sheeplauncher.cfg"), &global).unwrap();
    let other = job.engine.clone();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut head = String::new();
        let mut reader = BufReader::new(&stream);
        while !head.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut head).unwrap(), 0);
        }
        stream
            .write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
    });
    let error = job.profile().err().unwrap();
    server.join().unwrap();
    assert!(error.contains("HTTP 403 Forbidden"));
    assert_eq!(
        job.failures,
        [DownloadFailure {
            file: "1.20.1.json".into(),
            url: format!("{base}/<ACCESS TOKEN>/net.minecraft/1.20.1.json"),
            reason: "HTTP 403 Forbidden".into(),
            error_code: "403".into(),
        }]
    );
    assert!(other.take_launch_failure().is_none());
    assert!(job.engine.take_launch_failure().is_none());
    assert!(!cache.join("1.20.1.json").exists());
    assert_eq!(
        fs::read_to_string(job.path.join("mmc-pack.json")).unwrap(),
        manifest
    );
    job.failures.clear();
    job.account.network_offline = true;
    assert!(job.profile().is_err());
    assert!(job.failures.is_empty());
    job.session.stop();
    assert_eq!(job.profile().err().unwrap(), "Aborted");
    assert!(job.failures.is_empty());
}

#[test]
fn demo_versions_use_the_same_comparator_in_listing_and_launch() {
    let (_temp, job, _) = fixture();
    for (version, supported) in [
        ("1.2.5", false),
        ("1.3.1-pre1", false),
        ("1.3.1", true),
        ("24w33a", true),
        ("1.20-pre1", true),
    ] {
        fs::write(
            job.path.join("mmc-pack.json"),
            json!({"formatVersion":1,"components":[{"uid":"net.minecraft","version":version}]})
                .to_string(),
        )
        .unwrap();
        assert_eq!(
            job.engine.load_library().unwrap().instances[0].supports_demo,
            supported
        );
        let mut params = LaunchRequest::new("demo", "Seed");
        params.mode = LaunchMode::Demo("Demo".into());
        let result = job
            .engine
            .launch_options(&job.path, &job.settings, &mut params);
        if supported {
            result.unwrap();
        } else {
            assert!(result.unwrap_err().contains("does not support demo mode"));
        }
    }
}

#[test]
fn synthetic_auth_recovery_and_validation_precede_java() {
    let (_temp, job, events) = fixture();
    let engine = job.engine.clone();
    let path = job.path.clone();
    drop(job);
    fs::write(
        path.join("mmc-pack.json"),
        r#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1"}]}"#,
    )
    .unwrap();
    let mut params = LaunchRequest::new("first", "Seed");
    params.instance_uuid = Some("stale".into());
    assert!(
        engine
            .launch_start(params)
            .unwrap_err()
            .contains("shortcut has changed")
    );

    let mut params = LaunchRequest::new("first", "Seed");
    params.mode = LaunchMode::Demo("Demo".into());
    params.account_id = Some(String::new());
    assert!(
        engine
            .launch_start(params)
            .unwrap_err()
            .contains("demo launch cannot specify an account")
    );

    let mut params = LaunchRequest::new("first", "Seed");
    params.mode = LaunchMode::Offline("no".into());
    assert!(
        engine
            .launch_start(params)
            .unwrap_err()
            .contains("offline name")
    );
    let mut params = LaunchRequest::new("first", "Seed");
    params.mode = LaunchMode::Offline("no".into());
    params.allow_invalid_username = true;
    params.tab_selection = Some(PathBuf::from("invalid\0path"));
    assert!(
        engine
            .launch_start(params)
            .unwrap_err()
            .contains("Invalid environment variable")
    );

    let mut params = LaunchRequest::new("first", "Seed");
    params.window_agent = Some(WindowAgent {
        fullscreen: false,
        path: path.join("instance.cfg"),
        window_id: 1,
        frontend_pid: 1,
        top_inset: f64::NAN,
    });
    assert!(
        engine
            .launch_start(params)
            .unwrap_err()
            .contains("native window agent")
    );

    let mut params = LaunchRequest::new("first", "Seed");
    params.window_size = Some([0, 480]);
    assert!(
        engine
            .launch_start(params)
            .unwrap_err()
            .contains("width and height")
    );

    let mut params = LaunchRequest::new("first", "Seed");
    params.quick_play = Some(QuickPlay::World("../world".into()));
    assert!(
        engine
            .launch_start(params)
            .unwrap_err()
            .contains("existing world")
    );
    let mut params = LaunchRequest::new("first", "Seed");
    params.account_id = Some(String::new());
    engine.launch_start(params).unwrap();
    let Event::Launch(event) = events.recv_blocking().unwrap() else {
        panic!("Expected account recovery")
    };
    assert!(matches!(
        event.state,
        LaunchState::Exited {
            exit_code: Some(-1),
            error: Some(_),
            ..
        }
    ));
    assert!(!engine.any_running());
    engine.lock_instance("Seed").unwrap();
}

#[test]
fn cached_metadata_download_is_hash_checked_and_does_not_rewrite_external_files() {
    let (_temp, job, _) = fixture();
    let meta = job.engine.data.join("meta/net.minecraft");
    fs::create_dir_all(&meta).unwrap();
    let version = json!({"uid":"net.minecraft","formatVersion":1,"version":"1.20.1","compatibleJavaMajors":[17]});
    let contents = version.to_string();
    let hash = hex::encode(sha2::Sha256::digest(contents.as_bytes()));
    fs::write(meta.join("index.json"),json!({"formatVersion":1,"uid":"net.minecraft","versions":[{"version":"1.20.1","sha256":hash,"type":"release","releaseTime":"2024-08-08T02:00:00+02:00"}]}).to_string()).unwrap();
    fs::write(meta.join("1.20.1.json"), contents).unwrap();
    assert_eq!(
        job.engine
            .metadata_version("net.minecraft", "1.20.1", true)
            .unwrap(),
        version
    );
    let list = job.engine.creation_catalog(false).unwrap();
    assert_eq!(list.versions[0].release_time, "2024-08-08T00:00:00Z");
    assert_eq!(list.loaders.len(), 5);
    fs::write(meta.join("1.20.1.json"), "{}").unwrap();
    assert!(
        job.engine
            .metadata_version("net.minecraft", "1.20.1", true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(meta.join("1.20.1.json")).unwrap(), "{}");
}

#[test]
#[cfg(unix)]
fn metadata_clear_keeps_unrelated_cache_entries_and_never_follows_links() {
    let (_temp, job, _) = fixture();
    let root = &job.engine.data;
    let meta = root.join("meta");
    let cache = root.join("metacache");
    let keep = root.join("keep");
    fs::create_dir_all(meta.join("example")).unwrap();
    fs::write(&keep, "keep").unwrap();
    fs::write(meta.join("example/index.json"), "fixture").unwrap();
    std::os::unix::fs::symlink(&keep, meta.join("link")).unwrap();
    fs::write(&cache,r#"{"version":"1","entries":[{"base":"meta","path":"example/index.json"},{"base":"libraries","path":"qa-unrelated.jar"}]}"#).unwrap();
    job.engine.metadata_clear(()).unwrap();
    assert!(meta.is_dir() && fs::read_dir(&meta).unwrap().next().is_none());
    assert_eq!(fs::read_to_string(&keep).unwrap(), "keep");
    assert_eq!(
        crate::metadata::document(&cache).unwrap()["entries"],
        json!([{"base":"libraries","path":"qa-unrelated.jar"}])
    );
    fs::remove_dir(&meta).unwrap();
    std::os::unix::fs::symlink(root, &meta).unwrap();
    assert!(job.engine.metadata_clear(()).is_err());
    assert!(meta.is_symlink());
    assert_eq!(fs::read_to_string(&keep).unwrap(), "keep");
}

#[test]
fn metadata_clear_rejects_invalid_index_without_writes_and_retries() {
    let (_temp, job, _) = fixture();
    let root = &job.engine.data;
    let meta = root.join("meta");
    let file = meta.join("example/index.json");
    let cache = root.join("metacache");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "fixture").unwrap();

    for invalid in [
        "null",
        "true",
        "42",
        r#""invalid""#,
        "[]",
        "{}",
        r#"{"entries":null}"#,
        r#"{"entries":{}}"#,
        r#"{"entries":"invalid"}"#,
    ] {
        fs::write(&cache, invalid).unwrap();
        assert_eq!(
            job.engine.metadata_clear(()).unwrap_err(),
            "Could not clear metadata. Close Sheep and check the meta folder and metacache file permissions."
        );
        assert_eq!(fs::read_to_string(&cache).unwrap(), invalid);
        assert_eq!(fs::read_to_string(&file).unwrap(), "fixture");
    }

    let mut repaired = json!({
        "version": "1",
        "entries": [
            {"base": "meta", "path": "example/index.json"},
            {"base": "libraries", "path": "keep.jar", "etag": "keep"}
        ]
    });
    fs::write(&cache, repaired.to_string()).unwrap();
    job.engine.metadata_clear(()).unwrap();
    assert!(meta.is_dir() && fs::read_dir(&meta).unwrap().next().is_none());
    repaired["entries"].as_array_mut().unwrap().remove(0);
    assert_eq!(crate::metadata::document(&cache).unwrap(), repaired);
}

#[test]
fn automatic_minecraft_selection_respects_release_filter_and_local_patch() {
    let (_temp, mut job, _) = fixture();
    let folder = job.engine.data.join("meta/net.minecraft");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("index.json"),
        json!({"formatVersion":1,"uid":"net.minecraft","versions":[
            {"version":"1.20.1","type":"release","releaseTime":"2023-06-12T00:00:00Z"},
            {"version":"24w01a","type":"snapshot","releaseTime":"2024-01-03T00:00:00Z"},
            {"version":"1.20.4","type":"release","releaseTime":"2023-12-07T00:00:00Z"}
        ]})
        .to_string(),
    )
    .unwrap();
    let manifest = job.path.join("mmc-pack.json");
    fs::write(&manifest, json!({"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1","important":true,"cachedName":"Old name","cachedVersion":"1.20.1"}]}).to_string()).unwrap();
    let cfg = job.path.join("instance.cfg");
    let first = fs::read(&manifest).unwrap();
    for automatic in [true, false] {
        fs::write(&manifest, &first).unwrap();
        let config = format!(
            "name=Seed\nInstanceType=OneSix\nUseLatestMinecraftVersion=true\nUseLatestMinecraftVersionType=release\nAutomaticJava={automatic}\nOverrideJavaLocation=true\nJavaPath=runtime/java\n"
        );
        fs::write(&cfg, &config).unwrap();
        job.settings = job.engine.launch_settings(&job.path).unwrap();
        job.update_minecraft_version().unwrap();
        assert_eq!(job.engine.minecraft_version(&job.path).unwrap(), "1.20.4");
        assert_eq!(fs::read_to_string(&cfg).unwrap(), config);
        fs::write(&manifest, &first).unwrap();
        job.update_minecraft_version().unwrap();
        assert_eq!(job.engine.minecraft_version(&job.path).unwrap(), "1.20.4");
        assert_eq!(fs::read_to_string(&cfg).unwrap(), config);
    }
    let profile = fs::read_to_string(&manifest).unwrap();
    assert!(!profile.contains("cached"));
    assert!(!job.engine.update_latest_minecraft(&job.path, true).unwrap());
    assert_eq!(fs::read_to_string(&manifest).unwrap(), profile);
    assert!(
        job.engine
            .update_latest_minecraft(&job.path, false)
            .unwrap()
    );
    assert_eq!(job.engine.minecraft_version(&job.path).unwrap(), "24w01a");
    fs::create_dir_all(job.path.join("patches")).unwrap();
    fs::write(job.path.join("patches/net.minecraft.json"), "{}").unwrap();
    assert!(!job.engine.update_latest_minecraft(&job.path, true).unwrap());
    assert_eq!(job.engine.minecraft_version(&job.path).unwrap(), "24w01a");
}

pub(super) fn playtime_fixture() -> (tempfile::TempDir, Job) {
    let (temp, mut job, _) = fixture();
    let config = job.path.join("instance.cfg");
    fs::write(
        config,
        "name=Seed\nInstanceType=OneSix\nuuid=fixture\nlastTimePlayed=1\n",
    )
    .unwrap();
    job.game = GameDirectory::selected(&job.path, "fixture".into()).unwrap();
    job.settings = job.engine.launch_settings(&job.path).unwrap();
    job.engine
        .launches
        .active
        .lock()
        .unwrap()
        .insert(job.session.id.clone(), job.session.clone());
    (temp, job)
}

#[test]
fn running_playtime_updates_refresh_sort_and_creation_without_early_writes() {
    let (_temp, job) = playtime_fixture();
    let engine = &job.engine;
    fs::write(
        engine.data.join("sheeplauncher.cfg"),
        "InstSortMode=Playtime\n",
    )
    .unwrap();
    let config = job.path.join("instance.cfg");
    let position = || {
        engine
            .instances_creation_position(("Alpha".into(), "".into()))
            .unwrap()
    };
    job.session
        .started
        .set(Instant::now() - Duration::from_secs(600))
        .unwrap();
    let preparing = engine.load_library().unwrap();
    assert!(preparing.instances[0].running);
    assert_eq!(preparing.instances[0].play_time, 0);
    assert_eq!(preparing.instances[0].last_play_time, 1);
    assert_eq!(position(), 0);

    job.start_playtime(Instant::now() - Duration::from_secs(61))
        .unwrap();
    let saved = fs::read(&config).unwrap();
    assert!(
        !crate::read_config(&config)
            .unwrap()
            .contains_key("totalTimePlayed")
    );
    assert_eq!(position(), 1);
    let other = job.path.with_file_name("Other");
    fs::create_dir(&other).unwrap();
    fs::write(
        other.join("instance.cfg"),
        "InstanceType=OneSix\nname=Other\ntotalTimePlayed=60\n",
    )
    .unwrap();
    for _ in 0..2 {
        let refreshed = engine.load_library().unwrap();
        let row = &refreshed.instances[0];
        assert_eq!(row.id, "Seed");
        assert!(row.play_time >= 61);
        assert_eq!(row.play_time, row.last_play_time);
        let total = row.play_time + 60;
        assert_eq!(
            refreshed.global_playtime.unwrap(),
            format!("{}min {}s", total / 60, total % 60)
        );
        assert_eq!(fs::read(&config).unwrap(), saved);
    }
    job.finish_playtime().unwrap();
    let recorded = crate::read_config(&config).unwrap();
    let ended = engine.load_library().unwrap();
    let row = &ended.instances[0];
    assert_eq!(row.play_time.to_string(), recorded["totalTimePlayed"]);
    assert_eq!(row.last_play_time.to_string(), recorded["lastTimePlayed"]);
    assert_eq!(row.play_time, row.last_play_time);
    job.finish_playtime().unwrap();
    assert_eq!(crate::read_config(&config).unwrap(), recorded);
}

#[test]
fn cancelled_session_preserves_its_elapsed_time_and_original_total() {
    let (_temp, job) = playtime_fixture();
    let config = job.path.join("instance.cfg");
    let mut saved = crate::read_config(&config).unwrap();
    saved.insert("totalTimePlayed".into(), "90".into());
    crate::write_config(&config, &saved).unwrap();
    job.start_playtime(Instant::now() - Duration::from_secs(3))
        .unwrap();
    let refreshed = job.engine.load_library().unwrap();
    let row = &refreshed.instances[0];
    assert!(row.last_play_time >= 3);
    assert_eq!(row.play_time, 90 + row.last_play_time);
    assert_eq!(crate::read_config(&config).unwrap()["lastTimePlayed"], "1");
    job.session.stop();
    job.finish_playtime().unwrap();
    let saved = crate::read_config(&config).unwrap();
    let last = saved["lastTimePlayed"].parse::<u64>().unwrap();
    assert!(last >= row.last_play_time);
    assert_eq!(saved["totalTimePlayed"].parse::<u64>().unwrap(), 90 + last);
    let ended = job.engine.load_library().unwrap();
    assert_eq!(ended.instances[0].play_time, 90 + last);
    assert_eq!(ended.instances[0].last_play_time, last);
}

#[test]
fn active_playtime_requires_the_original_library_root_and_game_directory() {
    let (_temp, job) = playtime_fixture();
    let settings = job.engine.data.join("sheeplauncher.cfg");
    let replacement = job.engine.data.join("other/Seed");
    job.start_playtime(Instant::now() - Duration::from_secs(5))
        .unwrap();
    fs::create_dir_all(replacement.join(".minecraft")).unwrap();
    fs::copy(
        job.path.join("instance.cfg"),
        replacement.join("instance.cfg"),
    )
    .unwrap();
    fs::write(&settings, "InstanceDir=other\n").unwrap();
    let other = job.engine.load_library().unwrap();
    assert_eq!(other.instances[0].path, replacement);
    assert_eq!(other.instances[0].play_time, 0);
    fs::write(&settings, "InstanceDir=instances\n").unwrap();
    assert!(job.engine.load_library().unwrap().instances[0].play_time >= 5);
    fs::rename(&job.game, job.path.join("old-game")).unwrap();
    fs::create_dir(&job.game).unwrap();
    let changed = job.engine.load_library().unwrap();
    assert_eq!(changed.instances[0].play_time, 0);
    assert_eq!(changed.instances[0].last_play_time, 1);
    assert!(job.finish_playtime().is_err());
    assert!(job.session.playtime.lock().unwrap().is_none());
}

#[test]
fn player_playtime_does_not_affect_the_source_instance() {
    let (_temp, mut job, _) = fixture();
    job.path = job.engine.data.join("player");
    fs::create_dir_all(job.path.join(".minecraft")).unwrap();
    fs::write(job.path.join("instance.cfg"), "InstanceType=OneSix\n").unwrap();
    job.lock = Engine::lock_instance_directory(&job.path).unwrap();
    job.game = GameDirectory::selected(&job.path, String::new()).unwrap();
    Arc::get_mut(&mut job.session).unwrap().player = Some(LaunchPlayer {
        environment_id: "environment".into(),
        player_id: "player".into(),
    });
    job.engine
        .launches
        .active
        .lock()
        .unwrap()
        .insert(job.session.id.clone(), job.session.clone());
    job.start_playtime(Instant::now() - Duration::from_secs(60))
        .unwrap();
    let library = job.engine.load_library().unwrap();
    assert!(!library.instances[0].running);
    assert_eq!(library.instances[0].play_time, 0);
    assert_eq!(library.instances[0].last_play_time, 0);
    assert!(library.global_playtime.is_none());
    job.finish_playtime().unwrap();
    assert!(
        crate::read_config(&job.path.join("instance.cfg")).unwrap()["totalTimePlayed"]
            .parse::<u64>()
            .unwrap()
            >= 60
    );
    assert_eq!(job.engine.load_library().unwrap().instances[0].play_time, 0);
}

#[test]
fn playtime_records_the_start_and_session_duration() {
    let (_temp, job) = playtime_fixture();
    let path = job.path.join("instance.cfg");
    job.start_playtime(Instant::now() - Duration::from_secs(3))
        .unwrap();
    job.finish_playtime().unwrap();
    let recorded = crate::read_config(&path).unwrap();
    assert!(recorded["lastLaunchTime"].parse::<u64>().unwrap() > 0);
    assert!(recorded["lastTimePlayed"].parse::<u64>().unwrap() >= 3);
    assert_eq!(recorded["totalTimePlayed"], recorded["lastTimePlayed"]);
}

#[test]
#[cfg(unix)]
fn linked_copy_preserves_shared_options_and_rejects_unlisted_paths() {
    let (_temp, job, _) = fixture();
    let base = job.engine.data.join("instances/Source");
    let game = base.join(".minecraft");
    fs::create_dir_all(game.join("config")).unwrap();
    fs::create_dir(game.join("mods")).unwrap();
    fs::write(base.join("instance.cfg"), "InstanceType=OneSix\n").unwrap();
    let options = game.join("options.txt");
    let config = game.join("config/fullscreenfix.properties");
    fs::write(&options, b"fullscreen:true\n").unwrap();
    fs::write(&config, b"startInFullscreen=true\n").unwrap();
    let mut settings = crate::read_config(&job.path.join("instance.cfg")).unwrap();
    settings.insert("linkedInstances".into(), json!(["Source"]).to_string());
    crate::write_config(&job.path.join("instance.cfg"), &settings).unwrap();
    for name in ["options.txt", "config", "mods"] {
        std::os::unix::fs::symlink(game.join(name), job.game.join(name)).unwrap();
    }
    assert_eq!(
        job.engine.game_path(&job.game, "mods").unwrap(),
        game.join("mods")
    );
    let fullscreen = super::process::Preferences::prepare(&job.engine, &job.game, true).unwrap();
    assert_eq!(fs::read(&options).unwrap(), b"fullscreen:true\n");
    assert_eq!(fs::read(&config).unwrap(), b"startInFullscreen=true\n");
    drop(fullscreen);
    let prefs = super::process::Preferences::prepare(&job.engine, &job.game, false).unwrap();
    assert_eq!(fs::read(&options).unwrap(), b"fullscreen:false\n");
    assert_eq!(fs::read(&config).unwrap(), b"startInFullscreen=false\n");
    drop(prefs);
    assert_eq!(fs::read(&options).unwrap(), b"fullscreen:true\n");
    assert_eq!(fs::read(&config).unwrap(), b"startInFullscreen=true\n");
    assert!(job.game.join("options.txt").is_symlink());
    assert!(job.game.join("config").is_symlink());
    fs::remove_file(job.game.join("options.txt")).unwrap();
    std::os::unix::fs::symlink(&config, job.game.join("options.txt")).unwrap();
    assert!(super::process::Preferences::prepare(&job.engine, &job.game, false).is_err());
    assert_eq!(fs::read(&config).unwrap(), b"startInFullscreen=true\n");
}

#[test]
fn environment_memory_uses_snapshot_overrides_and_live_session_allocations() {
    let (_temp, mut job, _) = fixture();
    let environment = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let player = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let fresh = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    let uuid = "1111111111114111811111111111111a";
    let source = job.path.join("instance.cfg");
    let mut config = crate::read_config(&source).unwrap();
    config.insert("uuid".into(), uuid.into());
    config.insert("OverrideMemory".into(), "true".into());
    config.insert("MinMemAlloc".into(), "4096".into());
    config.insert("MaxMemAlloc".into(), "256".into());
    crate::write_config(&source, &config).unwrap();
    let engine = &job.engine;
    let minimum = |id| engine.player_minimum(&job.path, uuid, environment, id);
    assert_eq!(minimum(player).unwrap(), 256);
    let (copy, lock, _) = engine
        .player_snapshot(&job.path, uuid, environment, player, &|| false)
        .unwrap();
    drop(lock);
    config.remove("OverrideMemory");
    crate::write_config(&source, &config).unwrap();
    engine
        .settings_update(Config::from([
            ("MinMemAlloc".into(), "768".into()),
            ("MaxMemAlloc".into(), "2048".into()),
        ]))
        .unwrap();
    assert_eq!(minimum(player).unwrap(), 256);
    assert_eq!(minimum(fresh).unwrap(), 768);

    Arc::get_mut(&mut job.session).unwrap().player = Some(LaunchPlayer {
        environment_id: environment.into(),
        player_id: player.into(),
    });
    let active = &engine.launches.active;
    active
        .lock()
        .unwrap()
        .insert(job.session.id.clone(), job.session.clone());
    let settings = engine.launch_settings(&copy).unwrap();
    engine
        .launches
        .update_memory(&job.session, &settings)
        .unwrap();
    let total = crate::settings::system_memory();
    if total >= 1024 {
        engine.launches.check_memory(total - 256, None).unwrap();
        assert!(engine.launches.check_memory(total - 255, None).is_err());
        assert!(
            engine
                .launches
                .check_memory(total, Some(&job.session))
                .is_ok()
        );
    }
    active.lock().unwrap().clear();
    fs::remove_file(copy.join("instance.cfg")).unwrap();
    assert!(minimum(player).is_err());
    assert!(
        engine
            .check_environment_memory(environment, [(player, "Seed", uuid)].into_iter())
            .is_err()
    );
}

#[test]
fn player_snapshot_uses_available_roots_and_rejects_restored_duplicate_uuids() {
    let (_temp, job, _) = fixture();
    let environment = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let player = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let uuid = "1111111111114111811111111111111a";
    let config = job.path.join("instance.cfg");
    let mut settings = crate::read_config(&config).unwrap();
    settings.insert("uuid".into(), uuid.into());
    crate::write_config(&config, &settings).unwrap();
    job.engine
        .settings_update(Config::from([(
            "AdditionalInstanceDirs".into(),
            r#"["other"]"#.into(),
        )]))
        .unwrap();
    let secondary = job.engine.data.join("other");
    let held = job.engine.home.join("held");
    let duplicate = secondary.join("Duplicate");
    fs::create_dir(&duplicate).unwrap();
    settings.insert("uuid".into(), uuid.to_ascii_uppercase());
    crate::write_config(&duplicate.join("instance.cfg"), &settings).unwrap();
    fs::rename(&secondary, &held).unwrap();
    let snapshot = || {
        job.engine
            .player_snapshot(&job.path, uuid, environment, player, &|| false)
    };
    let (path, lock, id) = snapshot().unwrap();
    assert_ne!(id, uuid);
    drop(lock);
    assert!(!secondary.exists());
    let marker = path.join(".minecraft/player-save");
    fs::write(&marker, "retained").unwrap();
    let (reopened, lock, reopened_id) = snapshot().unwrap();
    assert_eq!(reopened, path);
    assert_eq!(reopened_id, id);
    drop(lock);
    fs::rename(&held, &secondary).unwrap();
    assert_eq!(
        snapshot().unwrap_err(),
        "More than one instance has this ID."
    );
    assert_eq!(fs::read_to_string(&marker).unwrap(), "retained");
    settings.insert("uuid".into(), uuid::Uuid::new_v4().simple().to_string());
    crate::write_config(&duplicate.join("instance.cfg"), &settings).unwrap();
    let (_, lock, restored_id) = snapshot().unwrap();
    assert_eq!(restored_id, id);
    drop(lock);
    crate::write_config(&config, &settings).unwrap();
    assert_eq!(
        snapshot().unwrap_err(),
        "The source instance changed while copying player data."
    );
    assert_eq!(fs::read_to_string(marker).unwrap(), "retained");
}

#[test]
fn new_player_snapshots_get_independent_identities_and_reopen_their_own_saves() {
    let (_temp, job, _) = fixture();
    let environment = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let first = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let second = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    let uuid = "1111111111114111811111111111111a";
    let source = job.path.join("instance.cfg");
    let mut settings = crate::read_config(&source).unwrap();
    for (key, value) in [
        ("uuid", uuid),
        ("linkedInstances", "[\"Seed\"]"),
        ("shortcuts", "[]"),
        ("totalTimePlayed", "321"),
    ] {
        settings.insert(key.into(), value.into());
    }
    crate::write_config(&source, &settings).unwrap();
    let original = fs::read(&source).unwrap();
    let snapshot = |id: &str| {
        job.engine
            .player_snapshot(&job.path, uuid, environment, id, &|| false)
    };
    let (a, lock, a_id) = snapshot(first).unwrap();
    let (b, other, b_id) = snapshot(second).unwrap();
    assert_ne!(a_id, b_id);
    for (path, id) in [(&a, &a_id), (&b, &b_id)] {
        assert_eq!(path.file_name().unwrap(), uuid);
        assert_eq!(id.len(), 32);
        assert!(uuid::Uuid::parse_str(id).is_ok());
        assert_ne!(id, uuid);
        let copy = crate::read_config(&path.join("instance.cfg")).unwrap();
        assert_eq!(copy["uuid"], *id);
        assert_eq!(copy["totalTimePlayed"], "321");
        assert!(!copy.contains_key("shortcuts"));
        assert!(!copy.contains_key("linkedInstances"));
    }
    assert!(snapshot(first).is_err());
    drop((lock, other));
    let save = a.join(".minecraft/player-save");
    fs::write(&save, "retained").unwrap();
    let config = a.join("instance.cfg");
    let mut existing = crate::read_config(&config).unwrap();
    let existing_uuid = "2222222222224222822222222222222b";
    existing.insert("uuid".into(), existing_uuid.into());
    existing.insert("notes".into(), "private to player one".into());
    crate::write_config(&config, &existing).unwrap();
    let before = fs::read(&config).unwrap();
    let (path, lock, id) = snapshot(first).unwrap();
    assert_eq!(path, a);
    assert_eq!(id, existing_uuid);
    let game = GameDirectory::selected(&path, id).unwrap();
    assert_eq!(game.verify(&lock, &path, "changed").unwrap(), existing);
    assert_eq!(fs::read(&config).unwrap(), before);
    assert_eq!(fs::read_to_string(save).unwrap(), "retained");
    assert!(!b.join(".minecraft/player-save").exists());
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn player_snapshot_preserves_a_destination_created_during_the_copy() {
    let (_temp, job, _) = fixture();
    let environment = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let player = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let uuid = "1111111111114111811111111111111a";
    let destination = job
        .engine
        .data
        .join(".environment-players")
        .join(environment)
        .join(player)
        .join(uuid);
    fs::write(
        job.path.join("instance.cfg"),
        format!("InstanceType=OneSix\nuuid={uuid}\n"),
    )
    .unwrap();
    let result = job
        .engine
        .player_snapshot(&job.path, uuid, environment, player, &|| {
            if destination.parent().unwrap().is_dir() && !destination.exists() {
                fs::create_dir(&destination).unwrap();
            }
            false
        });
    assert_eq!(result.unwrap_err(), "Cannot save the player instance.");
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 0);
    assert_eq!(
        fs::read_dir(destination.parent().unwrap()).unwrap().count(),
        1
    );
}

#[test]
fn shutdown_waits_for_player_snapshot_cleanup_before_releasing_the_library() {
    let (_temp, job, _) = fixture();
    let environment = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let player = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let uuid = "1111111111114111811111111111111a";
    fs::write(
        job.path.join("instance.cfg"),
        format!("InstanceType=OneSix\nuuid={uuid}\n"),
    )
    .unwrap();
    let engine = job.engine.clone();
    let source = job.path.clone();
    let parent = engine
        .data
        .join(".environment-players")
        .join(environment)
        .join(player);
    let copy = engine.clone();
    let staged = parent.clone();
    let (ready, copying) = std::sync::mpsc::channel();
    let (resume, paused) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let entered = std::cell::Cell::new(false);
        copy.player_snapshot(&source, uuid, environment, player, &|| {
            if !entered.get() && staged.is_dir() {
                entered.set(true);
                ready.send(()).unwrap();
                paused.recv_timeout(Duration::from_secs(10)).unwrap();
            }
            false
        })
    });
    copying.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);
    let closing = engine.clone();
    let shutdown = std::thread::spawn(move || closing.shutdown());
    let deadline = Instant::now() + Duration::from_secs(5);
    while !engine.stopping() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    std::thread::sleep(Duration::from_millis(50));
    assert!(!shutdown.is_finished());
    resume.send(()).unwrap();
    shutdown.join().unwrap();
    assert_eq!(fs::read_dir(parent).unwrap().count(), 0);
    assert_eq!(worker.join().unwrap().unwrap_err(), "Aborted");
    assert!(job.path.join("instance.cfg").is_file());
}

#[test]
fn canceled_player_snapshot_never_publishes_incomplete_data() {
    let (_temp, job, _) = fixture();
    let environment = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let player = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let uuid = "1111111111114111811111111111111a";
    fs::write(
        job.path.join("instance.cfg"),
        format!("InstanceType=OneSix\nuuid={uuid}\n"),
    )
    .unwrap();
    fs::write(job.game.join("large"), vec![0u8; 256 * 1024]).unwrap();
    let count = std::cell::Cell::new(0);
    let result = job
        .engine
        .player_snapshot(&job.path, uuid, environment, player, &|| {
            count.set(count.get() + 1);
            count.get() > 5
        });
    assert_eq!(result.unwrap_err(), "Aborted");
    let parent = job
        .engine
        .data
        .join(".environment-players")
        .join(environment)
        .join(player);
    assert_eq!(fs::read_dir(parent).unwrap().count(), 0);
    assert!(job.game.join("large").is_file());
}

#[test]
fn authenticated_launch_reloads_settings_without_switching_player_or_destination() {
    let (_temp, mut job, _events) = fixture();
    let path = job.path.join("instance.cfg");
    let original = "name=Seed\nInstanceType=OneSix\nOverrideCommands=true\nPreLoadCommand=old\n";
    fs::write(&path, original).unwrap();
    job.settings = job.engine.launch_settings(&job.path).unwrap();
    assert_eq!(job.settings["PreLoadCommand"], "old");
    let fresh = original.replace(
        "PreLoadCommand=old",
        "PreLoadCommand=\nPreLaunchCommand=fresh",
    );
    fs::write(&path, &fresh).unwrap();
    job.reload_launch_settings().unwrap();
    assert_eq!(job.settings["PreLoadCommand"], "");
    assert_eq!(job.settings["PreLaunchCommand"], "fresh");
    for change in [
        "UseAccountForInstance=true\nInstanceAccountId=sample",
        "JoinServerOnLaunch=true\nJoinServerOnLaunchAddress=example.invalid",
        "Profiler=jprofiler",
    ] {
        fs::write(&path, format!("{fresh}{change}\n")).unwrap();
        assert!(
            job.reload_launch_settings()
                .unwrap_err()
                .contains("launch options changed"),
            "{change}"
        );
    }
    let invalid = format!("{fresh}OverrideJavaArgs=true\nJvmArgs=-version:17\n");
    fs::write(&path, &invalid).unwrap();
    let error = job.execute().unwrap_err();
    assert!(error.starts_with("You tried to pass required Java version"));
    assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
    assert!(!job.game.join("server-resource-packs").exists());
}

#[test]
fn launch_rechecks_persisted_jvm_arguments_before_account_selection() {
    let (_temp, job, events) = fixture();
    let engine = job.engine;
    let path = job.path.join("instance.cfg");
    let global = engine.data.join("sheeplauncher.cfg");
    let mut settings = engine.global().unwrap();
    settings.insert("JvmArgs".into(), "-version:17".into());
    crate::write_config(&global, &settings).unwrap();
    let initial = fs::read(&global).unwrap();
    for (gate, args, expected) in [
        (false, "-Xmx32M", "You tried to pass required Java version"),
        (true, "-Xmx32M", "You tried to manually set a JVM memory"),
        (true, "-Xms128M", "You tried to manually set a JVM memory"),
        (
            true,
            "-XX:PermSize=2M",
            "You tried to manually set a JVM memory",
        ),
        (
            true,
            "-XX:InitialHeapSize=4M",
            "You tried to manually set a JVM memory",
        ),
        (
            true,
            "-XX-MaxHeapSize=4M",
            "You tried to manually set a JVM memory",
        ),
        (
            true,
            "-version:21",
            "You tried to pass required Java version",
        ),
        (true, "-Dtest=valid", "The shortcut account is unavailable"),
    ] {
        let text =
            format!("name=Seed\nInstanceType=OneSix\nOverrideJavaArgs={gate}\nJvmArgs={args}\n");
        fs::write(&path, &text).unwrap();
        let result = engine
            .queue_launch(
                LaunchRequest {
                    profile_id: Some("1111111111114111811111111111111a".into()),
                    ..LaunchRequest::new("jvm-check", "Seed")
                },
                |_, _| {},
            )
            .unwrap()
            .recv_blocking()
            .unwrap();
        let message = result.expect_err("invalid shortcut must be rejected");
        assert!(
            message.starts_with(expected),
            "unexpected failure for {args}: {message}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert_eq!(fs::read(&global).unwrap(), initial);
        assert!(!engine.any_running());
        assert!(events.try_recv().is_err());
    }
}

#[test]
fn queued_cancel_precedes_worker_and_releases_launch_id() {
    let (_temp, job, events) = fixture();
    let params = LaunchRequest::new("queued", "Seed");
    let pause = job.engine.launches.queue_pause.lock().unwrap();
    let result = job.engine.queue_launch(params.clone(), |_, _| {}).unwrap();
    assert!(job.engine.queue_launch(params.clone(), |_, _| {}).is_err());
    assert!(job.engine.any_running());
    job.engine.launch_cancel("queued".to_owned()).unwrap();
    drop(pause);
    assert_eq!(
        result.recv_blocking().unwrap().unwrap(),
        LaunchReceipt::accepted("queued".into())
    );
    let Event::Launch(event) = events.recv_blocking().unwrap() else {
        panic!("Missing terminal event")
    };
    assert_eq!(event.id, "queued");
    assert_eq!(event.state, LaunchState::aborted());
    assert!(!job.engine.any_running());
    let rejected = job
        .engine
        .queue_launch(LaunchRequest::new("queued", "missing"), |_, _| {})
        .unwrap();
    assert!(rejected.recv_blocking().unwrap().is_err());
    assert!(!job.engine.any_running());
    let log = job
        .engine
        .read_log((crate::LogSource::Launcher, "SheepLauncher-0.log".into()))
        .unwrap();
    assert!(
        log.text
            .lines()
            .any(|line| line.ends_with("] [ERROR] Launch rejected"))
    );
    assert_eq!(log.text.matches("[ERROR]").count(), 1);
}

#[test]
fn rejected_automatic_component_change_keeps_the_launch_error_and_profile() {
    let (_temp, mut job, _) = fixture();
    let profile = job.path.join("mmc-pack.json");
    let initial = json!({"formatVersion":1,"components":[
        {"uid":"net.minecraft","version":"1.20.1","important":true},
        {"uid":"org.lwjgl3","version":"3.3.2","dependencyOnly":true},
        {"uid":"qa.alder","version":"1.0"},
        {"uid":"qa.birch","version":"2.0"}
    ]})
    .to_string();
    fs::write(&profile, &initial).unwrap();
    let meta = job.engine.data.join("meta/net.minecraft");
    fs::create_dir_all(&meta).unwrap();
    fs::write(
        meta.join("index.json"),
        json!({"formatVersion":1,"uid":"net.minecraft",
            "versions":[{"version":"1.20.2","type":"release","releaseTime":"2023-10-01T00:00:00Z"}]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        meta.join("1.20.2.json"),
        json!({"formatVersion":1,"uid":"net.minecraft",
            "version":"1.20.2"
        })
        .to_string(),
    )
    .unwrap();
    let patches = job.path.join("patches");
    fs::create_dir_all(&patches).unwrap();
    for (uid, version, requires) in [
        ("qa.alder", "1.0", json!([])),
        (
            "qa.birch",
            "2.0",
            json!([{"uid":"qa.alder","equals":"9.0"}]),
        ),
    ] {
        fs::write(
            patches.join(format!("{uid}.json")),
            json!({
                "uid":uid,"version":version,"requires":requires
            })
            .to_string(),
        )
        .unwrap();
    }
    let config = job.path.join("instance.cfg");
    let settings = "name=Seed\nInstanceType=OneSix\nUseLatestMinecraftVersion=true\nUseLatestMinecraftVersionType=release\n";
    fs::write(&config, settings).unwrap();
    job.account.network_offline = false;
    job.settings = job.engine.launch_settings(&job.path).unwrap();
    assert_eq!(
        job.execute().unwrap_err(),
        "Instance update failed because: qa.birch requires qa.alder 9.0."
    );
    assert_eq!(fs::read_to_string(profile).unwrap(), initial);
    assert!(!job.session.process_started.load(Ordering::Acquire));
}

#[test]
fn missing_offline_metadata_explains_how_to_prepare_the_instance() {
    let (_temp, mut job, _) = fixture();
    job.account.offline = true;
    job.account.network_offline = true;
    let profile = job.path.join("mmc-pack.json");
    let initial = json!({"formatVersion":1,"components":[
        {"uid":"net.minecraft","version":"qa-uninstalled","important":true}
    ]})
    .to_string();
    fs::write(&profile, &initial).unwrap();
    job.settings = job.engine.launch_settings(&job.path).unwrap();
    assert_eq!(
        job.execute().unwrap_err(),
        "Instance update failed because: Minecraft component metadata is missing or invalid. Launch online first, then try offline again."
    );
    assert_eq!(fs::read_to_string(profile).unwrap(), initial);
    assert!(!job.session.process_started.load(Ordering::Acquire));
    assert!(
        !job.engine
            .data
            .join("meta/net.minecraft/qa-uninstalled.json")
            .exists()
    );
}

#[test]
fn imported_implicit_dependency_resolves_from_parent_in_offline_cache() {
    let (_temp, job, _) = fixture();
    let root = job.engine.data.join("meta");
    for (uid, version) in [
        ("org.lwjgl3", "3.3.3"),
        ("qa.shared", "2"),
        ("net.fabricmc.intermediary", "1.21.1"),
        ("org.quiltmc.hashed", "1.21.1"),
        ("net.minecraft", "1.21.1"),
    ] {
        let folder = root.join(uid);
        fs::create_dir_all(&folder).unwrap();
        let mut value = json!({"formatVersion":1,"uid":uid,"version":version,"name":uid});
        if uid == "net.minecraft" {
            value["requires"] = json!([{"uid":"org.lwjgl3","suggests":"3.3.3"},{"uid":"qa.shared","equals":"2"},
                    {"uid":"net.fabricmc.intermediary"},{"uid":"org.quiltmc.hashed"}]);
        }
        let bytes = serde_json::to_vec(&value).unwrap();
        fs::write(folder.join(format!("{version}.json")), &bytes).unwrap();
        fs::write(folder.join("index.json"), json!({"formatVersion":1,"uid":uid,"versions":[{"version":version,"releaseTime":"2024-01-01T00:00:00Z","sha256":hex::encode(sha2::Sha256::digest(&bytes))}]}).to_string()).unwrap();
    }
    let file = job.path.join("mmc-pack.json");
    fs::write(
        &file,
        json!({"formatVersion":1,"components":[
            {"uid":"org.lwjgl3","dependencyOnly":true,"disabled":true},
            {"uid":"qa.shared","dependencyOnly":true},
            {"uid":"net.minecraft","version":"1.21.1","important":true,"disabled":true}
        ]})
        .to_string(),
    )
    .unwrap();
    let profile = job.engine.profile(&job.path, true).unwrap();
    assert_eq!(profile.components.len(), 5);
    for uid in ["net.fabricmc.intermediary", "org.quiltmc.hashed"] {
        let mapping = profile.components.iter().find(|v| v["uid"] == uid).unwrap();
        assert_eq!(mapping["version"], "1.21.1");
    }
    assert_eq!(profile.components[0]["version"], "3.3.3");
    assert_eq!(profile.components[1]["version"], "2");
    assert_eq!(profile.minecraft["version"], "1.21.1");
    let saved = fs::read_to_string(&file).unwrap();
    let doc: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(doc["components"][0]["cachedVersion"], "3.3.3");
    assert_eq!(doc["components"][1]["cachedVersion"], "2");
    let _ = job.engine.profile(&job.path, true).unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), saved);
}

#[test]
fn download_labels_exclude_userinfo_query_and_fragment() {
    assert_eq!(
        prepare::display_url(
            "https://example:synthetic@files.invalid/item.jar?test=fixture#fragment"
        ),
        "https://files.invalid/item.jar"
    );
    for raw in [
        "file:///local/example",
        "data:text/plain,synthetic",
        "invalid",
    ] {
        assert!(prepare::display_url(raw).is_empty());
    }
}

#[test]
fn launch_waits_for_a_library_probe_but_rejects_an_occupied_directory() {
    use std::sync::mpsc;
    let (_temp, job, _) = fixture();
    let engine = job.engine.clone();
    let source = job.path.clone();
    drop(job);
    let original = fs::read(source.join("instance.cfg")).unwrap();
    let probing = engine.library.lock_probe.lock().unwrap();
    let temporary = Engine::lock_instance_directory(&source).unwrap();
    std::thread::scope(|scope| {
        let (ready, started) = mpsc::channel();
        let (done, result) = mpsc::channel();
        let engine = &engine;
        let source = &source;
        scope.spawn(move || {
            ready.send(()).unwrap();
            done.send(engine.lock_launch_source("Seed", source, ""))
                .unwrap();
        });
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(
            result.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        drop(temporary);
        drop(probing);
        let acquired = result
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert!(engine.instance_locked(source));
        drop(acquired);
    });

    let external = File::open(&source).unwrap();
    external.try_lock().unwrap();
    assert!(engine.instance_locked(&source));
    assert!(
        engine
            .lock_launch_source("Seed", &source, "")
            .unwrap_err()
            .contains("in use")
    );
    drop(external);
    assert!(!engine.instance_locked(&source));
    assert!(engine.lock_launch_source("Seed", &source, "").is_ok());
    assert_eq!(fs::read(source.join("instance.cfg")).unwrap(), original);
}

#[test]
fn shutdown_waits_for_cancelled_downloads_to_release_the_instance() {
    let (_temp, job, _) = fixture();
    let engine = job.engine.clone();
    let active = Arc::new(Download {
        cancel: AtomicBool::new(false),
        message: Mutex::default(),
    });
    engine
        .launches
        .downloads
        .lock()
        .unwrap()
        .insert("Seed".into(), active.clone());
    std::thread::scope(|scope| {
        let shutdown = scope.spawn(|| engine.shutdown());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !active.cancel.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(60));
        let returned_early = shutdown.is_finished();
        let busy = engine.lock_instance("Seed").is_err();
        drop(job);
        engine.launches.downloads.lock().unwrap().remove("Seed");
        shutdown.join().unwrap();
        assert!(active.cancel.load(Ordering::Acquire));
        assert!(busy && !returned_early);
        assert!(engine.lock_instance("Seed").is_ok());
    });
}

#[test]
fn version_download_cancels_before_worker_starts_and_does_not_cancel_retries() {
    let (_temp, job, _) = fixture();
    let engine = job.engine.clone();
    drop(job);
    let pause = engine.launches.queue_pause.lock().unwrap();
    let (first, result) = engine.queue_version_download("Seed").unwrap();
    assert!(engine.busy());
    assert!(engine.queue_version_download("Seed").is_err());
    assert!(!first.message().is_empty());
    first.cancel();
    drop(pause);
    assert_eq!(
        result.recv_blocking().unwrap(),
        Ok(VersionDownloadOutcome::Cancelled)
    );
    assert!(!engine.downloading_versions());
    assert!(engine.lock_instance("Seed").is_ok());

    let pause = engine.launches.queue_pause.lock().unwrap();
    let (_next, result) = engine.queue_version_download("Seed").unwrap();
    first.cancel();
    drop(pause);
    assert!(
        result
            .recv_blocking()
            .unwrap()
            .unwrap_err()
            .contains("Microsoft account")
    );
    assert!(!engine.busy());
    engine.shutdown();
    assert!(engine.queue_version_download("Seed").is_err());
}

#[test]
fn loader_profiles_preserve_entry_points_jvm_arguments_and_classpath_order() {
    let (_temp, mut job, _) = fixture();
    job.settings.insert("name".into(), "Wool Pack".into());
    job.settings.insert(
        "JvmArgs".into(),
        r#"-Dtitle="A \"quoted\" name" -Dpath='C:\Wool Pack\mods'"#.into(),
    );
    #[cfg(unix)]
    let wrapper = PathBuf::from("/usr/bin/false");
    #[cfg(windows)]
    let wrapper = std::env::current_exe().unwrap();
    job.settings.insert(
        "WrapperCommand".into(),
        format!(r#""{}" "$INST_NAME""#, wrapper.display()),
    );
    let libraries = crate::runtime::java::argument_path(&job.engine.data).join("libraries");
    let helpers = crate::runtime::java::argument_path(&job.path).join("Launcher helpers");
    for (version, java_version, loader, entry, loader_jar) in [
        (
            "1.12.2",
            "1.8.0_402",
            json!({
                "uid": "net.minecraftforge", "version": "14.23.5.2860",
                "mainClass": "net.minecraft.launchwrapper.Launch",
                "+libraries": [{"name": "net.minecraft:launchwrapper:1.12"}],
                "+tweakers": ["net.minecraftforge.fml.common.launcher.FMLTweaker"]
            }),
            "net.minecraft.launchwrapper.Launch",
            "net/minecraft/launchwrapper/1.12/launchwrapper-1.12.jar",
        ),
        (
            "1.20.1",
            "17.0.10",
            json!({
                "uid": "net.fabricmc.fabric-loader", "version": "0.15.11",
                "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
                "+libraries": [{"name": "net.fabricmc:fabric-loader:0.15.11"}]
            }),
            "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "net/fabricmc/fabric-loader/0.15.11/fabric-loader-0.15.11.jar",
        ),
        (
            "1.21.1",
            "21.0.3",
            json!({
                "uid": "net.neoforged", "version": "21.1.1",
                "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
                "+libraries": [{"name": "cpw.mods:bootstraplauncher:2.0.2"}],
                "+jvmArgs": ["-DlibraryDirectory=${library_directory}",
                    "-DmodulePath=${library_directory}/a.jar${classpath_separator}${library_directory}/b.jar"]
            }),
            "cpw.mods.bootstraplauncher.BootstrapLauncher",
            "cpw/mods/bootstraplauncher/2.0.2/bootstraplauncher-2.0.2.jar",
        ),
    ] {
        let java = crate::runtime::Java {
            path: job.path.join("Java Home/bin/java"),
            version: java_version.into(),
            arch: "aarch64".into(),
            vendor: "Fixture".into(),
            runtime_home: None,
            warnings: String::new(),
        };
        let minecraft = json!({
            "uid": "net.minecraft", "version": version, "type": "release",
            "mainClass": "net.minecraft.client.main.Main",
            "minecraftArguments": "--version ${version_name} --gameDir ${game_directory}",
            "downloads": {"client": {"url": "https://example.invalid/client"}},
            "libraries": [
                {"name": "org.example:common:1"},
                {"name": "org.lwjgl:lwjgl:3.3.3", "natives": {
                    "osx-arm64": "natives-macos-arm64", "linux-arm64": "natives-linux-arm64", "windows-arm64": "natives-windows-arm64"
                }}
            ],
            "+traits": ["FirstThreadOnMacOS"]
        });
        let profile = crate::metadata::Profile {
            components: vec![minecraft.clone(), loader],
            minecraft,
            majors: vec![java.major()],
            java_name: String::new(),
        };
        let artifacts =
            super::prepare::Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
        assert_eq!(artifacts.natives.len(), 1);
        let script = job.launch_script(&profile, &artifacts).unwrap();
        assert!(script.starts_with(&format!("mainClass {entry}\n")));
        assert!(script.ends_with("launcher standard\n"));
        assert!(script.contains(&format!(
            "param --version\nparam {version}\nparam --gameDir\nparam {}\n",
            crate::runtime::java::argument_path(&job.game).display()
        )));
        assert_eq!(
            script.contains(
                "param --tweakClass\nparam net.minecraftforge.fml.common.launcher.FMLTweaker\n"
            ),
            java.major() == 8
        );
        let args = job.java_args(&profile, &java, &artifacts);
        assert_eq!(
            args[..2],
            [r#"-Dtitle=A "quoted" name"#, r#"-Dpath=C:\Wool Pack\mods"#]
        );
        if java.major() == 21 {
            assert_eq!(
                args[2],
                format!("-DlibraryDirectory={}", libraries.display())
            );
            assert_eq!(
                args[3],
                format!(
                    "-DmodulePath={0}/a.jar{1}{0}/b.jar",
                    libraries.display(),
                    if cfg!(windows) { ";" } else { ":" }
                )
            );
        }
        assert_eq!(
            args.contains(&"-XstartOnFirstThread".into()),
            cfg!(target_os = "macos")
        );
        assert_eq!(
            args.iter()
                .filter(|arg| arg.as_str() == "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump")
                .count(),
            usize::from(cfg!(windows))
        );
        let command = job
            .game_command_with_jars(&java, &artifacts, &args, |name| Ok(helpers.join(name)))
            .unwrap();
        assert_eq!(command.get_program(), wrapper.as_os_str());
        assert_eq!(command.get_current_dir(), Some(job.game.as_ref()));
        let argv: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_str().unwrap())
            .collect();
        assert_eq!(
            argv[..2],
            [
                "Wool Pack",
                crate::runtime::java::argument_path(&java.path)
                    .to_str()
                    .unwrap()
            ]
        );
        assert_eq!(argv[2..2 + args.len()], args);
        let tail = &argv[2 + args.len()..];
        assert_eq!(tail.len(), 4);
        assert_eq!(
            tail[0],
            format!(
                "-Djava.library.path={}",
                crate::runtime::java::argument_path(&job.path)
                    .join("natives")
                    .display()
            )
        );
        assert_eq!(tail[1], "-cp");
        assert_eq!(
            std::env::split_paths(tail[2]).collect::<Vec<_>>(),
            [
                helpers.join("NewLaunch.jar"),
                libraries.join("org/example/common/1/common-1.jar"),
                libraries.join(loader_jar),
                libraries.join(format!(
                    "com/mojang/minecraft/{version}/minecraft-{version}-client.jar"
                ))
            ]
        );
        assert_eq!(tail[3], "org.prismlauncher.EntryPoint");
    }
}

#[test]
fn legacy_launch_and_service_fixes_select_helpers_independently_of_java_modules() {
    let (_temp, mut job, _) = fixture();
    job.settings.insert("LaunchMaximized".into(), "true".into());
    for (trait_name, version, fixes, legacy) in [
        ("alphaLaunch", "1.8.0_402", false, true),
        ("legacyLaunch", "1.8.0_402", true, true),
        ("legacyServices", "1.8.0_402", true, false),
        ("legacyServices", "17.0.10", true, false),
        ("legacyServices", "17.0.10", false, false),
    ] {
        job.settings.insert("OnlineFixes".into(), fixes.to_string());
        let java = crate::runtime::Java {
            path: PathBuf::from("/bin/false"),
            version: version.into(),
            arch: "amd64".into(),
            vendor: "Fixture".into(),
            runtime_home: None,
            warnings: String::new(),
        };
        let minecraft = json!({
            "uid": "net.minecraft", "version": "1.5.2",
            "mainClass": "net.minecraft.client.Minecraft",
            "appletClass": "net.minecraft.client.MinecraftApplet",
            "mainJar": {"name": "qa:client:1", "MMC-hint": "local"},
            "+traits": [trait_name, "legacyServices"]
        });
        let profile = crate::metadata::Profile {
            components: vec![minecraft.clone()],
            minecraft,
            majors: vec![java.major()],
            java_name: String::new(),
        };
        let artifacts =
            super::prepare::Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
        let script = job.launch_script(&profile, &artifacts).unwrap();
        assert!(script.starts_with("mainClass net.minecraft.client.Minecraft\nappletClass net.minecraft.client.MinecraftApplet\n"));
        assert_eq!(script.ends_with("launcher legacy\n"), legacy);
        assert_eq!(script.contains("windowParams maximized\n"), legacy);
        assert_eq!(script.contains("onlineFixes true\n"), fixes);
        let args = job.java_args(&profile, &java, &artifacts);
        assert_eq!(
            args.ends_with(&[
                "--add-opens".into(),
                "java.base/java.net=ALL-UNNAMED".into()
            ]),
            fixes && java.major() >= 9
        );
        let command = job
            .game_command_with_jars(&java, &artifacts, &args, |name| Ok(job.path.join(name)))
            .unwrap();
        let classpath = command.get_args().nth(args.len() + 2).unwrap();
        let mut expected = vec![job.path.join("NewLaunch.jar"), artifacts.main_jar];
        if legacy || fixes {
            expected.insert(0, job.path.join("NewLaunchLegacy.jar"));
        }
        assert_eq!(
            std::env::split_paths(classpath).collect::<Vec<_>>(),
            expected
                .iter()
                .map(|path| crate::runtime::java::argument_path(path))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn launch_script_keeps_legacy_session_and_user_type_distinctions() {
    let (_temp, mut job, _events) = fixture();
    let java = crate::runtime::Java {
        path: PathBuf::from("/bin/false"),
        version: "17.0.1".into(),
        arch: "aarch64".into(),
        vendor: "Fixture".into(),
        runtime_home: None,
        warnings: String::new(),
    };
    let minecraft = json!({
        "uid":"net.minecraft",
        "version":"1.20.1",
        "name":"Minecraft",
        "mainClass":"example.Main",
        "minecraftArguments":"--type ${user_type} --session ${auth_session} --accessToken ${auth_access_token} --username ${auth_player_name} --uuid ${auth_uuid}",
        "mainJar":{"name":"qa:fixture:1","MMC-hint":"local","MMC-filename":"fixture.jar"},
        "+traits":["legacyLaunch"]
    });
    let profile = crate::metadata::Profile {
        minecraft: minecraft.clone(),
        components: vec![minecraft],
        majors: vec![17],
        java_name: String::new(),
    };
    let artifacts =
        super::prepare::Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
    let id = job.account.id.clone();
    let online = job.launch_script(&profile, &artifacts).unwrap();
    assert!(online.contains("param --type\nparam msa\n"));
    assert!(online.contains(&format!("sessionId token:fixture-game-token:{id}\n")));
    job.account.offline = true;
    job.account.access_token = "0".into();
    job.account.client_id.clear();
    job.account.xuid.clear();
    job.account.user_type = "offline";
    for cached in [false, true] {
        job.account.network_offline = cached;
        let named = job.launch_script(&profile, &artifacts).unwrap();
        assert!(named.contains("param --type\nparam offline\n"));
        assert!(named.contains(&format!("sessionId token:0:{id}\n")));
        assert!(!named.contains("fixture-game-token"));
    }
    job.params.mode = LaunchMode::Offline("Temporary".into());
    job.account.name = "Temporary".into();
    for kind in ["msa", "offline"] {
        job.account.user_type = kind;
        let explicit = job.launch_script(&profile, &artifacts).unwrap();
        assert!(explicit.contains(&format!("param --type\nparam {kind}\n")));
        assert!(
            explicit.contains("sessionId -\n")
                && explicit.contains("param --accessToken\nparam 0\n")
        );
        assert!(explicit.contains(&format!("param --uuid\nparam {id}\n")));
        assert!(!explicit.contains("fixture-game-token"));
    }
    job.params.mode = LaunchMode::Demo("Demo".into());
    job.account.user_type = "";
    job.account.offline = false;
    job.account.network_offline = false;
    let demo = job.launch_script(&profile, &artifacts).unwrap();
    assert!(demo.contains("param --type\nparam \n"));
    assert!(demo.contains("sessionId -\n") && demo.contains("param --demo\n"));
    assert!(!demo.contains("fixture-game-token"));
}

impl Engine {
    pub(crate) fn with_test_launch(&self, account: &str, check: impl FnOnce(&AtomicBool)) {
        let (_root, mut job, _events) = fixture();
        let session = Arc::get_mut(&mut job.session).unwrap();
        session.account = account.to_owned();
        session.authenticated.store(false, Ordering::Release);
        let active = &self.launches.active;
        active
            .lock()
            .unwrap()
            .insert(job.session.id.clone(), job.session.clone());
        check(&job.session.authenticated);
        active.lock().unwrap().remove(&job.session.id);
    }
}

#[test]
fn an_explicit_offline_name_does_not_claim_the_saved_account() {
    let (_temp, mut offline, _) = fixture();
    let engine = &offline.engine;
    let id = offline.session.account.to_uppercase();
    Arc::get_mut(&mut offline.session)
        .unwrap()
        .temporary_offline = true;
    let active = &engine.launches.active;
    active
        .lock()
        .unwrap()
        .insert("temporary".into(), offline.session.clone());
    assert!(!engine.account_in_use(&id));
    assert!(!engine.account_game_in_use(&id));
    let (_other, normal, _) = fixture();
    normal.session.authenticated.store(false, Ordering::Release);
    active
        .lock()
        .unwrap()
        .insert("normal".into(), normal.session.clone());
    assert!(engine.account_in_use(&id));
    assert!(!engine.account_game_in_use(&id));
    normal.session.authenticated.store(true, Ordering::Release);
    assert!(engine.account_game_in_use(&id));
    assert!(!engine.account_in_use("different"));
    active.lock().unwrap().remove("normal");
    assert!(!engine.account_in_use(&id));
    assert!(!engine.account_game_in_use(&id));
    active.lock().unwrap().clear();
}

#[test]
fn console_output_is_censored_in_order_without_queueing_every_line() {
    let (_temp, mut job, events) = fixture();
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let written = count.clone();
    Arc::get_mut(&mut job.session).unwrap().console = Some(LaunchConsole {
        write: Box::new(move |line, level| {
            let index = written.fetch_add(1, Ordering::Relaxed);
            match index {
                0 => assert_eq!((line, level), ("[Launcher] Preparing", LogLevel::Launcher)),
                1 => assert_eq!((line, level), ("Starting <ACCESS TOKEN>", LogLevel::Info)),
                2..=10001 => assert_eq!((line, level), ("detail", LogLevel::Trace)),
                10002 => assert_eq!((line, level), ("[Launcher] Done", LogLevel::Launcher)),
                _ => panic!("Unexpected console output"),
            }
        }),
        status: Mutex::default(),
    });
    job.progress("Preparing", 0, 2);
    job.log("INFO", &format!("Starting {}", job.account.access_token));
    job.progress("Preparing", 1, 2);
    for _ in 0..10_000 {
        job.log("TRACE", "detail");
    }
    job.progress("Done", 2, 2);
    assert_eq!(count.load(Ordering::Relaxed), 10003);
    assert_eq!(events.len(), 3);
    for value in [0, 1, 2] {
        let Event::Launch(event) = events.try_recv().unwrap() else {
            panic!("Missing progress")
        };
        let LaunchState::Progress(progress) = event.state else {
            panic!("Queued a console line")
        };
        assert_eq!(progress.status.current, Some(value));
    }
}

#[test]
fn memory_pressure_confirms_only_for_enabled_warnings_and_rejects_unrelated_responses() {
    for (level, choice, phrase) in [
        (2, LaunchChoice::Cancel, "increased memory pressure"),
        (4, LaunchChoice::Continue, "critical memory pressure"),
    ] {
        let (_temp, mut job, events) = fixture();
        job.settings.insert("LowMemWarning".into(), "true".into());
        let engine = job.engine.clone();
        let launch_id = job.session.id.clone();
        engine
            .launches
            .active
            .lock()
            .unwrap()
            .insert(launch_id.clone(), job.session.clone());
        let task = std::thread::spawn(move || {
            let result = job.memory_pressure(level);
            (result, job.failure_level, job.cancelled())
        });
        let Event::Launch(event) = events.recv_blocking().unwrap() else {
            panic!("Expected a memory pressure prompt");
        };
        let LaunchState::MemoryPressure { prompt_id, message } = event.state else {
            panic!("Expected a memory pressure prompt");
        };
        assert!(message.contains(phrase));
        assert_eq!(event.id, launch_id);
        let respond = |id: &str, choice| {
            engine.launch_respond(LaunchResponse {
                launch_id: launch_id.clone(),
                prompt_id: id.to_owned(),
                choice,
            })
        };
        assert!(respond("stale", LaunchChoice::Cancel).is_err());
        assert!(respond(&prompt_id, LaunchChoice::ContinueWithoutProfiler).is_err());
        respond(&prompt_id, choice).unwrap();
        assert!(respond(&prompt_id, choice).is_err());
        let (result, severity, stopped) = task.join().unwrap();
        assert!(!stopped);
        let warning = "The system is under high memory pressure";
        if choice == LaunchChoice::Cancel {
            assert_eq!(result.unwrap_err(), warning);
            assert_eq!(severity, LogLevel::Fatal);
        } else {
            result.unwrap();
            let Event::Launch(event) = events.try_recv().unwrap() else {
                panic!()
            };
            assert_eq!(
                event.state,
                LaunchState::Log {
                    level: LogLevel::Warning,
                    message: warning.into()
                }
            );
        }
        assert!(events.try_recv().is_err());
    }
}

#[test]
fn normal_and_suppressed_pressure_do_not_block_startup() {
    let (_temp, mut job, events) = fixture();
    job.settings.insert("LowMemWarning".into(), "true".into());
    for level in [0, 1, 3] {
        job.memory_pressure(level).unwrap();
    }
    assert!(events.is_empty());
    job.settings.insert("LowMemWarning".into(), "false".into());
    for level in [2, 4] {
        job.memory_pressure(level).unwrap();
        let Event::Launch(event) = events.try_recv().unwrap() else {
            panic!()
        };
        assert!(matches!(
            event.state,
            LaunchState::Log {
                level: LogLevel::Warning,
                ..
            }
        ));
    }
    assert!(events.is_empty());
    assert!(!job.cancelled());
}

#[test]
fn cancellation_stops_pending_prompts_but_disabling_only_applies_to_profilers() {
    for kind in [PromptKind::Download, PromptKind::Profiler] {
        let (_temp, job, _) = fixture();
        let engine = &job.engine;
        engine
            .launches
            .active
            .lock()
            .unwrap()
            .insert(job.session.id.clone(), job.session.clone());
        let respond = |choice| {
            engine.launch_respond(LaunchResponse {
                launch_id: job.session.id.clone(),
                prompt_id: "pending".into(),
                choice,
            })
        };
        let install = || {
            let (sender, receiver) = mpsc::channel();
            *job.session.prompt.lock().unwrap() = Some(Prompt {
                id: "pending".into(),
                kind,
                response: sender,
            });
            receiver
        };
        let mut receiver = install();
        let choice = LaunchChoice::ContinueWithoutProfiler;
        if kind == PromptKind::Profiler {
            respond(choice).unwrap();
            assert_eq!(receiver.try_recv().unwrap(), choice);
            receiver = install();
        } else {
            assert!(respond(choice).is_err());
        }
        assert!(!job.cancelled());
        respond(LaunchChoice::Cancel).unwrap();
        assert!(job.cancelled());
        assert_eq!(receiver.try_recv().unwrap(), LaunchChoice::Cancel);
    }
}

use std::{
    future::Future,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    os::unix::fs::PermissionsExt,
    pin::pin,
    task::{Context, Poll, Wake, Waker},
    thread,
    time::{Duration, Instant},
};

use super::*;
use sheep_engine::content::{
    ContentFolder::Mods, FileEdit, RelatedChoice, ResourceAction, ResourceEdit, ResourceResult,
};
use sheep_engine::{
    CreateRequest, CreateSource, CreationOutcome, CreationSettings, GroupChange, LaunchMode,
    LaunchPlayer, LaunchReceipt, LaunchRequest, LoginRequest, ProfileName, RefreshRequest,
    SignInMethod,
};

mod archive;

const TIMEOUT: Duration = Duration::from_secs(10);

fn complete<F: Future>(future: F) -> F::Output {
    struct Notify(thread::Thread);
    impl Wake for Notify {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Notify(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
            return result;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for the launcher");
        thread::park_timeout(remaining);
    }
}

fn request<T: Send + 'static, I: Send + 'static>(
    backend: &Backend,
    action: sheep_engine::Operation<T, I>,
    params: I,
) -> T {
    complete(backend.run(action, params))
        .unwrap_or_else(|error| panic!("Launcher operation failed: {error}"))
}

fn next_launch(events: &Receiver<Event>) -> LaunchEvent {
    complete(async {
        while let Ok(event) = events.recv().await {
            if let Event::Launch(value) = event {
                return value;
            }
        }
        panic!("Launcher stopped before sending a launch event");
    })
}

fn instance<'a>(library: &'a Library, id: &str) -> &'a sheep_engine::Instance {
    library
        .instances
        .iter()
        .find(|record| record.id == id)
        .unwrap()
}

#[cfg(feature = "qa-fixtures")]
#[test]
#[ignore = "Run next to a packaged launcher in workspace.package_relocation"]
fn relocated_launcher_checks_java() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().canonicalize().unwrap();
    let (engine, _events) = Backend::open(home.join("data"), home).unwrap();
    let java = PathBuf::from(env::var_os("JAVA_HOME").unwrap()).join("bin/java");
    assert!(java.is_absolute() && java.is_file());
    request(
        &engine,
        Backend::settings_java_test,
        sheep_engine::JavaTest {
            path: java.to_str().unwrap().to_owned(),
            min_memory: 16,
            max_memory: 128,
            args: String::new(),
        },
    );
    engine.shutdown();
}

#[test]
fn launcher_manages_a_local_library_and_shuts_down() {
    let fixture = tempfile::Builder::new()
        .prefix("sheep-rust-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
        .unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let home = root.join("home");
    let data = root.join("data");
    fs::create_dir(&home).unwrap();

    let source = data.join("instances/Seed");
    let game = Path::new(".minecraft");
    let marker = game.join("synthetic.txt");
    fs::create_dir_all(source.join(game)).unwrap();
    fs::write(source.join(&marker), "source data").unwrap();
    fs::write(
        source.join("instance.cfg"),
        "InstanceType=OneSix\nname=Seed\niconKey=grass\nlastLaunchTime=1700000000123\n\
         totalTimePlayed=420\nOverrideConsole=true\nShowConsole=true\n",
    )
    .unwrap();
    fs::write(
        source.join("mmc-pack.json"),
        json!({"formatVersion": 1, "components": [
            {"uid": "net.minecraft", "version": "1.21.1", "important": true}
        ]})
        .to_string(),
    )
    .unwrap();

    let meta = data.join("meta/net.minecraft");
    fs::create_dir_all(&meta).unwrap();
    fs::write(
        meta.join("index.json"),
        json!({"formatVersion": 1, "uid": "net.minecraft", "name": "Minecraft", "versions": [
            {"version": "1.21.1", "type": "release", "recommended": true, "releaseTime": "2024-08-08T00:00:00Z"}
        ]})
        .to_string(),
    )
    .unwrap();
    fs::write(
        data.join("sheeplauncher.cfg"),
        "MetaURLOverride=http://127.0.0.1:1\n",
    )
    .unwrap();

    let (backend, events) = fixture_backend(&root);
    assert!(!data.join(".sheep.lock").exists());
    let empty = complete(Accounts::load(&backend)).unwrap();
    assert!(empty.accounts.is_empty() && empty.active_id.is_empty() && empty.login.is_none());
    if !empty.configured {
        assert!(
            complete(backend.run(
                Backend::accounts_login,
                LoginRequest {
                    login_id: "disabled".into(),
                    account_id: None,
                    method: SignInMethod::Device,
                }
            ))
            .is_err()
        );
    }
    assert!(!data.join("accounts.json").exists());
    verify_icon_replacement(&backend, &root);

    let library = complete(backend.instances()).unwrap();
    assert!(library.groups.is_empty());
    assert_eq!(library.instances.len(), 1);
    let original = instance(&library, "Seed");
    assert_eq!(original.name, "Seed");
    assert_eq!(original.path, source);
    assert_eq!(original.icon_key, "grass");
    assert_eq!(original.version.as_deref(), Some("1.21.1"));
    assert_eq!(original.last_launch, 1700000000123);
    assert_eq!(original.play_time, 420);
    assert_eq!((original.min_mib, original.max_mib), (None, None));
    assert!(original.console.unwrap()[0] && !original.locked);

    for (name, group, expected) in [
        ("Alpha", "", 0),
        ("seed", "", 1),
        ("Zulu", "", 1),
        ("Zulu", "Other", 0),
    ] {
        let placement = request(
            &backend,
            Backend::instances_creation_position,
            (name.into(), group.into()),
        );
        assert_eq!(placement, expected);
    }
    assert_eq!(complete(backend.instances()).unwrap().instances.len(), 1);

    let catalog = complete(backend.versions(false)).unwrap();
    let versions = catalog.versions;
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].version, "1.21.1");
    assert_eq!(versions[0].kind, "release");
    assert!(versions[0].recommended);
    assert_eq!(versions[0].release_time, "2024-08-08T00:00:00Z");

    request(
        &backend.for_editor(original),
        Backend::instances_memory,
        Some(sheep_engine::MemoryLimits {
            minimum_mib: Some(256),
            maximum_mib: 2048,
        }),
    );
    let library = complete(backend.instances()).unwrap();
    let original = instance(&library, "Seed");
    assert_eq!(
        (original.min_mib, original.max_mib),
        (Some(256), Some(2048))
    );
    request(
        &backend.for_editor(original),
        Backend::instances_memory,
        None,
    );

    for change in [
        GroupChange::Create("Before".into()),
        GroupChange::Assign {
            instance: "Seed".into(),
            group: "Before".into(),
        },
    ] {
        assert_eq!(
            request(&backend, Backend::edit_group, change.clone()),
            change
        );
    }
    let duplicate = request(
        &backend.for_editor(original),
        Backend::instances_copy,
        sheep_engine::CopyRequest {
            name: "Duplicate".into(),
            excluded: [sheep_engine::CopyPart::Playtime].into(),
            ..Default::default()
        },
    );
    let copy_id = duplicate.as_str();
    assert_ne!(copy_id, "Seed");
    let rename = GroupChange::Rename {
        from: "Before".into(),
        to: "After".into(),
    };
    assert_eq!(
        request(&backend, Backend::edit_group, rename.clone()),
        rename
    );

    let library = complete(backend.instances()).unwrap();
    assert_eq!(library.groups, ["After"]);
    assert_eq!(library.instances.len(), 2);
    let original = instance(&library, "Seed");
    let copy = instance(&library, copy_id);
    assert_eq!((original.min_mib, original.max_mib), (None, None));
    assert_eq!(original.group.as_deref(), Some("After"));
    assert_eq!(copy.group.as_deref(), Some("After"));
    assert_eq!(copy.name, "Duplicate");
    assert_eq!(copy.version, original.version);
    assert_eq!((copy.last_launch, copy.play_time), (0, 0));
    assert_eq!(copy.path, data.join("instances").join(copy_id));
    assert_eq!(
        fs::read_to_string(copy.path.join(&marker)).unwrap(),
        "source data"
    );
    fs::write(copy.path.join(&marker), "copy only").unwrap();
    assert_eq!(
        fs::read_to_string(source.join(&marker)).unwrap(),
        "source data"
    );

    verify_editor(&backend, &source);
    verify_local_mod_import(&backend, &source, &root.join("Downloads"));
    backend.shutdown();
    assert!(events.is_closed());
    assert!(complete(backend.instances()).is_err());
    assert!(!data.join("accounts.json").exists());
}

fn verify_icon_replacement(backend: &Backend, root: &Path) {
    let original = root.join("sample.png");
    let replacement = root.join("replacement.png");
    let red = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
    let blue = image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 255, 255]));
    red.save(&original).unwrap();
    blue.save(&replacement).unwrap();
    let catalog = request(
        backend,
        Backend::instances_icons_import,
        vec![original.clone()],
    );
    let installed = root.join("data/icons/sample.png");
    assert_eq!(catalog.first_imported.as_deref(), Some("sample"));
    assert_eq!(image::open(&installed).unwrap().into_rgba8(), red);

    let replace = |path: &Path| {
        complete(backend.run(
            Backend::instances_icons_replace,
            (catalog.icons[0].clone(), path.to_owned()),
        ))
    };
    assert!(replace(&root.join("missing.png")).is_err());
    assert_eq!(image::open(&installed).unwrap().into_rgba8(), red);
    let mut builtin = catalog.icons[0].clone();
    builtin.key = "grass".into();
    assert!(
        complete(backend.run(
            Backend::instances_icons_replace,
            (builtin, replacement.clone())
        ))
        .is_err()
    );
    let updated = replace(&replacement).unwrap();
    assert_eq!(updated.icons[0].path, catalog.icons[0].path);
    assert_ne!(updated.icons[0], catalog.icons[0]);
    assert!(replace(&original).is_err());
    assert_eq!(image::open(&installed).unwrap().into_rgba8(), blue);
    assert_eq!(image::open(&original).unwrap().into_rgba8(), red);
}

fn verify_local_mod_import(backend: &Backend, source: &Path, downloads: &Path) {
    fs::create_dir(downloads).unwrap();
    let selected = downloads.join("selected.jar");
    fs::write(&selected, "selected").unwrap();
    fs::write(downloads.join("unrelated.jar"), "unrelated").unwrap();
    request(
        backend,
        Backend::settings_update,
        sheep_engine::Config::from([
            (
                "DownloadsDir".into(),
                downloads.to_string_lossy().into_owned(),
            ),
            ("MoveModsFromDownloadsDir".into(), "true".into()),
            ("DownloadsDirWatchRecursive".into(), "true".into()),
        ]),
    );
    let editor = backend.for_editor(instance(&complete(backend.instances()).unwrap(), "Seed"));
    let listed = request(&editor, Backend::list_content, Mods);
    let mods = source.join(".minecraft/mods");
    assert_eq!(listed.directory, mods);
    assert!(
        listed
            .items
            .iter()
            .all(|item| item.id != "selected.jar" && item.id != "unrelated.jar")
    );
    request(
        &editor,
        Backend::edit_files,
        (Mods, FileEdit::Add(vec![selected.clone()])),
    );
    assert_eq!(fs::read_to_string(&selected).unwrap(), "selected");
    assert_eq!(
        fs::read_to_string(mods.join("selected.jar")).unwrap(),
        "selected"
    );
    assert!(!mods.join("unrelated.jar").exists());

    for (name, depends) in [("parent", json!({"child":"*"})), ("child", json!({}))] {
        let file = fs::File::create(mods.join(format!("{name}.jar"))).unwrap();
        let mut archive = zip::ZipWriter::new(file);
        archive
            .start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        serde_json::to_writer(
            &mut archive,
            &json!({"schemaVersion":1,"id":name,"name":name,"version":"1.0.0","depends":depends}),
        )
        .unwrap();
        archive.finish().unwrap();
    }
    let mut change = ResourceEdit {
        files: vec![
            request(&editor, Backend::list_content, Mods)
                .items
                .iter()
                .find(|r| r.id == "child.jar")
                .unwrap()
                .file_selection(),
        ],
        action: ResourceAction::Enable(false),
        confirmation: None,
    };
    let ResourceResult::Confirm {
        token,
        enable: false,
        ..
    } = request(&editor, Backend::edit_resources, (Mods, change.clone()))
    else {
        panic!("expected dependent mod prompt")
    };
    assert!(!token.is_empty());
    assert!(mods.join("child.jar").exists());
    change.confirmation = Some(RelatedChoice { token, apply: true });
    request(&editor, Backend::edit_resources, (Mods, change));
    assert!(mods.join("parent.jar.disabled").exists());
    assert!(mods.join("child.jar.disabled").exists());
}

fn fixture_backend(root: &Path) -> (Backend, Receiver<Event>) {
    Backend::open(root.join("data"), root.join("home")).unwrap()
}

#[test]
fn startup_marker_is_opt_in_stable_and_rejects_links() {
    let root = tempfile::tempdir().unwrap();
    let (engine, _) = fixture_backend(root.path());
    let marker = engine.data_directory().join("live.check");
    assert!(!marker.exists());
    engine.record_startup();
    let expected = fs::read_to_string(&marker).unwrap();
    assert_eq!(expected.len(), 14);
    assert!(expected.starts_with("pl") && expected[2..].bytes().all(|b| b.is_ascii_hexdigit()));
    fs::write(&marker, "prior").unwrap();
    engine.record_startup();
    assert_eq!(fs::read_to_string(&marker).unwrap(), expected);
    let other = root.path().join("other");
    fs::write(&other, "untouched").unwrap();
    fs::remove_file(&marker).unwrap();
    std::os::unix::fs::symlink(&other, &marker).unwrap();
    engine.record_startup();
    assert!(marker.is_symlink());
    assert_eq!(fs::read_to_string(other).unwrap(), "untouched");
    engine.shutdown();
}

#[test]
fn workspace_paths_are_reserved_but_the_default_data_root_is_allowed() {
    let support = tempfile::tempdir().unwrap();
    let root = support.path().canonicalize().unwrap();
    let sheep = root.join("SheepLauncher");
    let mut config = Configuration {
        data: sheep.clone(),
    };
    assert_eq!(config.prepare_data_in(&root).unwrap(), sheep);
    for path in [
        sheep.join("workspace"),
        sheep.join("workspace/library"),
        root.join("PrismLauncher"),
    ] {
        config.data = path;
        assert!(config.prepare_data_in(&root).is_err());
        assert!(!config.data.exists());
    }
    config.data = root.join("other");
    assert_eq!(config.prepare_data_in(&root).unwrap(), config.data);
}

#[test]
fn single_instance_routes_requests_to_the_matching_data_directory() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let config = |name: &str| {
        let data = root.join(name);
        fs::create_dir(&data).unwrap();
        Configuration { data }
    };
    let listen = |config: &Configuration| {
        let queue = OpenQueue::new();
        let mut config = Configuration {
            data: config.data.clone(),
        };
        let mut invocation = Invocation {
            data: None,
            live_check: false,
            request: OpenRequest::Activate,
        };
        let guard = config
            .claim_frontend(&mut invocation, queue.clone())
            .unwrap()
            .unwrap();
        assert!(
            config
                .claim_frontend(&mut invocation, OpenQueue::new())
                .unwrap()
                .is_none()
        );
        (guard, queue)
    };
    let first = config("first");
    let second = config("second");
    let early = Configuration {
        data: first.data.clone(),
    };
    let thread = thread::spawn(move || early.forward(&OpenRequest::Activate));
    thread::sleep(Duration::from_millis(60));
    assert!(!thread.is_finished());
    let (first_owner, first_events) = listen(&first);
    first_events.wait_for_request();
    assert!(!thread.is_finished());
    assert!(matches!(first_events.pop(), Some(OpenRequest::Activate)));
    thread.join().unwrap().unwrap();
    let forward = |config: &Configuration, queue: &OpenQueue, request: &OpenRequest| {
        thread::scope(|scope| {
            let pending = scope.spawn(|| config.forward(request));
            queue.wait_for_request();
            let accepted = queue.pop().unwrap();
            pending.join().unwrap().unwrap();
            accepted
        })
    };
    let (_second_owner, second_events) = listen(&second);
    let imports = json!({
        "command":"import",
        "urls":["file:///synthetic/pack.zip", "https://example.test/pack.mrpack"],
    });
    let launch = json!({
        "command":"launch", "id":"Second Instance", "profile":"FixturePlayer",
        "world":"Synthetic World", "offline":"FixtureOffline",
    });
    let shortcut = json!({
        "command":"shortcut", "uuid":"11111111111141118111111111111111",
        "profile":"22222222222242228222222222222222", "server":"example.test",
    });
    for (directory, events, expected) in [
        (&first, &first_events, imports),
        (&second, &second_events, launch),
        (&first, &first_events, shortcut),
    ] {
        let request = serde_json::from_value(expected.clone()).unwrap();
        let accepted = forward(directory, events, &request);
        assert_eq!(serde_json::to_value(accepted).unwrap(), expected);
    }

    for invalid in [
        br#"{"command":"activate","extra":true}"#.to_vec(),
        br#"{"command":"accounts.list"}"#.to_vec(),
        br#"{"command":"import","urls":["ftp://example.test/pack.zip"]}"#.to_vec(),
        br#"{"command":"launch","id":"Seed","world":"../Other"}"#.to_vec(),
        br#"{"command":"shortcut","uuid":"bad"}"#.to_vec(),
        b"{".to_vec(),
        vec![b' '; 256 * 1024 + 1],
    ] {
        let mut socket = first.open_peer().unwrap();
        socket.write_all(&invalid).unwrap();
        if let Err(error) = socket.shutdown(std::net::Shutdown::Write) {
            assert_eq!(invalid.len(), 256 * 1024 + 1);
            assert_eq!(error.kind(), io::ErrorKind::NotConnected);
        }
        let mut reply = Vec::new();
        if let Err(error) = std::io::Read::read_to_end(&mut socket, &mut reply) {
            assert_eq!(invalid.len(), 256 * 1024 + 1);
            assert!(matches!(
                error.kind(),
                io::ErrorKind::ConnectionReset | io::ErrorKind::NotConnected
            ));
        }
        assert!(reply.is_empty());
    }
    assert!(matches!(
        forward(&first, &first_events, &OpenRequest::Activate),
        OpenRequest::Activate
    ));
    for events in [&first_events, &second_events] {
        assert!(events.pop().is_none());
    }
    first_owner.stop_accepting();
    assert!(first.forward(&OpenRequest::Activate).is_err());
    assert!(first_events.pop().is_none());
    assert!(matches!(
        forward(&second, &second_events, &OpenRequest::Activate),
        OpenRequest::Activate
    ));
    let mut other = Configuration {
        data: first.data.clone(),
    };
    let mut invocation = Invocation {
        data: None,
        live_check: false,
        request: OpenRequest::Activate,
    };
    assert!(
        other
            .claim_frontend(&mut invocation, OpenQueue::new())
            .unwrap()
            .is_none()
    );
    drop(first_owner);
    let (_replacement, events) = listen(&first);
    assert!(matches!(
        forward(&first, &events, &OpenRequest::Activate),
        OpenRequest::Activate
    ));
}

fn skin_fixture(height: u32, color: u8) -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(64, height, image::Rgba([color, 0, 0, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}

#[test]
fn wardrobe_rejects_stale_selections_and_preserves_legacy_skins() {
    use sheep_engine::{SkinDelete, SkinModel, SkinRename, SkinSelection};
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let (backend, _events) = fixture_backend(&root);
    let source = root.join("legacy.png");
    let original = skin_fixture(32, 1);
    fs::write(&source, &original).unwrap();
    let imported = request(&backend, Backend::skins_import, source.clone());
    assert_eq!(imported.model, SkinModel::Classic);
    assert_eq!(imported.png.as_ref(), original);
    assert_eq!(
        request(&backend, Backend::skins_import, source.clone()),
        imported
    );
    let folder = request(&backend, Backend::skins_list, String::new()).directory;
    let file = folder.join(&imported.filename);
    let replacement = skin_fixture(32, 2);
    fs::write(&file, &replacement).unwrap();
    let selection = SkinSelection {
        filename: imported.filename,
        png: imported.png,
    };
    let rename = SkinRename {
        selection: selection.clone(),
        name: "Other".into(),
    };
    let delete = SkinDelete {
        selection,
        confirmed: true,
    };
    assert!(complete(backend.run(Backend::skins_rename, rename)).is_err());
    assert!(complete(backend.run(Backend::skins_delete, delete)).is_err());
    assert!(complete(backend.run(Backend::skins_import, source.clone())).is_err());
    assert!(!folder.join("Other.png").exists());
    assert_eq!(fs::read(&file).unwrap(), replacement);
    fs::write(&source, skin_fixture(16, 3)).unwrap();
    assert!(complete(backend.run(Backend::skins_import, source)).is_err());
    assert_eq!(fs::read(file).unwrap(), replacement);
    backend.shutdown();
}

#[test]
fn wardrobe_uses_prism_skin_directory() {
    let fixture = tempfile::Builder::new()
        .prefix("sheep-skins-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
        .unwrap();
    let root = fixture.path().canonicalize().unwrap();
    for folder in ["home", "data"] {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(root.join(folder))
            .unwrap();
    }
    let (backend, _events) = fixture_backend(&root);
    let wardrobe = root.join("custom-skins");
    request(
        &backend,
        Backend::settings_update,
        sheep_engine::Config::from([("SkinsDir".into(), wardrobe.to_string_lossy().into_owned())]),
    );
    use sheep_engine::{SkinDelete, SkinExport, SkinModel, SkinRename, SkinSelection};
    let source = root.join("local-slim.png");
    let bytes = skin_fixture(64, 1);
    fs::write(&source, &bytes).unwrap();
    let imported = request(&backend, Backend::skins_import, source.clone());
    assert_eq!(imported.model, SkinModel::Slim);
    assert_eq!(imported.png.as_ref(), bytes);
    assert!(wardrobe.join("local-slim.png").is_file());
    let list = request(&backend, Backend::skins_list, String::new());
    assert_eq!(list.directory, wardrobe);
    assert_eq!(list.items, std::slice::from_ref(&imported));
    let output = root.join("export.png");
    let export = SkinExport {
        path: output.clone(),
        png: imported.png.clone(),
    };
    request(&backend, Backend::skins_export, export.clone());
    assert_eq!(fs::read(output).unwrap(), bytes);
    assert!(complete(backend.run(Backend::skins_export, export)).is_err());
    let selection = SkinSelection {
        filename: imported.filename,
        png: imported.png,
    };
    let rename = SkinRename {
        selection: selection.clone(),
        name: "Renamed".into(),
    };
    let index = wardrobe.join("index.json");
    fs::write(&index, b"invalid index").unwrap();
    assert!(complete(backend.run(Backend::skins_rename, rename.clone())).is_err());
    assert!(!wardrobe.join("Renamed.png").exists());
    let confirmed = SkinDelete {
        selection,
        confirmed: true,
    };
    assert!(complete(backend.run(Backend::skins_delete, confirmed)).is_err());
    assert_eq!(fs::read(wardrobe.join("local-slim.png")).unwrap(), bytes);
    assert_eq!(fs::read(&index).unwrap(), b"invalid index");
    fs::remove_file(index).unwrap();

    let renamed = request(&backend, Backend::skins_rename, rename);
    assert!(!wardrobe.join("local-slim.png").exists());
    assert_eq!(fs::read(wardrobe.join("Renamed.png")).unwrap(), bytes);
    assert_eq!(renamed.model, SkinModel::Slim);
    assert_eq!(
        request(&backend, Backend::skins_list, String::new()).items,
        std::slice::from_ref(&renamed)
    );

    let mut deletion = SkinDelete {
        selection: SkinSelection {
            filename: renamed.filename,
            png: renamed.png,
        },
        confirmed: false,
    };
    assert!(complete(backend.run(Backend::skins_delete, deletion.clone())).is_err());
    deletion.confirmed = true;
    let mut invalid = deletion.clone();
    invalid.selection.png = Arc::from([]);
    assert!(complete(backend.run(Backend::skins_delete, invalid)).is_err());
    assert_eq!(fs::read(wardrobe.join("Renamed.png")).unwrap(), bytes);
    request(&backend, Backend::skins_delete, deletion);
    assert!(!wardrobe.join("Renamed.png").exists());
    assert!(
        request(&backend, Backend::skins_list, String::new())
            .items
            .is_empty()
    );
    backend.shutdown();
}

#[test]
fn global_settings_are_validated_redacted_and_persisted() {
    let fixture = tempfile::Builder::new()
        .prefix("sheep-settings-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
        .unwrap();
    let root = fixture.path().canonicalize().unwrap();
    for folder in ["home", "data"] {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(root.join(folder))
            .unwrap();
    }
    let seed = root.join("data/secondary/Seed");
    fs::create_dir_all(seed.join(".minecraft")).unwrap();
    fs::write(
        seed.join("instance.cfg"),
        "InstanceType=OneSix\nname=Seed\n",
    )
    .unwrap();
    fs::write(
        seed.join("mmc-pack.json"),
        r#"{"formatVersion":1,"components":[]}"#,
    )
    .unwrap();
    std::os::unix::fs::symlink(root.join("home"), root.join("data/link")).unwrap();
    let (backend, _events) = fixture_backend(&root);
    let defaults = complete(backend.settings()).unwrap();
    let defaults = &defaults.values;
    assert_eq!(defaults["ResourceManagement"], "true");
    assert_eq!(defaults["ActiveInstanceFPS"], "0");
    assert_eq!(defaults["InactiveInstanceFPS"], "30");
    assert_eq!(defaults["HiddenInstanceFPS"], "5");
    assert_eq!(defaults["MuteBackgroundInstances"], "true");
    let updated = request(
        &backend,
        Backend::settings_update,
        sheep_engine::Config::from([
            ("RequestTimeout".into(), "27".into()),
            ("ProxyType".into(), "None".into()),
            ("ProxyPass".into(), "synthetic-password".into()),
            ("InstanceDir".into(), "primary".into()),
            ("AdditionalInstanceDirs".into(), "[\"secondary\"]".into()),
            ("CentralModsDir".into(), "shared/mods".into()),
            (
                "SkinsDir".into(),
                root.join("custom-skins").to_string_lossy().into_owned(),
            ),
            ("MaxMemAlloc".into(), "4096".into()),
            ("RecordGameTime".into(), "false".into()),
            ("ResourceManagement".into(), "false".into()),
            ("ActiveInstanceFPS".into(), "120".into()),
            ("InactiveInstanceFPS".into(), "45".into()),
            ("HiddenInstanceFPS".into(), "10".into()),
            ("MuteBackgroundInstances".into(), "false".into()),
            (
                "ResourceURLOverride".into(),
                "http://example.invalid:80/cache?custom=1#section".into(),
            ),
            (
                "LegacyFMLLibsURLOverride".into(),
                "http://[::1]:8080/cache".into(),
            ),
            ("JvmArgs".into(), "-Dfirst=true\n-Dsecond=true".into()),
        ]),
    );
    let library = complete(backend.instances()).unwrap();
    assert_eq!(instance(&library, "Seed").name, "Seed");
    assert_eq!(library.mods_directory, Some(root.join("data/shared/mods")));
    assert_eq!(library.skins_directory, Some(root.join("custom-skins")));
    assert!(
        !updated
            .values
            .values()
            .any(|value| value.contains("synthetic-password"))
    );
    assert_eq!(updated.values["ProxyPass"], "••••••••");
    assert_eq!(
        updated.values["ResourceURLOverride"],
        "https://example.invalid:80/cache/?custom=1#section"
    );
    assert_eq!(
        updated.values["LegacyFMLLibsURLOverride"],
        "http://[::1]:8080/cache/"
    );
    assert_eq!(updated.values["JvmArgs"], "-Dfirst=true -Dsecond=true");
    for invalid in [
        json!({"RequestTimeout":"5","ProxyPort":"66000"}),
        json!({"JvmArgs":"-Xmx4G"}),
        json!({"InstanceDir":"../home"}),
        json!({"InstanceDir":"link/games"}),
        json!({"InstanceDir":"secondary"}),
        json!({"InstanceDir":"assets"}),
        json!({"MinMemAlloc":"8192"}),
        json!({"ActiveInstanceFPS":"-1"}),
        json!({"InactiveInstanceFPS":"1001"}),
        json!({"HiddenInstanceFPS":"0","ResourceManagement":"true"}),
        json!({"MuteBackgroundInstances":"maybe"}),
        json!({"accounts":"unsupported"}),
    ] {
        assert!(
            complete(backend.run(
                Backend::settings_update,
                serde_json::from_value(invalid).unwrap()
            ))
            .is_err()
        );
    }
    backend.shutdown();
    let (backend, _events) = fixture_backend(&root);
    let snapshot = complete(backend.settings()).unwrap();
    assert!(
        !snapshot
            .values
            .values()
            .any(|value| value.contains("synthetic-password"))
    );
    let values = &snapshot.values;
    assert_eq!(values["RequestTimeout"], "27");
    assert_eq!(values["InstanceDir"], "primary");
    assert_eq!(values["MaxMemAlloc"], "4096");
    assert_eq!(values["RecordGameTime"], "false");
    assert_eq!(values["ResourceManagement"], "false");
    assert_eq!(values["ActiveInstanceFPS"], "120");
    assert_eq!(values["InactiveInstanceFPS"], "45");
    assert_eq!(values["HiddenInstanceFPS"], "10");
    assert_eq!(values["MuteBackgroundInstances"], "false");
    assert_eq!(values["ProxyPass"], "••••••••");
    let cleared = request(
        &backend,
        Backend::settings_update,
        sheep_engine::Config::from([("ProxyPass".into(), "".into())]),
    );
    assert_eq!(cleared.values["ProxyPass"], "");
    backend.shutdown();
}

#[test]
fn library_reports_loader_without_launching() {
    let fixture = tempfile::Builder::new()
        .prefix("sheep-icons-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
        .unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let data = root.join("data");
    for path in [root.join("home"), data.clone()] {
        fs::DirBuilder::new().mode(0o700).create(path).unwrap();
    }
    let source = data.join("instances/Seed");
    fs::create_dir_all(source.join(".minecraft")).unwrap();
    fs::write(
        source.join("instance.cfg"),
        "InstanceType=OneSix\nname=Custom name\n",
    )
    .unwrap();
    fs::write(
        source.join("mmc-pack.json"),
        json!({"formatVersion":1,"components":[
            {"uid":"net.minecraft", "version":"1.21.1","important":true},
            {"uid":"net.fabricmc.fabric-loader","version":"0.16.0"}
        ]})
        .to_string(),
    )
    .unwrap();
    fs::write(
        data.join("sheeplauncher.cfg"),
        "MetaURLOverride=http://127.0.0.1:1\n",
    )
    .unwrap();

    let (backend, _events) = fixture_backend(&root);
    let library = complete(backend.instances()).unwrap();
    let seed = instance(&library, "Seed");
    assert_eq!(seed.loaders, ["fabric"]);
    backend.shutdown();
}

fn check_environment_players(
    backend: &Backend,
    events: &Receiver<Event>,
    data: &Path,
    profile: &str,
) {
    const ENVIRONMENT: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    const FIRST: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    const SECOND: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    let library = complete(backend.instances()).unwrap();
    let seed = instance(&library, "Seed");
    let root = data.join(".environment-players").join(ENVIRONMENT);
    let player_data = |id: &str| {
        root.join(id)
            .join(&seed.uuid)
            .join(".minecraft/options.txt")
    };
    let original = data.join("instances/Seed/.minecraft/options.txt");
    fs::write(&original, "original").unwrap();
    let default = complete(Accounts::load(backend)).unwrap();
    let player = |launch: &str, id: &str| LaunchRequest {
        instance_uuid: Some(seed.uuid.clone()),
        player: Some(LaunchPlayer {
            environment_id: ENVIRONMENT.into(),
            player_id: id.into(),
        }),
        profile_id: Some(profile.into()),
        ..LaunchRequest::new(launch, "Seed")
    };
    let mut invalid_environment = player("invalid", FIRST);
    invalid_environment.player.as_mut().unwrap().environment_id = "../outside".into();
    let mut invalid_profile = player("invalid", FIRST);
    invalid_profile.profile_id = Some(String::new());
    let mut remember = player("invalid", FIRST);
    remember.remember_account = true;
    for params in [
        invalid_environment,
        player("invalid", "../../outside"),
        invalid_profile,
        remember,
    ] {
        assert!(complete(backend.run(Backend::launch_start, params)).is_err());
    }

    let source_editor =
        backend.for_editor(instance(&complete(backend.instances()).unwrap(), "Seed"));
    let update_source_quick_play = |changes| {
        complete(source_editor.run(
            Backend::instances_settings_update,
            serde_json::from_value(changes).unwrap(),
        ))
    };
    assert!(
        update_source_quick_play(json!({
            "JoinServerOnLaunch": true, "JoinWorldOnLaunch": "World"
        }))
        .is_err()
    );
    update_source_quick_play(json!({
        "JoinServerOnLaunch": true, "JoinServerOnLaunchAddress": "example.invalid:65536"
    }))
    .unwrap();
    assert!(complete(backend.run(Backend::launch_start, player("invalid", FIRST))).is_err());

    for (launch, id) in [("first", FIRST), ("second", SECOND), ("again", FIRST)] {
        if id == SECOND {
            update_source_quick_play(json!({
                "JoinServerOnLaunch": true, "JoinServerOnLaunchAddress": "example.invalid:25565"
            }))
            .unwrap();
        } else {
            update_source_quick_play(json!({"JoinServerOnLaunch": false})).unwrap();
        }
        assert_eq!(
            request(backend, Backend::launch_start, player(launch, id)),
            LaunchReceipt {
                launch_id: launch.into(),
                account_default_changed: false
            }
        );
        let event = next_launch(events);
        assert_eq!(event.id, launch);
        assert!(matches!(
            event.state,
            LaunchState::Exited {
                account_recovery: Some(AccountRecovery::Reauthenticate { account_id }),
                ..
            } if account_id == profile
        ));
        let path = player_data(id);
        let expected = if launch == "again" {
            "first"
        } else {
            "original"
        };
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
        fs::write(path, launch).unwrap();
    }
    assert_eq!(fs::read_to_string(&original).unwrap(), "original");
    assert_eq!(fs::read_to_string(player_data(SECOND)).unwrap(), "second");
    assert_eq!(
        complete(backend.instances()).unwrap().instances.len(),
        library.instances.len()
    );
    let saved = complete(Accounts::load(backend)).unwrap();
    assert_eq!(saved.active().unwrap().id, default.active().unwrap().id);

    let directory = fs::File::open(root.join(FIRST).join(&seed.uuid)).unwrap();
    directory.try_lock().unwrap();
    let rejected = complete(backend.run(Backend::launch_start, player("locked", FIRST)));
    assert!(matches!(rejected, Err(error) if error.contains("locked")));
    drop(directory);

    let linked = player_data(FIRST).with_file_name("outside");
    std::os::unix::fs::symlink(&original, &linked).unwrap();
    assert!(complete(backend.run(Backend::launch_start, player("linked", FIRST))).is_err());
}

#[test]
fn launcher_manages_accounts_and_fails_closed_on_launch() {
    let fixture = tempfile::Builder::new()
        .prefix("sheep-accounts-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
        .unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let data = root.join("data");
    for path in [root.join("home"), data.clone()] {
        fs::DirBuilder::new().mode(0o700).create(path).unwrap();
    }

    let source = data.join("instances/Seed");
    fs::create_dir_all(source.join(".minecraft")).unwrap();
    fs::write(
        source.join("instance.cfg"),
        "InstanceType=OneSix\nname=Seed\n",
    )
    .unwrap();
    fs::write(
        source.join("mmc-pack.json"),
        json!({"formatVersion": 1, "components": [
            {"uid": "net.minecraft", "version": "1.21.1", "important": true}
        ]})
        .to_string(),
    )
    .unwrap();
    fs::write(
        data.join("sheeplauncher.cfg"),
        "MSAClientIDOverride=00000000-0000-4000-8000-000000000001\n\
         MetaURLOverride=http://127.0.0.1:1\n",
    )
    .unwrap();

    const OWNER: &str = "1111111111114111811111111111111a";
    const GUEST: &str = "2222222222224222822222222222222b";
    let profile = |id: &str, name: &str, owned: bool, active: bool| {
        json!({
            "type": "MSA",
            "active": active,
            "msa-client-id": "00000000-0000-4000-8000-000000000002",
            "profile": {
                "id": id.to_uppercase(),
                "name": name,
                "skin": {"id": "", "url": "", "variant": "classic"},
                "capes": []
            },
            "entitlement": {"ownsMinecraft": owned, "canPlayMinecraft": owned}
        })
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut owner_row = profile(OWNER, "FixtureOwner", true, true);
    let mut cape_png = io::Cursor::new(Vec::new());
    image::RgbaImage::new(64, 32)
        .write_to(&mut cape_png, image::ImageFormat::Png)
        .unwrap();
    owner_row["profile"]["capes"] = json!([{
        "id": "test", "alias": "Test Cape", "url": "", "data": STANDARD.encode(cape_png.get_ref())
    }]);
    owner_row["profile"]["cape"] = json!("test");
    let store = data.join("accounts.json");
    let mut account_file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&store)
        .unwrap();
    serde_json::to_writer(
        &mut account_file,
        &json!({"formatVersion": 3, "accounts": [
            owner_row,
            profile(GUEST, "FixtureGuest", false, false)
        ]}),
    )
    .unwrap();
    drop(account_file);

    let (backend, _) = fixture_backend(&root);
    let listed = complete(Accounts::load(&backend)).unwrap();
    for (login_id, account_id) in [
        ("", None),
        ("invalid-target", Some("1")),
        ("unknown-target", Some("3333333333334333833333333333333c")),
    ] {
        assert!(
            complete(backend.run(
                Backend::accounts_login,
                LoginRequest {
                    login_id: login_id.into(),
                    account_id: account_id.map(str::to_owned),
                    method: SignInMethod::Device,
                }
            ))
            .is_err()
        );
    }
    let profile = || ProfileName {
        login_id: "unknown".into(),
        name: "NewPlayer".into(),
    };
    assert!(complete(backend.run(Backend::accounts_cancel, "unknown".into())).is_err());
    assert!(complete(backend.run(Backend::accounts_profile_create, profile())).is_err());
    assert!(complete(backend.run(Backend::accounts_profile_check, profile())).is_err());
    assert!(backend.accounts_select("unknown").is_err());
    assert!(backend.accounts_remove("").is_err());
    assert!(backend.accounts_add_offline("ab").is_err());
    assert!(backend.accounts_add_offline("NoOwner").is_err());
    assert!(listed.configured);
    assert!(listed.login.is_none());
    assert_eq!(listed.accounts.len(), 2);
    let owner = listed.active().unwrap();
    assert_eq!(owner.id, OWNER);
    assert_eq!(owner.name, "FixtureOwner");
    assert!(owner.owns_minecraft);
    assert_eq!(
        complete(backend.cape(OWNER, "test")).unwrap(),
        cape_png.into_inner()
    );
    assert!(complete(backend.cape(GUEST, "test")).is_err());
    let guest = listed
        .accounts
        .iter()
        .find(|account| account.id == GUEST)
        .unwrap();
    assert_eq!(guest.name, "FixtureGuest");
    assert!(!guest.owns_minecraft);
    let public = complete(backend.accounts_list()).unwrap();
    assert_eq!(public.accounts.len(), 2);
    for (row, (expected, label, owned)) in public.accounts.into_iter().zip([
        (OWNER, "FixtureOwner", true),
        (GUEST, "FixtureGuest", false),
    ]) {
        let sheep_engine::ProfileSummary {
            id,
            name,
            owns_minecraft,
            offline,
            launch_eligible,
            status,
            skin,
            face_bgra,
            skin_variant,
            capes,
        } = row;
        assert!(id == expected && name == label && owns_minecraft == owned);
        assert!(!launch_eligible && !offline);
        assert!(skin.is_none() && face_bgra.is_none());
        assert_eq!(skin_variant.as_deref(), Some("CLASSIC"));
        assert_eq!(status.as_deref(), Some("Expired"));
        if owned {
            assert_eq!(capes.len(), 1);
            let sheep_engine::CapeSummary { id, name, active } = &capes[0];
            assert!(id == "test" && name == "Test Cape" && *active);
        } else {
            assert!(capes.is_empty());
        }
    }
    let selected = Accounts::from_snapshot(backend.accounts_select(GUEST).unwrap()).unwrap();
    assert_eq!(selected.active().unwrap().id, GUEST);
    backend.shutdown();

    let (backend, events) = fixture_backend(&root);
    let saved = complete(Accounts::load(&backend)).unwrap();
    assert_eq!(saved.active().unwrap().id, GUEST);
    let refresh = RefreshRequest {
        account_id: GUEST.into(),
        refresh_id: "offline-check".into(),
    };
    assert!(complete(backend.run(Backend::accounts_refresh, refresh.clone())).is_err());
    assert!(complete(backend.run(Backend::accounts_cancel_refresh, refresh)).is_err());
    backend.accounts_select(OWNER).unwrap();
    check_environment_players(&backend, &events, &data, GUEST);
    let account_launch = |id: &str, account: &str| LaunchRequest {
        account_id: Some(account.into()),
        ..LaunchRequest::new(id, "Seed")
    };
    for id in [GUEST, ""] {
        let rejected = complete(backend.run(Backend::launch_start, account_launch("rejected", id)));
        assert!(
            matches!(rejected, Err(ref error) if error.contains("active Minecraft account has changed"))
        );
    }
    let mut overridden = account_launch("overridden", OWNER);
    overridden.chosen_profile_id = Some(GUEST.into());
    let rejected = complete(backend.run(Backend::launch_start, overridden));
    assert!(
        matches!(rejected, Err(ref error) if error.contains("launch account preferences have changed"))
    );

    for name in ["", "ab", "Name\n", "Toolong1234567890"] {
        let mut params = account_launch("invalid-name", OWNER);
        params.mode = LaunchMode::Offline(name.into());
        let rejected = complete(backend.run(Backend::launch_start, params));
        assert!(matches!(rejected, Err(ref error) if error.contains("for the offline name")));
    }
    let mut offline = account_launch("invalid-offline-session", OWNER);
    offline.mode = LaunchMode::Offline("FixtureOffline".into());
    for params in [account_launch("invalid-session", OWNER), offline] {
        let launch_id = params.launch_id.clone();
        assert_eq!(
            request(&backend, Backend::launch_start, params),
            LaunchReceipt {
                launch_id: launch_id.clone(),
                account_default_changed: false
            }
        );
        let event = next_launch(&events);
        assert_eq!(event.id, launch_id);
        assert!(matches!(
            event.state,
            LaunchState::Exited {
                exit_code: Some(-1),
                error: Some(error),
                account_recovery: Some(AccountRecovery::Reauthenticate { account_id }),
                download_failures,
                quit_after_game_stop: false,
            } if error.contains("signed in again") && account_id == OWNER && download_failures.is_empty()
        ));
    }
    backend.accounts_select("").unwrap();
    assert_eq!(
        request(
            &backend,
            Backend::launch_start,
            account_launch("missing-session", ""),
        ),
        LaunchReceipt {
            launch_id: "missing-session".into(),
            account_default_changed: false
        }
    );
    let event = next_launch(&events);
    assert_eq!(event.id, "missing-session");
    assert!(matches!(
        event.state,
        LaunchState::Exited {
            exit_code: Some(-1),
            account_recovery: Some(AccountRecovery::SignIn),
            ..
        }
    ));
    while let Ok(event) = events.try_recv() {
        assert!(matches!(event, Event::LibraryChanged));
    }

    let removed = Accounts::from_snapshot(backend.accounts_remove(OWNER).unwrap()).unwrap();
    assert!(removed.active().is_none());
    assert_eq!(removed.accounts.len(), 1);
    assert_eq!(removed.accounts[0].id, GUEST);
    backend.shutdown();

    let (backend, _) = fixture_backend(&root);
    let saved = complete(Accounts::load(&backend)).unwrap();
    assert!(saved.active_id.is_empty());
    assert_eq!(saved.accounts.len(), 1);
    assert_eq!(saved.accounts[0].id, GUEST);
    assert_eq!(
        fs::metadata(&store).unwrap().permissions().mode() & 0o777,
        0o600
    );
    backend.shutdown();

    fs::write(&store, b"broken").unwrap();
    let (backend, _) = fixture_backend(&root);
    assert!(complete(Accounts::load(&backend)).is_err());
    assert!(
        complete(backend.run(
            Backend::launch_start,
            LaunchRequest::new("broken-store", "Seed")
        ))
        .is_err()
    );
    backend.shutdown();
    assert_eq!(fs::read(&store).unwrap(), b"broken");
}

fn verify_editor(backend: &Backend, source: &Path) {
    let editor = backend.for_editor(instance(&complete(backend.instances()).unwrap(), "Seed"));
    let read = || complete(editor.run(Backend::instances_settings, ())).unwrap();
    let apply = |fields| {
        complete(editor.run(
            Backend::instances_settings_update,
            serde_json::from_value(fields).unwrap(),
        ))
    };
    let settings = read();
    assert_eq!(settings.values["OverrideMemory"], false);
    assert_eq!(settings.values["ShowConsole"], true);
    assert!(settings.capabilities.pane_window_managed);
    let updated = apply(json!({
        "OverrideMemory":true,"MinMemAlloc":512,"MaxMemAlloc":3072,
        "OverrideEnv":true,"Env":{"EDITOR_TEST":"test value"},"OverrideGameTime":true,"CountGameTime":false,
        "ShowConsole":false
    })).unwrap();
    assert_eq!(updated.values["Env"]["EDITOR_TEST"], "test value");
    let view = complete(backend.instances()).unwrap();
    let saved = instance(&view, "Seed");
    assert_eq!(saved.max_mib, Some(3072));
    assert!(!saved.count_game_time);
    assert!(!saved.console.unwrap()[0]);
    assert!(complete(backend.run(Backend::instances_settings, ())).is_err());
    let invalid = json!({"MaxMemAlloc":4096,"Env":[]});
    assert!(
        complete(editor.run(
            Backend::java_test,
            serde_json::from_value(invalid.clone()).unwrap()
        ))
        .is_err()
    );
    assert!(apply(invalid).is_err());
    assert_eq!(read().values["MaxMemAlloc"], 3072);
    let reset = apply(json!({"OverrideMemory":false})).unwrap();
    assert_eq!(
        reset.values["MaxMemAlloc"],
        settings.defaults["MaxMemAlloc"]
    );
    assert!(complete(backend.run(Backend::instances_versions, ())).is_err());
    let profile = request(&editor, Backend::instances_versions, ());
    assert_eq!(profile.components[0].uid, "net.minecraft");
    assert_eq!(profile.components[0].version, "1.21.1");

    let mods = source.join(".minecraft/mods");
    fs::create_dir_all(&mods).unwrap();
    fs::write(mods.join("test.jar"), "fixture").unwrap();
    let edit = ResourceEdit {
        files: vec![
            request(&editor, Backend::list_content, Mods)
                .items
                .iter()
                .find(|r| r.id == "test.jar")
                .unwrap()
                .file_selection(),
        ],
        action: ResourceAction::Enable(false),
        confirmation: None,
    };
    assert!(complete(backend.run(Backend::list_content, Mods)).is_err());
    assert!(complete(backend.run(Backend::edit_resources, (Mods, edit.clone()))).is_err());
    assert!(mods.join("test.jar").is_file());
    request(&editor, Backend::edit_resources, (Mods, edit));
    let listed = request(&editor, Backend::list_content, Mods);
    assert!(!listed.items[0].enabled);
    let index = mods.join(".index");
    fs::create_dir_all(&index).unwrap();
    let metadata = |version: &str| {
        format!(
            r#"
name = "Test"
filename = "test.jar"
side = "both"
x-prismlauncher-mc-versions = ["{version}"]
[download]
mode = "url"
url = "https://example.invalid/test.jar"
hash-format = "sha1"
hash = "fixture"
[update.modrinth]
mod-id = "fixture"
version = "v1"
"#
        )
    };
    fs::write(index.join("test.pw.toml"), metadata("1.19.4")).unwrap();
    let issue = || {
        request(&editor, Backend::list_content, Mods).items[0]
            .detail
            .clone()
    };
    assert!(issue().is_none());
    request(
        backend,
        Backend::settings_update,
        sheep_engine::Config::from([("ShowModIncompat".into(), "true".into())]),
    );
    assert!(issue().is_some_and(|label| label.contains("1.21.1")));
    request(
        backend,
        Backend::settings_update,
        sheep_engine::Config::from([("ModMetadataDisabled".into(), "true".into())]),
    );
    assert!(issue().is_none());
    fs::write(index.join("test.pw.toml"), metadata("1.21.1")).unwrap();
    request(
        backend,
        Backend::settings_update,
        sheep_engine::Config::from([("ModMetadataDisabled".into(), "false".into())]),
    );
    assert!(issue().is_none());
    assert_eq!(
        fs::read_to_string(mods.join("test.jar.disabled")).unwrap(),
        "fixture"
    );
    assert!(
        complete(editor.run(
            Backend::edit_resources,
            (
                Mods,
                ResourceEdit {
                    files: vec![sheep_engine::content::FileSelection {
                        id: "../instance.cfg".into(),
                        revision: String::new()
                    }],
                    action: ResourceAction::Enable(true),
                    confirmation: None
                }
            )
        ))
        .is_err()
    );
    complete(editor.run(
        Backend::update_servers,
        sheep_engine::ServerEdit::Save {
            id: None,
            name: "Test server".into(),
            address: "example.invalid".into(),
            policy: Some(sheep_engine::ServerPolicy::Never),
        },
    ))
    .unwrap();
    let servers = complete(editor.run(Backend::list_servers, ())).unwrap();
    assert_eq!(servers.items[0].policy, sheep_engine::ServerPolicy::Never);
}

#[test]
fn engine_creates_modded_instances_and_rejects_invalid_choices() {
    let fixture = tempfile::Builder::new()
        .prefix("sheep-loaders-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
        .unwrap();
    let root = fixture.path().canonicalize().unwrap();
    for folder in ["home", "data"] {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(root.join(folder))
            .unwrap();
    }
    let data = root.join("data");
    fs::write(
        data.join("sheeplauncher.cfg"),
        "DownloadGameFilesDuringInstanceCreation=false\nMetaURLOverride=http://127.0.0.1:1\n",
    )
    .unwrap();
    let loaders = [
        ("net.neoforged", "NeoForge"),
        ("net.minecraftforge", "Forge"),
        ("com.mumfrey.liteloader", "LiteLoader"),
        ("net.fabricmc.fabric-loader", "Fabric"),
        ("org.quiltmc.quilt-loader", "Quilt"),
    ];
    let write_index = |uid: &str, versions: Value| {
        let dir = data.join("meta").join(uid);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("index.json"),
            json!({"formatVersion":1,"uid":uid,"name":uid,"versions":versions}).to_string(),
        )
        .unwrap();
    };
    let release = |version: &str| json!({"version":version,"type":"release","releaseTime":"2024-08-08T00:00:00Z"});
    write_index(
        "net.minecraft",
        json!([release("1.21.1"), release("1.8.9")]),
    );
    for (uid, _) in loaders {
        let mut supported = release("2.0");
        supported["recommended"] = json!(true);
        supported["requires"] = json!([{"uid":"net.minecraft","equals":"1.21.1"}]);
        let mut other = release("1.0");
        other["requires"] = json!([{"uid":"net.minecraft","equals":"1.12.2"}]);
        write_index(uid, json!([supported, other]));
    }
    let (backend, _events) = fixture_backend(&root);
    let catalog = complete(backend.versions(false)).unwrap();
    assert_eq!(catalog.loaders.len(), loaders.len());
    for (uid, name) in loaders {
        assert!(
            catalog
                .loaders
                .iter()
                .any(|l| l.uid == uid && l.name == name)
        );
        let result = request(
            &backend,
            Backend::versions_loader,
            sheep_engine::LoaderQuery {
                uid: uid.into(),
                minecraft: "1.21.1".into(),
                refresh: false,
            },
        );
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].version, "2.0");
        assert_eq!(result[0].kind, "release");
        assert_eq!(result[0].release_time, "2024-08-08T00:00:00Z");
        let create = |loader_version: &str| CreateRequest {
            settings: CreationSettings {
                name: name.into(),
                group: "Modded".into(),
                ..Default::default()
            },
            source: CreateSource::Custom {
                version: "1.21.1".into(),
                loader: Some((uid.into(), loader_version.into())),
            },
            interactive: false,
        };
        assert!(complete(backend.run(Backend::instances_create, create("1.0"))).is_err());
        let CreationOutcome::Created(created) =
            request(&backend, Backend::instances_create, create("2.0"))
        else {
            panic!("Expected a new custom instance.");
        };
        let pack = data
            .join("instances")
            .join(created.id)
            .join("mmc-pack.json");
        let manifest: Value = serde_json::from_slice(&fs::read(pack).unwrap()).unwrap();
        let components = manifest["components"].as_array().unwrap();
        assert!(
            components
                .iter()
                .any(|c| c["uid"] == uid && c["version"] == "2.0")
        );
        assert!(
            components
                .iter()
                .any(|c| c["uid"] == "net.minecraft" && c["version"] == "1.21.1")
        );
    }
    for uid in ["net.fabricmc.fabric-loader", "org.quiltmc.quilt-loader"] {
        let result = request(
            &backend,
            Backend::versions_loader,
            sheep_engine::LoaderQuery {
                uid: uid.into(),
                minecraft: "1.8.9".into(),
                refresh: false,
            },
        );
        assert!(result.is_empty());
    }
    for provider in ["curseforge", "flame"] {
        let params = CreateRequest {
            settings: CreationSettings {
                name: "Untrusted".into(),
                ..Default::default()
            },
            source: CreateSource::Catalog {
                provider: provider.into(),
                project_id: "1".into(),
                version_id: "2".into(),
                offer_duplicate_update: false,
            },
            interactive: false,
        };
        let request = sheep_engine::PackCatalogRequest {
            provider: provider.into(),
            query: sheep_engine::PackQuery::Project("1".into()),
            filters: Default::default(),
        };
        let error = complete(backend.run(Backend::packs_catalog, request))
            .err()
            .unwrap();
        assert!(error.contains("local CurseForge ZIP"), "{error}");
        let error = complete(backend.run(Backend::instances_create, params)).unwrap_err();
        assert!(error.contains("local CurseForge ZIP"), "{error}");
    }
    for uid in ["../../unknown", "net.minecraft"] {
        let query = sheep_engine::LoaderQuery {
            uid: uid.into(),
            minecraft: "1.21.1".into(),
            refresh: false,
        };
        assert!(complete(backend.run(Backend::versions_loader, query)).is_err());
    }
    assert_eq!(
        complete(backend.instances()).unwrap().instances.len(),
        loaders.len()
    );
    backend.shutdown();
}

#[test]
fn account_avatars_use_prism_faces() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use image::{Rgba, RgbaImage};

    let fixture = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let root = fixture.path().canonicalize().unwrap();
    for dir in ["home", "data"] {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(root.join(dir))
            .unwrap();
    }
    let skin = |height| {
        let mut image = RgbaImage::new(64, height);
        let red = Rgba([255, 0, 0, 255]);
        image.put_pixel(0, 0, red);
        image.put_pixel(8, 8, red);
        image.put_pixel(9, 8, red);
        image.put_pixel(41, 8, Rgba([0, 0, 255, 128]));
        image.put_pixel(42, 8, Rgba([0, 255, 0, 255]));
        let mut png = io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        STANDARD.encode(png.into_inner())
    };
    let profiles: Vec<_> = [
        skin(64),
        skin(32),
        skin(16),
        STANDARD.encode(b"invalid"),
        String::new(),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, data)| {
        json!({
            "type": "MSA",
            "profile": {
                "id": format!("{:032x}", index + 1),
                "name": format!("Fixture{index}"),
                "skin": {"id": "", "url": "", "variant": "classic", "data": data},
                "capes": []
            },
            "entitlement": {"ownsMinecraft": true, "canPlayMinecraft": true}
        })
    })
    .collect();
    let store = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(root.join("data/accounts.json"))
        .unwrap();
    serde_json::to_writer(store, &json!({"formatVersion": 3, "accounts": profiles})).unwrap();

    let (backend, _events) = fixture_backend(&root);
    let listed = complete(Accounts::load(&backend)).unwrap();
    assert_eq!(listed.accounts.len(), 5);
    for profile in &listed.accounts[..2] {
        assert!(profile.skin.is_some());
        let face = profile.face().unwrap();
        let pixels = face.as_bytes(0).unwrap();
        assert_eq!(pixels.len(), 32 * 32 * 4);
        assert_eq!(&pixels[..4], &[0, 0, 255, 255]);
        assert_eq!(&pixels[16..20], &[128, 0, 127, 255]);
        assert_eq!(&pixels[32..36], &[0, 255, 0, 255]);
        assert_eq!(&pixels[48..52], &[0, 0, 0, 0]);
    }
    for profile in &listed.accounts[2..] {
        assert!(profile.face().is_none());
    }
    let mut refreshed = complete(Accounts::load(&backend)).unwrap();
    let previous = &listed.accounts[0];
    refreshed.accounts[0].reuse_face(previous);
    assert!(Arc::ptr_eq(
        &previous.face().unwrap(),
        &refreshed.accounts[0].face().unwrap()
    ));
    refreshed.accounts[2].reuse_face(previous);
    assert!(refreshed.accounts[2].face().is_none());
    backend.shutdown();
}

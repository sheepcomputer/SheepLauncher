use super::*;
use std::time::{Duration, Instant};

fn pack(path: &Path, version: &str, rows: &[(&str, &str)]) {
    pack_with_files(path, version, rows, json!([]));
}

fn pack_with_files(path: &Path, version: &str, rows: &[(&str, &str)], files: Value) {
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("modrinth.index.json", options).unwrap();
    let index = json!({"formatVersion":1,"game":"minecraft","versionId":version,"name":"Wool","files":files,"dependencies":{"minecraft":"1.20.1"}});
    writer
        .write_all(&serde_json::to_vec(&index).unwrap())
        .unwrap();
    for (file, body) in rows {
        writer
            .start_file(format!("overrides/{file}"), options)
            .unwrap();
        writer.write_all(body.as_bytes()).unwrap();
    }
    writer.finish().unwrap();
}

fn setup() -> (tempfile::TempDir, Engine, PackUpdateRequest, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(dir.join("data"), dir.join("home")).unwrap();
    std::fs::write(
        engine.data.join("sheeplauncher.cfg"),
        "DownloadGameFilesDuringInstanceCreation=false\n",
    )
    .unwrap();
    let file = dir.join("local.mrpack");
    pack(
        &file,
        "1",
        &[
            ("config/old", "old"),
            ("config/deleted", "old"),
            ("config/replace", "old"),
        ],
    );
    let created = engine
        .instances_import(crate::ImportRequest::archive(
            file.clone(),
            CreationSettings {
                name: "Wool".into(),
                ..Default::default()
            },
        ))
        .unwrap();
    let CreationOutcome::Created(created) = created else {
        panic!("Expected a new instance.")
    };
    let instance = engine.instance(&created.id).unwrap();
    let game = crate::game_root(&instance);
    fs::create_dir_all(game.join("saves/Example")).unwrap();
    fs::write(game.join("saves/Example/marker"), "keep").unwrap();
    fs::write(game.join("config/replace"), "edit").unwrap();
    pack(
        &file,
        "2",
        &[
            ("config/old", "new"),
            ("config/replace", "new"),
            ("saves/Example/marker", "reject"),
        ],
    );
    let archive = PackPreviewRequest {
        instance_id: created.id,
        path: file,
    };
    let preview = engine.instances_modpack_preview(archive.clone()).unwrap();
    assert!(preview.matches);
    assert_eq!(preview.version, "2");
    let params = PackUpdateRequest {
        archive,
        manifest_hash: preview.manifest_hash,
        interactive: true,
        expected_uuid: None,
        operation_id: None,
    };
    (tmp, engine, params, game)
}

fn answer(
    engine: &Engine,
    params: &PackUpdateRequest,
    choose: PackAction,
    edit: Option<&Path>,
) -> Reply<InstalledInstance> {
    let worker = engine.clone();
    let args = params.clone();
    let task = std::thread::spawn(move || worker.instances_modpack_update(args));
    let limit = Instant::now() + Duration::from_secs(5);
    let prompt = loop {
        if let Some(current) = engine.packs_prompt(()).unwrap() {
            break current;
        }
        if task.is_finished() {
            panic!("No decision: {:?}", task.join().unwrap());
        }
        assert!(Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(prompt.kind, PackPromptKind::Overrides);
    assert_eq!(prompt.items[0].name, "Replace: config/replace");
    assert!(
        engine
            .packs_respond(PackResponse {
                id: "stale".into(),
                action: PackAction::Accept { trusted: false }
            })
            .is_err()
    );
    if let Some(path) = edit {
        fs::write(path, "concurrent").unwrap();
    }
    engine
        .packs_respond(PackResponse {
            id: prompt.id,
            action: choose,
        })
        .unwrap();
    task.join().unwrap()
}

#[test]
fn managed_pack_installation_rejects_replacement_after_locking_even_with_the_same_config() {
    let (_dir, engine, params, game) = setup();
    let instance = engine
        .managed_instance(&params.archive.instance_id, None)
        .unwrap();
    let previous = Manifest::installed(&instance.path).unwrap();
    let original = instance.path.with_file_name("Moved");
    fs::rename(&instance.path, &original).unwrap();
    fs::create_dir_all(&game).unwrap();
    fs::copy(
        original.join("instance.cfg"),
        instance.path.join("instance.cfg"),
    )
    .unwrap();
    fs::create_dir(instance.path.join("mrpack")).unwrap();
    fs::copy(
        original.join("mrpack/modrinth.index.json"),
        instance.path.join("mrpack/modrinth.index.json"),
    )
    .unwrap();
    let archive = &params.archive.path;
    assert_eq!(
        engine
            .update_pack(
                &instance,
                &ManagedUpdate {
                    instance_id: &params.archive.instance_id,
                    install: ModrinthInstall {
                        interactive: true,
                        updating: true,
                        ..Default::default()
                    },
                    manifest_hash: Some(&params.manifest_hash),
                    operation_id: None,
                },
                archive,
                &previous,
            )
            .unwrap_err(),
        LOST
    );
    assert_eq!(fs::read_dir(game).unwrap().count(), 0);
    assert_eq!(
        Manifest::installed(&instance.path).unwrap().hash,
        previous.hash
    );
}

#[test]
fn only_the_updating_editor_can_follow_a_managed_pack_exchange() {
    let (_dir, engine, params, game) = setup();
    let original = engine.load_library().unwrap().instances.remove(0);
    let editor = engine.for_editor(&original);
    let other = engine.for_editor(&original);
    assert!(editor.is_editor_for(&engine));
    assert!(editor.editing(&original));
    answer(
        &editor,
        &params,
        PackAction::Accept { trusted: false },
        None,
    )
    .unwrap();
    let updated = engine.load_library().unwrap().instances.remove(0);
    assert_eq!(original.uuid, updated.uuid);
    assert!(!original.same_instance(&updated));
    assert!(editor.editing(&updated));
    assert!(!other.editing(&updated));
    let edit: crate::SettingsValues =
        serde_json::from_value(json!({"OverrideCommands":true,"WrapperCommand":"env"})).unwrap();
    assert!(other.instances_settings_update(edit.clone()).is_err());
    editor.instances_settings_update(edit).unwrap();
    assert_eq!(
        read_config(&game.parent().unwrap().join("instance.cfg")).unwrap()["WrapperCommand"],
        "env"
    );
}

#[test]
fn review_preserves_local_edits_and_worlds_across_atomic_replacement() {
    let (_dir, engine, params, game) = setup();
    assert_eq!(
        answer(&engine, &params, PackAction::Cancel, None).unwrap_err(),
        CANCELLED
    );
    assert!(game.join("config/deleted").is_file());
    assert_eq!(fs::read_to_string(game.join("config/old")).unwrap(), "old");
    let uuid = read_config(&game.parent().unwrap().join("instance.cfg")).unwrap()["uuid"].clone();
    answer(
        &engine,
        &params,
        PackAction::Accept { trusted: false },
        None,
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(game.join("config/replace")).unwrap(),
        "edit"
    );
    assert_eq!(fs::read_to_string(game.join("config/old")).unwrap(), "new");
    assert_eq!(
        fs::read_to_string(game.join("saves/Example/marker")).unwrap(),
        "keep"
    );
    assert!(!game.join("config/deleted").exists());
    let final_config = read_config(&game.parent().unwrap().join("instance.cfg")).unwrap();
    assert_eq!(final_config["ManagedPackVersionName"], "2");
    assert_eq!(final_config["uuid"], uuid);
    let hash =
        crate::metadata::document(&game.parent().unwrap().join("mrpack/override-hashes.json"))
            .unwrap();
    assert_eq!(hash["config/replace"], hex::encode(Sha256::digest(b"new")));
}

#[test]
fn changed_files_and_stale_archives_abort_without_rollback_over_external_edits() {
    let (_dir, engine, params, game) = setup();
    let external = game.join("config/replace");
    assert!(
        answer(
            &engine,
            &params,
            PackAction::Accept { trusted: false },
            Some(&external)
        )
        .unwrap_err()
        .contains("Local files changed")
    );
    assert_eq!(fs::read_to_string(external).unwrap(), "concurrent");
    pack(&params.archive.path, "3", &[]);
    assert_eq!(
        engine.instances_modpack_update(params).unwrap_err(),
        HASH_CHANGED
    );
    assert!(game.join("config/deleted").is_file());
}

#[test]
fn broken_managed_downloads_identify_the_missing_link_without_changing_local_files() {
    let (_tmp, engine, mut params, game) = setup();
    let missing = "The file 'mods/missing.jar' is missing a download link. This is invalid in the pack format.";
    let index = game.parent().unwrap().join("mrpack/modrinth.index.json");
    let before = fs::read(&index).unwrap();
    for (hash, links, expected) in [
        ("00".to_owned(), json!([]), missing),
        ("ab".repeat(64), json!([]), missing),
        (
            "00".to_owned(),
            json!(["https://cdn.modrinth.com/missing.jar"]),
            "Could not understand pack index.",
        ),
    ] {
        pack_with_files(
            &params.archive.path,
            "2",
            &[("config/replace", "new")],
            json!([{"path":"mods/missing.jar","hashes":{"sha512":hash},"downloads":links}]),
        );
        params.manifest_hash = engine
            .instances_modpack_preview(params.archive.clone())
            .unwrap()
            .manifest_hash;
        params.interactive = false;
        assert_eq!(
            engine.instances_modpack_update(params.clone()).unwrap_err(),
            expected
        );
        assert_eq!(fs::read(&index).unwrap(), before);
        assert_eq!(fs::read(game.join("config/replace")).unwrap(), b"edit");
        assert_eq!(
            fs::read(game.join("saves/Example/marker")).unwrap(),
            b"keep"
        );
        assert!(!game.join("mods/missing.jar").exists());
        assert!(engine.packs_prompt(()).unwrap().is_none());
    }
}

#[test]
fn managed_requests_reject_stale_identity_and_version_before_network_access() {
    let (_dir, engine, params, game) = setup();
    let mut source = PackVersionsRequest {
        instance_id: params.archive.instance_id,
        url: Some("https://cdn.modrinth.com/data/project/versions/id/pack.mrpack".into()),
        expected_uuid: Some("different".into()),
    };
    assert_eq!(
        engine
            .instances_modpack_versions(source.clone())
            .err()
            .unwrap(),
        LOST
    );
    source.expected_uuid = None;
    let mut installed =
        snapshot(&read_config(&game.parent().unwrap().join("instance.cfg")).unwrap());
    installed.name = "stale".into();
    let update = PackApplyRequest {
        source,
        installed,
        version_id: "id".into(),
        hash: "hash".into(),
        interactive: true,
        operation_id: None,
    };
    assert_eq!(engine.instances_modpack_apply(update).unwrap_err(), STALE);
    assert_eq!(fs::read_to_string(game.join("config/old")).unwrap(), "old");
}

#[test]
fn direct_links_require_correct_project_and_origin() {
    let cfg = Config::from([("ManagedPackID".into(), "project".into())]);
    for raw in [
        "http://cdn.modrinth.com/data/project/versions/id/pack.mrpack",
        "https://cdn.modrinth.com.evil.invalid/data/project/versions/id/pack.mrpack",
        "https://cdn.modrinth.com/data/other/versions/id/pack.mrpack",
        "https://cdn.modrinth.com/data/project/versions/id/pack.zip",
    ] {
        assert!(source(&cfg, Some(raw)).is_err());
    }
    assert!(
        source(
            &cfg,
            Some("https://cdn.modrinth.com/data/project/versions/id/pack.mrpack")
        )
        .is_ok()
    );
}

fn duplicate_import(
    engine: &Engine,
    path: PathBuf,
) -> std::thread::JoinHandle<Reply<CreationOutcome>> {
    let mut request = crate::ImportRequest::archive(
        path,
        CreationSettings {
            name: "Incoming".into(),
            ..Default::default()
        },
    );
    request.operation_id = Some("duplicate".into());
    request.interactive = true;
    request.offer_duplicate_update = true;
    let worker = engine.clone();
    std::thread::spawn(move || worker.instances_import(request))
}

fn waiting_prompt(engine: &Engine, kind: PackPromptKind) -> String {
    let limit = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(prompt) = engine
            .packs_prompt(())
            .unwrap()
            .filter(|prompt| prompt.kind == kind)
        {
            return prompt.id;
        }
        assert!(Instant::now() < limit, "Missing {kind:?} prompt");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn respond(engine: &Engine, kind: PackPromptKind, action: PackAction) {
    let id = waiting_prompt(engine, kind);
    engine.packs_respond(PackResponse { id, action }).unwrap();
}

#[test]
fn shutdown_releases_an_unanswered_duplicate_prompt_without_changing_the_library() {
    for review in [false, true] {
        let (_dir, engine, params, game) = setup();
        let original = game.parent().unwrap();
        let before = merge::snapshot(original, &|| false).unwrap();
        let archive = fs::read(&params.archive.path).unwrap();
        let task = duplicate_import(&engine, params.archive.path.clone());
        let prompt = if review {
            respond(&engine, PackPromptKind::Duplicate, PackAction::Update(0));
            waiting_prompt(&engine, PackPromptKind::Overrides)
        } else {
            waiting_prompt(&engine, PackPromptKind::Duplicate)
        };
        let shutdown = engine.clone();
        let quit = std::thread::spawn(move || shutdown.shutdown());
        let limit = Instant::now() + Duration::from_secs(5);
        while !quit.is_finished() || !task.is_finished() {
            assert!(Instant::now() < limit, "Shutdown waited for an answer");
            std::thread::sleep(Duration::from_millis(5));
        }
        quit.join().unwrap();
        assert!(matches!(
            task.join().unwrap().unwrap(),
            CreationOutcome::Cancelled
        ));
        assert!(engine.import_progress("duplicate").is_none());
        assert!(engine.packs_prompt(()).unwrap().is_none());
        assert!(
            engine
                .packs_respond(PackResponse {
                    id: prompt,
                    action: PackAction::Separate
                })
                .is_err()
        );
        assert!(before == merge::snapshot(original, &|| false).unwrap());
        assert_eq!(fs::read(params.archive.path).unwrap(), archive);
        let parent = original.parent().unwrap();
        assert!(!parent.join("Incoming").exists());
        assert!(!fs::read_dir(parent).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".sheep-pack-")
        }));
    }
}

#[test]
fn duplicate_import_updates_the_existing_instance_without_creating_another() {
    let (_dir, engine, params, game) = setup();
    let task = duplicate_import(&engine, params.archive.path);
    respond(&engine, PackPromptKind::Duplicate, PackAction::Update(0));
    respond(
        &engine,
        PackPromptKind::Overrides,
        PackAction::Accept { trusted: false },
    );
    let CreationOutcome::Updated(result) = task.join().unwrap().unwrap() else {
        panic!("Expected an update of the duplicate instance.");
    };
    assert_eq!(result.id, params.archive.instance_id);
    assert_eq!(engine.load_library().unwrap().instances.len(), 1);
    assert_eq!(fs::read_to_string(game.join("config/old")).unwrap(), "new");
    assert_eq!(
        fs::read_to_string(game.join("saves/Example/marker")).unwrap(),
        "keep"
    );
}

#[test]
fn cancelling_a_duplicate_import_before_publication_keeps_the_original() {
    let (_dir, engine, params, game) = setup();
    let original = game.parent().unwrap();
    let before = merge::snapshot(original, &|| false).unwrap();
    let task = duplicate_import(&engine, params.archive.path);
    respond(&engine, PackPromptKind::Duplicate, PackAction::Update(0));
    let guard = engine.library.mutations.lock().unwrap();
    respond(
        &engine,
        PackPromptKind::Overrides,
        PackAction::Accept { trusted: false },
    );
    let limit = Instant::now() + Duration::from_secs(5);
    let parent = original.parent().unwrap();
    while !fs::read_dir(parent).unwrap().any(|entry| {
        let entry = entry.unwrap();
        entry
            .file_name()
            .to_string_lossy()
            .starts_with(".sheep-pack-")
            && fs::read_to_string(entry.path().join("replacement/mrpack/modrinth.index.json"))
                .is_ok_and(|s| s.contains("\"versionId\":\"2\""))
    }) {
        assert!(!task.is_finished() && Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(engine.cancel_import("duplicate"));
    drop(guard);
    assert!(matches!(
        task.join().unwrap().unwrap(),
        CreationOutcome::Cancelled
    ));
    assert!(before == merge::snapshot(original, &|| false).unwrap());
    assert_eq!(fs::read_to_string(game.join("config/old")).unwrap(), "old");
    assert_eq!(
        fs::read_to_string(game.join("saves/Example/marker")).unwrap(),
        "keep"
    );
}

#[test]
fn keep_decisions_survive_nested_paths_and_local_deletions() {
    let (_dir, engine, params, game) = setup();
    let path = game.join("config/replace");
    fs::remove_file(&path).unwrap();
    let worker = engine.clone();
    let task = std::thread::spawn(move || worker.instances_modpack_update(params));
    respond(
        &engine,
        PackPromptKind::Overrides,
        PackAction::Accept { trusted: false },
    );
    task.join().unwrap().unwrap();
    assert!(!path.exists());
    assert_eq!(fs::read(game.join("config/old")).unwrap(), b"new");
}

#[test]
fn replacement_detects_same_size_edits_even_with_restored_mtime() {
    let (_dir, _engine, _params, game) = setup();
    let target = game.join("config/replace");
    assert_eq!(merge::snapshot(&game, &|| true).unwrap_err(), CANCELLED);
    let old = merge::snapshot(&game, &|| false).unwrap();
    let modified = fs::metadata(&target).unwrap().modified().unwrap();
    fs::write(&target, "else").unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&target)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(modified))
        .unwrap();
    assert_eq!(fs::metadata(&target).unwrap().modified().unwrap(), modified);
    assert_ne!(old, merge::snapshot(&game, &|| false).unwrap());
}

#[test]
fn managed_updates_only_remove_matching_client_files_and_keep_external_variants() {
    let (_dir, engine, mut params, game) = setup();
    let old = game.parent().unwrap().join("mrpack/modrinth.index.json");
    let mut previous = crate::metadata::document(&old).unwrap();
    let row = |path: &str, env: Value| {
        json!({
            "path":path, "env":env, "hashes":{"sha512":hex::encode(sha2::Sha512::digest(b"managed"))},
            "downloads":["https://cdn.modrinth.com/data/fixture.jar"]
        })
    };
    let overlap = json!({
        "path":"config/old",
        "hashes":{"sha512":hex::encode(sha2::Sha512::digest(b"old"))},
        "downloads":["https://cdn.modrinth.com/data/already-installed"]
    });
    previous["files"] = json!([
        overlap,
        row("mods/server.jar", json!({"server":"required"})),
        row("mods/unsupported.jar", json!({"client":"unsupported"})),
        row("mods\\changed.jar", json!({"client":"required"})),
        row("mods\\disabled.jar", json!({"client":"optional"})),
        row("mods/edited.jar", json!({})),
        row("mods/unchanged.jar", json!({"client":"optional"})),
        row("mods/active.jar", json!({"client":"optional"})),
        row("saves\\Example\\marker", json!({}))
    ]);
    fs::write(&old, previous.to_string()).unwrap();
    fs::create_dir_all(game.join("mods")).unwrap();
    for name in [
        "server.jar",
        "server.jar.disabled",
        "unsupported.jar",
        "unsupported.jar.disabled",
        "changed.jar",
        "disabled.jar.disabled",
        "unchanged.jar.disabled",
        "active.jar",
    ] {
        fs::write(game.join("mods").join(name), b"managed").unwrap();
    }
    for name in ["changed.jar.disabled", "disabled.jar", "edited.jar"] {
        fs::write(game.join("mods").join(name), b"local").unwrap();
    }
    let mut next = previous;
    next["versionId"] = json!("2");
    next["files"] = json!([
        overlap,
        row("mods/changed.jar", json!({"client":"unsupported"})),
        row("mods\\unchanged.jar", json!({"client":"optional"})),
        row("mods/active.jar", json!({"client":"optional"}))
    ]);
    let file = &params.archive.path;
    let mut writer = zip::ZipWriter::new(fs::File::create(file).unwrap());
    writer
        .start_file(
            "modrinth.index.json",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    writer.write_all(next.to_string().as_bytes()).unwrap();
    writer
        .start_file(
            "overrides/config/replace",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    writer.write_all(b"new").unwrap();
    writer.finish().unwrap();
    params.manifest_hash = engine
        .instances_modpack_preview(params.archive.clone())
        .unwrap()
        .manifest_hash;
    answer(
        &engine,
        &params,
        PackAction::Accept { trusted: false },
        None,
    )
    .unwrap();
    for name in [
        "server.jar",
        "server.jar.disabled",
        "unsupported.jar",
        "unsupported.jar.disabled",
        "unchanged.jar.disabled",
        "active.jar",
    ] {
        assert_eq!(fs::read(game.join("mods").join(name)).unwrap(), b"managed");
    }
    for name in ["changed.jar.disabled", "disabled.jar", "edited.jar"] {
        assert_eq!(fs::read(game.join("mods").join(name)).unwrap(), b"local");
    }
    assert!(!game.join("mods/changed.jar").exists());
    assert!(!game.join("mods/unchanged.jar").exists());
    assert!(!game.join("mods/active.jar.disabled").exists());
    assert!(!game.join("mods/disabled.jar.disabled").exists());
    assert_eq!(
        fs::read(game.join("saves/Example/marker")).unwrap(),
        b"keep"
    );
    assert_eq!(crate::metadata::document(&old).unwrap(), next);
    assert_eq!(fs::read(game.join("config/old")).unwrap(), b"old");
    let baseline =
        crate::metadata::document(&game.parent().unwrap().join("mrpack/override-hashes.json"))
            .unwrap();
    assert!(baseline.get("config/old").is_none());
}

#[test]
fn managed_updates_apply_required_and_optional_transitions_even_with_the_same_hash() {
    for promote in [true, false] {
        let (_tmp, _engine, _, game) = setup();
        let root = game.parent().unwrap();
        let parent = root.parent().unwrap();
        let incoming = parent.join("incoming");
        let staged = parent.join("staged");
        fs::create_dir_all(incoming.join("minecraft/mods")).unwrap();
        fs::create_dir_all(incoming.join("mrpack")).unwrap();
        fs::create_dir_all(game.join("mods")).unwrap();
        fs::write(incoming.join("mmc-pack.json"), b"{}").unwrap();
        fs::copy(root.join("instance.cfg"), incoming.join("instance.cfg")).unwrap();
        let hash = hex::encode(sha2::Sha512::digest(b"same"));
        let required = "mods/fixture.jar";
        let optional = "mods/fixture.jar.disabled";
        let (before, after) = if promote {
            (optional, required)
        } else {
            (required, optional)
        };
        let files = |path: &str| {
            crate::archive::client_files(&json!({"files":[{
                "path":required, "env":{"client":if path==optional {"optional"}else{"required"}},
                "hashes":{"sha512":hash}
            }]}))
            .unwrap()
        };
        fs::write(game.join(before), b"same").unwrap();
        fs::write(incoming.join("minecraft").join(after), b"same").unwrap();
        merge::assemble(
            root,
            &incoming,
            &staged,
            &merge::Changes::default(),
            &files(before),
            &files(after),
            &|| false,
        )
        .unwrap();
        let result = crate::game_root(&staged);
        assert_eq!(fs::read(result.join(after)).unwrap(), b"same");
        assert!(!result.join(before).exists());
        assert_eq!(fs::read(game.join(before)).unwrap(), b"same");
        assert!(!game.join(after).exists());
    }
}

#[test]
fn edited_override_becoming_an_indexed_download_respects_the_reviewed_destination() {
    for suffix in ["", ".disabled"] {
        for decision in ["cancel", "keep", "replace", "decline-restore"] {
            let (_dir, engine, _, game) = setup();
            let root = game.parent().unwrap();
            let parent = root.parent().unwrap();
            let incoming = parent.join("incoming");
            let staged = parent.join("staged");
            let relative = format!("mods/fixture.jar{suffix}");
            let local = game.join(&relative);
            fs::create_dir_all(game.join("mods")).unwrap();
            if decision != "decline-restore" {
                fs::write(&local, b"edited").unwrap();
            }
            let before = hex::encode(Sha256::digest(b"bundled"));
            fs::write(
                root.join("mrpack/override-hashes.json"),
                json!({relative.as_str():before}).to_string(),
            )
            .unwrap();
            let metadata = "mods/.index/fixture.pw.toml";
            let hash = hex::encode(sha2::Sha512::digest(b"download"));
            let next = incoming.join("minecraft");
            fs::create_dir_all(next.join("mods/.index")).unwrap();
            fs::create_dir_all(incoming.join("mrpack")).unwrap();
            fs::write(incoming.join("mmc-pack.json"), "{}").unwrap();
            fs::write(next.join(&relative), b"download").unwrap();
            fs::write(
                next.join(metadata),
                format!(
                    r#"filename = "fixture.jar"
x-prismlauncher-lock-update = true
[download]
hash-format = "sha512"
hash = "{hash}"
[update.modrinth]
mod-id = "fixture"
version = "next"
"#
                ),
            )
            .unwrap();
            let changes = std::thread::scope(|scope| {
                let review = scope.spawn(|| {
                    engine.review_overrides(true, root, &incoming, &Default::default(), &|| false)
                });
                let deadline = Instant::now() + Duration::from_secs(5);
                let prompt = loop {
                    if let Some(prompt) = engine.packs_prompt(()).unwrap() {
                        break prompt;
                    }
                    if Instant::now() >= deadline || review.is_finished() {
                        engine.shutdown();
                        panic!("No override review");
                    }
                    std::thread::sleep(Duration::from_millis(5));
                };
                if decision == "replace" {
                    engine
                        .packs_respond(PackResponse {
                            id: prompt.id.clone(),
                            action: PackAction::All,
                        })
                        .unwrap();
                }
                let action = if decision == "cancel" {
                    PackAction::Cancel
                } else {
                    PackAction::Accept { trusted: false }
                };
                engine
                    .packs_respond(PackResponse {
                        id: prompt.id,
                        action,
                    })
                    .unwrap();
                let kind = if decision == "decline-restore" {
                    "Restore"
                } else {
                    "Replace"
                };
                assert_eq!(prompt.items[0].name, format!("{kind}: {relative}"));
                review.join().unwrap()
            });
            if decision == "cancel" {
                assert_eq!(changes.err().as_deref(), Some(CANCELLED));
                assert_eq!(fs::read(local).unwrap(), b"edited");
                assert!(!staged.exists());
                continue;
            }
            let new = std::collections::BTreeMap::from([("mods/fixture.jar".into(), hash)]);
            merge::assemble(
                root,
                &incoming,
                &staged,
                &changes.unwrap(),
                &Default::default(),
                &new,
                &|| false,
            )
            .unwrap();
            let result = staged.join("minecraft");
            assert_eq!(result.join(metadata).exists(), decision == "replace");
            match decision {
                "keep" => assert_eq!(fs::read(result.join(&relative)).unwrap(), b"edited"),
                "replace" => assert_eq!(fs::read(result.join(&relative)).unwrap(), b"download"),
                _ => assert!(!result.join(&relative).exists()),
            }
        }
    }
}

#[test]
fn a_new_managed_file_cannot_replace_an_unrelated_enabled_or_disabled_variant() {
    let (_dir, _engine, _params, game) = setup();
    let root = game.parent().unwrap();
    let parent = root.parent().unwrap();
    let incoming = parent.join("incoming");
    let staged = parent.join("staged");
    fs::create_dir_all(incoming.join("minecraft/mods")).unwrap();
    fs::create_dir_all(game.join("mods")).unwrap();
    fs::write(incoming.join("minecraft/mods/fixture.jar"), b"new").unwrap();
    let old = std::collections::BTreeMap::from([(
        "mods/fixture.jar".into(),
        hex::encode(sha2::Sha512::digest(b"managed")),
    )]);
    let new = std::collections::BTreeMap::from([(
        "mods/fixture.jar".into(),
        hex::encode(sha2::Sha512::digest(b"new")),
    )]);
    for name in ["fixture.jar", "fixture.jar.disabled"] {
        let local = game.join("mods").join(name);
        fs::write(&local, b"outside").unwrap();
        assert!(
            merge::assemble(
                root,
                &incoming,
                &staged,
                &merge::Changes::default(),
                &old,
                &new,
                &|| false
            )
            .unwrap_err()
            .contains("Local files changed")
        );
        assert_eq!(fs::read(&local).unwrap(), b"outside");
        fs::remove_file(local).unwrap();
        fs::remove_dir_all(&staged).unwrap();
    }
}

#[test]
fn managed_update_refreshes_locked_metadata_and_keeps_local_indexes() {
    let (_dir, _engine, _params, game) = setup();
    let root = game.parent().unwrap();
    let parent = root.parent().unwrap();
    let incoming = parent.join("incoming");
    let staged = parent.join("staged");
    let mods = game.join("mods");
    let next_mods = incoming.join("minecraft/mods");
    let old_hash = hex::encode(sha2::Sha512::digest(b"old"));
    let new_hash = hex::encode(sha2::Sha512::digest(b"new"));
    let sidecar = |name: &str, hash: &str, locked: bool| {
        format!(
            r#"filename = "{name}"
x-prismlauncher-lock-update = {locked}
[download]
hash-format = "sha512"
hash = "{hash}"
[update.modrinth]
mod-id = "project"
version = "version"
"#
        )
    };
    for dir in [&mods, &next_mods] {
        fs::create_dir_all(dir.join(".index")).unwrap();
    }
    let mut old = std::collections::BTreeMap::new();
    let mut new = std::collections::BTreeMap::new();
    for name in [
        "changed",
        "removed",
        "edited",
        "unchanged",
        "unlocked",
        "foreign",
    ] {
        let jar = format!("{name}.jar");
        let path = format!("mods/{jar}");
        old.insert(path.clone(), old_hash.clone());
        if name == "changed" || name == "unchanged" {
            new.insert(
                path,
                if name == "changed" {
                    new_hash.clone()
                } else {
                    old_hash.clone()
                },
            );
        }
        let disk = if name == "removed" {
            format!("{jar}.disabled")
        } else {
            jar.clone()
        };
        fs::write(
            mods.join(disk),
            if name == "edited" { "local" } else { "old" },
        )
        .unwrap();
        fs::write(
            mods.join(format!(".index/{name}.pw.toml")),
            sidecar(
                &jar,
                if name == "foreign" {
                    &new_hash
                } else {
                    &old_hash
                },
                name != "unlocked",
            ),
        )
        .unwrap();
    }
    let conflict = mods.join(".index/reserved.pw.toml");
    fs::write(&conflict, "reserved by user").unwrap();
    fs::write(mods.join(".index/malformed.pw.toml"), "original").unwrap();
    fs::write(next_mods.join(".index/malformed.pw.toml"), "invalid").unwrap();
    fs::write(next_mods.join("changed.jar.disabled"), "new").unwrap();
    fs::write(
        next_mods.join(".index/changed.pw.toml"),
        sidecar("changed.jar", &new_hash, true),
    )
    .unwrap();
    fs::write(
        next_mods.join(".index/reserved.pw.toml"),
        sidecar("new.jar", &new_hash, true),
    )
    .unwrap();
    fs::write(
        next_mods.join(".index/alternate.pw.toml"),
        sidecar("unlocked.jar", &new_hash, true),
    )
    .unwrap();
    fs::create_dir_all(incoming.join("mrpack")).unwrap();
    fs::write(incoming.join("mmc-pack.json"), "{}").unwrap();
    merge::assemble(
        root,
        &incoming,
        &staged,
        &merge::Changes::default(),
        &old,
        &new,
        &|| false,
    )
    .unwrap();
    let updated = staged.join("minecraft/mods");
    let index = updated.join(".index");
    assert_eq!(
        fs::read_to_string(updated.join("changed.jar.disabled")).unwrap(),
        "new"
    );
    assert_eq!(
        fs::read_to_string(index.join("changed.pw.toml")).unwrap(),
        sidecar("changed.jar", &new_hash, true)
    );
    assert!(!index.join("removed.pw.toml").exists());
    assert!(!index.join("alternate.pw.toml").exists());
    assert_eq!(
        fs::read_to_string(index.join("malformed.pw.toml")).unwrap(),
        "original"
    );
    assert_eq!(
        fs::read_to_string(index.join("reserved.pw.toml")).unwrap(),
        "reserved by user"
    );
    for name in ["edited", "unchanged", "unlocked", "foreign"] {
        let file = format!(".index/{name}.pw.toml");
        assert_eq!(
            fs::read(updated.join(&file)).unwrap(),
            fs::read(mods.join(&file)).unwrap()
        );
    }
    assert_eq!(
        fs::read_to_string(updated.join("edited.jar")).unwrap(),
        "local"
    );
}

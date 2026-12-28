use super::*;

fn multiple_roots() -> (TempDir, Engine) {
    let (temp, engine) = fixture();
    engine
        .settings_update(Config::from([(
            "AdditionalInstanceDirs".into(),
            r#"["extra"]"#.into(),
        )]))
        .unwrap();
    (temp, engine)
}

fn make(engine: &Engine, folder: &str, contents: &[u8]) -> PathBuf {
    let path = engine.data.join(folder);
    fs::create_dir_all(path.join("minecraft")).unwrap();
    let file = path.join("instance.cfg");
    fs::write(&file, contents).unwrap();
    file
}

#[test]
fn first_folder_reserves_the_id_before_instance_type_or_decoding() {
    for rejected in [
        b"InstanceType=Unsupported\nname=Other\nuuid=original\n".as_slice(),
        b"name=\xff\n",
    ] {
        let (_temp, engine) = multiple_roots();
        let first = make(&engine, "instances/Twin", rejected);
        let second = make(&engine, "extra/Twin", b"name=Second\n");
        let before = fs::read(&second).unwrap();
        let rows = list(&engine);
        assert_eq!(rows.instances.len(), 1);
        assert_eq!(rows.instances[0].id, "Seed");
        assert!(engine.instance("Twin").is_err());
        assert!(
            !engine
                .instance_folders()
                .unwrap()
                .iter()
                .any(|(id, _)| id == "Twin")
        );
        assert_eq!(fs::read(&first).unwrap(), rejected);
        assert_eq!(fs::read(&second).unwrap(), before);

        fs::rename(first, engine.home.join("held")).unwrap();
        let visible = list(&engine)
            .instances
            .into_iter()
            .find(|row| row.id == "Twin")
            .unwrap();
        assert_eq!(visible.path, second.parent().unwrap());
        assert_eq!(visible.name, "Second");
        assert_eq!(visible.uuid.len(), 32);
        assert_eq!(read_config(&second).unwrap()["uuid"], visible.uuid);
    }
}

#[test]
fn first_valid_instance_owns_the_row_and_editor() {
    let (_temp, engine) = multiple_roots();
    let first = make(
        &engine,
        "instances/Twin",
        b"name=First\nInstanceType=OneSix\n",
    );
    let second = make(&engine, "extra/Twin", b"name=Second\nuuid=second\n");
    let prior = fs::read(&second).unwrap();
    let rows = list(&engine);
    assert_eq!(rows.instances.len(), 2);
    let row = rows.instances.iter().find(|row| row.id == "Twin").unwrap();
    assert_eq!(row.path, first.parent().unwrap());
    assert_eq!(row.path, engine.instance("Twin").unwrap());
    assert_eq!(row.uuid, read_config(&first).unwrap()["uuid"]);
    let editor = engine.for_editor(row);
    let change = || RenameInstance {
        name: "Edited".into(),
        rename_folder: false,
    };
    assert_eq!(editor.rename_instance(change()).unwrap(), "Twin");
    assert_eq!(read_config(&first).unwrap()["name"], "Edited");
    assert_eq!(fs::read(&second).unwrap(), prior);
    fs::rename(first, engine.home.join("held")).unwrap();
    assert!(editor.rename_instance(change()).is_err());
    assert_eq!(fs::read(&second).unwrap(), prior);
}

#[test]
fn dependency_checks_cover_unreadable_and_shadowed_copies() {
    for (folder, raw) in [
        (
            "instances/Broken",
            b"linkedInstances=Seed\nname=\xff\n".as_slice(),
        ),
        ("extra/Twin", b"name=Linked\nlinkedInstances=Seed\n"),
    ] {
        let (_temp, engine) = multiple_roots();
        make(&engine, "instances/Twin", b"name=First\n");
        let other = make(&engine, folder, raw);
        let rows = list(&engine);
        let row = rows.instances.iter().find(|row| row.id == "Seed").unwrap();
        let cfg = row.path.join("instance.cfg");
        let prior = fs::read(&cfg).unwrap();
        let editor = engine.for_editor(row);
        assert!(
            engine.check_dependents("Seed").is_err(),
            "unverified {folder}"
        );
        assert!(
            editor
                .rename_instance(RenameInstance {
                    name: "Renamed".into(),
                    rename_folder: true
                })
                .is_err()
        );
        assert!(editor.instances_remove(None).is_err());
        assert_eq!(fs::read(&cfg).unwrap(), prior);
        assert_eq!(fs::read(&other).unwrap(), raw);
        assert!(!engine.data.join("instances/Renamed").exists());
        fs::write(&other, "name=No links\n").unwrap();
        assert!(engine.check_dependents("Seed").is_ok());
    }
}

#[test]
fn existing_folder_spelling_is_resolved_for_edit_and_creation_without_rewriting_settings() {
    let (_temp, engine) = multiple_roots();
    let primary = engine.data.join("instances");
    let extra = engine.data.join("extra");
    if !engine.data.join("INSTANCES").exists() {
        return;
    }
    let mut global = engine.global().unwrap();
    global.insert("InstanceDir".into(), "INSTANCES".into());
    global.insert(
        "AdditionalInstanceDirs".into(),
        r#"["instances","EXTRA"]"#.into(),
    );
    global.insert(
        "LastUsedInstDirForNewInstance".into(),
        engine.data.join("EXTRA").to_str().unwrap().into(),
    );
    let settings = engine.data.join("sheeplauncher.cfg");
    write_config(&settings, &global).unwrap();
    let saved = fs::read(&settings).unwrap();
    assert_eq!(engine.roots().unwrap(), [primary.clone(), extra.clone()]);
    let rows = list(&engine);
    let row = &rows.instances[0];
    assert_eq!(row.path, primary.join("Seed"));
    assert!(!row.locked);
    assert_eq!(engine.instance("Seed").unwrap(), row.path);
    engine
        .for_editor(row)
        .rename_instance(RenameInstance {
            name: "Updated".into(),
            rename_folder: false,
        })
        .unwrap();
    assert_eq!(list(&engine).instances[0].name, "Updated");
    let choices = engine.instances_creation_roots(()).unwrap();
    assert_eq!(choices.roots.len(), 2);
    assert_eq!(choices.last_used, extra.to_str().unwrap());
    assert_eq!(fs::read(&settings).unwrap(), saved);
}

#[test]
fn vanished_and_replaced_configurations_cannot_receive_an_old_uuid_repair() {
    let (_temp, engine) = fixture();
    let path = engine.data.join("instances/Seed");
    let file = path.join("instance.cfg");
    let mut config = instance_config(&path).unwrap();
    let folder = directory_identity(&path).unwrap();
    fs::rename(&file, engine.home.join("old")).unwrap();
    assert!(instance_config(&path).is_err());
    assert!(!file.exists());
    fs::write(&file, "name=Replacement\n").unwrap();
    assert!(
        engine
            .ensure_uuid("Seed", &path, folder, &mut config)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "name=Replacement\n");
    fs::rename(&path, engine.home.join("held")).unwrap();
    fs::create_dir(&path).unwrap();
    fs::copy(engine.home.join("old"), &file).unwrap();
    assert!(
        engine
            .ensure_uuid("Seed", &path, folder, &mut config)
            .is_err()
    );
    assert_eq!(
        fs::read(&file).unwrap(),
        fs::read(engine.home.join("old")).unwrap()
    );
}

#[cfg(target_os = "macos")]
#[test]
fn shortcuts_require_a_unique_physical_uuid_even_for_identical_folder_names() {
    let (_temp, engine) = multiple_roots();
    let uuid = "0123456789abcdef0123456789abcdef";
    let original = format!("name=First\nuuid={uuid}\n");
    let first = make(&engine, "instances/Twin", original.as_bytes());
    let duplicate = format!("name=Second\nuuid={}\n", uuid.to_ascii_uppercase());
    let second = make(&engine, "extra/Twin", duplicate.as_bytes());
    let request = |id: &str| crate::ShortcutRequest {
        instance_id: id.into(),
        name: "Twin".into(),
        destination: crate::ShortcutDestination::Other(engine.home.clone()),
        icon: None,
        quick_play: None,
        profile_id: None,
    };
    let library = list(&engine);
    let row = library
        .instances
        .iter()
        .find(|row| row.id == "Twin")
        .unwrap();
    assert_eq!(row.path, first.parent().unwrap());
    assert!(row.ambiguous_uuid);
    assert_eq!(
        engine.instances_shortcut(request("Twin")).unwrap_err(),
        "More than one instance has this shortcut ID."
    );
    assert!(!engine.home.join("Twin.app").exists());
    assert_eq!(fs::read_to_string(&first).unwrap(), original);
    assert_eq!(fs::read_to_string(&second).unwrap(), duplicate);

    fs::write(
        &second,
        "name=Second\nuuid=1123456789abcdef0123456789abcdef\n",
    )
    .unwrap();
    let library = list(&engine);
    let row = library
        .instances
        .iter()
        .find(|row| row.id == "Twin")
        .unwrap();
    assert_eq!(row.path, first.parent().unwrap());
    assert!(!row.ambiguous_uuid);
    let app = engine.instances_shortcut(request("Twin")).unwrap();
    let script = fs::read_to_string(app.join("Contents/MacOS/Run.command")).unwrap();
    assert!(script.contains(uuid));
    let registered = fs::read(&first).unwrap();
    let different = fs::read(&second).unwrap();
    fs::write(&second, &registered).unwrap();
    let editor = engine.for_editor(row);
    assert_eq!(
        editor.instances_remove(None).err().unwrap(),
        "More than one instance has this shortcut ID."
    );
    assert_eq!(fs::read(&first).unwrap(), registered);
    assert_eq!(fs::read(&second).unwrap(), registered);
    assert_eq!(
        fs::read_to_string(app.join("Contents/MacOS/Run.command")).unwrap(),
        script
    );
    fs::write(&second, different).unwrap();
    fs::rename(first.parent().unwrap(), engine.data.join("instances/Moved")).unwrap();
    let library = list(&engine);
    let row = library
        .instances
        .iter()
        .find(|row| row.uuid == uuid)
        .unwrap();
    assert!(!row.ambiguous_uuid);
    assert_eq!(row.id, "Moved");
}

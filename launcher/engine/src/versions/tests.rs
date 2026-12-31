use super::*;
use crate::platform_fs::symlink;
use ComponentEdit::*;
use std::io::Write;
use tempfile::TempDir;
use zip::{ZipWriter, write::SimpleFileOptions};

struct Fixture {
    engine: Engine,
    editor: Engine,
    root: PathBuf,
    _temp: TempDir,
}

const FORGE: &str = "net.minecraftforge";
const FABRIC: &str = "net.fabricmc.fabric-loader";

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(base.join("data"), base.clone()).unwrap();
        let root = engine.data.join("instances/Seed");
        fs::create_dir_all(root.join("minecraft")).unwrap();
        fs::write(
            root.join("instance.cfg"),
            "InstanceType=OneSix\nname=Seed\n",
        )
        .unwrap();
        let data = json!({"formatVersion":1,"vendorData":{"keep":true},"components":[
            {"uid":MC,"version":"1.20.1","important":true},
            {"uid":FORGE,"version":"47.2.0","cachedName":"Forge","cachedRequires":[{"uid":MC,"equals":"1.20.1"}]}
        ]});
        fs::write(root.join("mmc-pack.json"), data.to_string()).unwrap();
        let editor = engine.for_editor(&engine.load_library().unwrap().instances[0]);
        Self {
            engine,
            editor,
            root,
            _temp: temp,
        }
    }
    fn open(&self) -> Reply<ComponentProfile> {
        self.editor.instances_versions(())
    }
    fn update(&self, edit: ComponentEdit) -> Reply<ComponentProfile> {
        self.apply(self.open()?.revision, edit)
    }
    fn apply(&self, revision: ComponentRevision, edit: ComponentEdit) -> Reply<ComponentProfile> {
        self.editor
            .instances_versions_update(ComponentUpdate::Edit { revision, edit })
    }
    fn reload(&self) -> Reply<ComponentProfile> {
        self.editor
            .instances_versions_update(ComponentUpdate::Reload)
    }
    fn set(&self, uid: &str, version: &str) -> Reply<ComponentProfile> {
        self.update(SetVersion {
            uid: uid.into(),
            version: version.into(),
        })
    }
    fn seed_minecraft_change(&self) {
        fs::write(
            self.engine.data.join("sheeplauncher.cfg"),
            "MetaURLOverride=http://127.0.0.1:1/\nAutomaticJavaSwitch=true\n",
        )
        .unwrap();
        let config = self.root.join("instance.cfg");
        let mut settings = crate::read_config(&config).unwrap();
        for (key, value) in [
            ("UseLatestMinecraftVersion", "true"),
            ("AutomaticJava", "true"),
            ("OverrideJavaLocation", "true"),
            ("JavaPath", "local-java"),
            ("VendorSetting", "keep"),
        ] {
            settings.insert(key.into(), value.into());
        }
        crate::write_config(&config, &settings).unwrap();
        self.catalog(
            MC,
            json!([
                {"version":"1.20.1","type":"release","releaseTime":"2023-01-01T00:00:00Z"},
                {"version":"1.21.1","type":"release","releaseTime":"2024-01-01T00:00:00Z"}
            ]),
        );
    }

    fn change_minecraft(&self, automatic: bool) -> Reply<()> {
        if automatic {
            self.engine
                .update_latest_minecraft(&self.root, true)
                .map(|changed| assert!(changed))
        } else {
            self.set(MC, "1.21.1")
                .map(|profile| assert!(profile.warning.is_none()))
        }
    }

    fn profile(&self) -> Value {
        serde_json::from_slice(&fs::read(self.root.join("mmc-pack.json")).unwrap()).unwrap()
    }
    fn catalog(&self, uid: &str, data: Value) {
        let dir = self.engine.data.join("meta").join(uid);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("index.json"),
            json!({"formatVersion":1,"uid":uid,"versions":data}).to_string(),
        )
        .unwrap();
    }

    fn metadata(&self, uid: &str, version: &str, requires: Value) {
        let folder = self.engine.data.join("meta").join(uid);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join(format!("{version}.json")),
            json!({"formatVersion":1,"uid":uid,"version":version,"requires":requires}).to_string(),
        )
        .unwrap();
    }
}

#[test]
fn changing_minecraft_resets_mixed_case_automatic_java_but_keeps_a_manual_override() {
    for (switch, automatic, keep) in [
        ("TRUE", "True", false),
        ("true", "false", true),
        ("False", "TRUE", true),
    ] {
        let f = Fixture::new();
        let global = crate::Config::from([("AutomaticJavaSwitch".into(), switch.into())]);
        crate::write_config(&f.engine.data.join("sheeplauncher.cfg"), &global).unwrap();
        let path = f.root.join("instance.cfg");
        let mut local = crate::read_config(&path).unwrap();
        for (key, value) in [
            ("UseLatestMinecraftVersion", "True"),
            ("OverrideJavaLocation", "TRUE"),
            ("AutomaticJava", automatic),
            ("JavaPath", "local-java"),
        ] {
            local.insert(key.into(), value.into());
        }
        crate::write_config(&path, &local).unwrap();
        let instance = f.editor.locked_instance("Seed").unwrap();
        let mut profile = Profile::load(&f.editor, &f.root, None).unwrap();
        profile.save_minecraft(&f.editor, &instance).unwrap();
        let saved = crate::read_config(&path).unwrap();
        assert_eq!(saved["UseLatestMinecraftVersion"], "false");
        assert_eq!(crate::settings::flag(&saved, "OverrideJavaLocation"), keep);
        assert_eq!(saved["JavaPath"], if keep { "local-java" } else { "" });
    }
}

#[test]
fn changing_minecraft_preserves_same_uuid_edits_made_during_selection() {
    let f = Fixture::new();
    let path = f.root.join("instance.cfg");
    let mut local = crate::read_config(&path).unwrap();
    local.insert("uuid".into(), uuid::Uuid::new_v4().to_string());
    crate::write_config(&path, &local).unwrap();
    let editor = f
        .engine
        .for_editor(&f.engine.load_library().unwrap().instances[0]);
    let locked = editor.locked_instance("Seed").unwrap();
    let mut profile = Profile::load(&editor, &f.root, None).unwrap();
    profile.rows[0]["version"] = json!("1.21.1");
    local.insert("UseLatestMinecraftVersion".into(), "true".into());
    local.insert("VendorSetting".into(), "external".into());
    local.insert("JavaPath".into(), "manual-java".into());
    local.insert("OverrideJavaLocation".into(), "true".into());
    local.insert("AutomaticJava".into(), "false".into());
    crate::write_config(&path, &local).unwrap();
    let _mutation = editor.library_mutation().unwrap();
    profile.save_minecraft(&editor, &locked).unwrap();
    let saved = crate::read_config(&path).unwrap();
    assert_eq!(saved["uuid"], local["uuid"]);
    assert_eq!(saved["VendorSetting"], "external");
    assert_eq!(saved["JavaPath"], "manual-java");
    assert_eq!(saved["OverrideJavaLocation"], "true");
    assert_eq!(saved["UseLatestMinecraftVersion"], "false");
    assert_eq!(f.profile()["components"][0]["version"], "1.21.1");
}

#[test]
fn new_overrides_invalidate_version_selection_after_metadata_lookup() {
    let f = Fixture::new();
    let patches = f.root.join("patches");
    fs::create_dir(&patches).unwrap();
    let profile = Profile::load(&f.editor, &f.root, None).unwrap();
    for uid in [MC, FORGE, FABRIC] {
        let file = patches.join(format!("{uid}.json"));
        let target = if uid == FABRIC { FABRIC } else { MC };
        profile.recheck_selection(target).unwrap();
        fs::write(&file, b"{}").unwrap();
        assert_eq!(profile.recheck_selection(target).unwrap_err(), CHANGED);
        fs::remove_file(file).unwrap();
    }
}

#[test]
fn failed_minecraft_settings_encoding_leaves_both_files_unchanged() {
    let f = Fixture::new();
    let path = f.root.join("instance.cfg");
    let mut config = fs::read(&path).unwrap();
    config.extend_from_slice(b"\nUseLatestMinecraftVersion=true\ninvalid[key]=1\n");
    fs::write(&path, &config).unwrap();
    let pack = f.root.join("mmc-pack.json");
    let original = fs::read(&pack).unwrap();
    let locked = f.editor.locked_instance("Seed").unwrap();
    let mut profile = Profile::load(&f.editor, &f.root, None).unwrap();
    profile.rows[0]["version"] = json!("1.21.1");
    assert!(profile.save_minecraft(&f.editor, &locked).is_err());
    assert_eq!(fs::read(path).unwrap(), config);
    assert_eq!(fs::read(pack).unwrap(), original);
}

#[test]
fn failed_minecraft_settings_publication_restores_original_pack_and_keeps_external_config() {
    let f = Fixture::new();
    let directory =
        crate::storage::documents::Directory::open(&f.root, CHANGED, BAD_PROFILE).unwrap();
    let pack = directory.read("mmc-pack.json").unwrap().unwrap();
    let config = directory.read("instance.cfg").unwrap().unwrap();
    let mut profile = Profile::load(&f.editor, &f.root, None).unwrap();
    profile.rows[0]["version"] = json!("1.21.1");
    let new_pack = directory.stage(profile.encoded().unwrap()).unwrap();
    let new_config = directory
        .stage(b"UseLatestMinecraftVersion=false\n".to_vec())
        .unwrap();
    let external = b"InstanceType=OneSix\nname=External\nUseLatestMinecraftVersion=true\n";
    fs::write(f.root.join("instance.cfg"), external).unwrap();
    assert!(
        selection::publish_minecraft(&directory, &pack, &config, new_pack, new_config).is_err()
    );
    assert_eq!(fs::read(f.root.join("mmc-pack.json")).unwrap(), pack.bytes);
    assert_eq!(fs::read(f.root.join("instance.cfg")).unwrap(), external);
}

#[test]
fn changing_minecraft_updates_linked_stock_components_and_keeps_explicit_choices() {
    let f = Fixture::new();
    let release = "2024-01-01T00:00:00Z";
    f.catalog(
        MC,
        json!([
            {"version":"1.20.1","releaseTime":release},
            {"version":"1.21.1","releaseTime":release}
        ]),
    );
    let linked = |version| json!([{"uid":MC,"equals":version}]);
    f.catalog(
        FORGE,
        json!([
            {"version":"47.2.0","releaseTime":release,"requires":linked("1.20.1")},
            {"version":"52.0.0","releaseTime":release,"requires":linked("1.21.1"),"recommended":true},
            {"version":"52.1.0","releaseTime":"2025-01-01T00:00:00Z","requires":linked("1.21.1")}
        ]),
    );
    for (version, minecraft) in [("47.2.0", "1.20.1"), ("52.0.0", "1.21.1")] {
        f.metadata(FORGE, version, linked(minecraft));
    }
    for (version, suggested) in [("1.20.1", "1"), ("1.21.1", "2")] {
        let mut requires = json!([
            {"uid":"com.mojang.logging","suggests":suggested},
            {"uid":"qa.local","suggests":suggested},
            {"uid":"qa.manual","suggests":suggested},
            {"uid":"qa.explicit","suggests":suggested}
        ]);
        if version == "1.20.1" {
            requires
                .as_array_mut()
                .unwrap()
                .push(json!({"uid":"qa.retired","equals":"1"}));
        }
        f.metadata(MC, version, requires);
        f.metadata("com.mojang.logging", suggested, linked(version));
    }
    for uid in ["qa.retired", "qa.manual", "qa.explicit"] {
        f.metadata(uid, "1", json!([]));
    }
    f.metadata("qa.manual", "custom", json!([]));
    let patch = f.root.join("patches/qa.local.json");
    fs::create_dir_all(patch.parent().unwrap()).unwrap();
    let local = json!({"uid":"qa.local","version":"1"}).to_string();
    fs::write(&patch, &local).unwrap();
    let mut manifest = f.profile();
    manifest["components"].as_array_mut().unwrap().extend([
        json!({"uid":"qa.local","version":"1","dependencyOnly":true}),
        json!({"uid":"qa.manual","version":"custom","dependencyOnly":true}),
        json!({"uid":"qa.explicit","version":"1"}),
    ]);
    fs::write(f.root.join("mmc-pack.json"), manifest.to_string()).unwrap();
    f.reload().unwrap();
    assert!(f.set(MC, "1.21.1").is_err());
    f.update(Disable(FORGE.into())).unwrap();
    let result = f.set(MC, "1.21.1").unwrap();
    assert!(result.warning.is_none(), "{:?}", result.warning);
    let saved = f.profile();
    let rows = array(&saved["components"]);
    let row = |uid| rows.iter().find(|row| row["uid"] == uid).unwrap();
    assert_eq!(row(FORGE)["version"], "52.0.0");
    assert_eq!(row(FORGE)["disabled"], true);
    assert_eq!(row("com.mojang.logging")["version"], "2");
    assert_eq!(row("qa.manual")["version"], "custom");
    assert_eq!(row("qa.explicit")["version"], "1");
    assert_eq!(row("qa.local")["version"], "1");
    assert_eq!(fs::read_to_string(patch).unwrap(), local);
    assert!(!rows.iter().any(|row| row["uid"] == "qa.retired"));
    let profile = f.engine.profile(&f.root, true).unwrap();
    assert!(!profile.components.iter().any(|row| row["uid"] == FORGE));
    assert_eq!(profile.minecraft["version"], "1.21.1");
    assert_eq!(f.profile(), saved);
}

#[test]
fn missing_minecraft_metadata_preserves_disabled_forge_until_retry() {
    for automatic in [false, true] {
        let f = Fixture::new();
        f.seed_minecraft_change();
        let pack = f.root.join("mmc-pack.json");
        let config = f.root.join("instance.cfg");
        let mut manifest = f.profile();
        manifest["components"][1]["disabled"] = json!(true);
        fs::write(&pack, manifest.to_string()).unwrap();
        let linked = |version| json!([{"uid":MC,"equals":version}]);
        f.catalog(
            FORGE,
            json!([
                {"version":"47.2.0","releaseTime":"2023-01-01T00:00:00Z","requires":linked("1.20.1")},
                {"version":"52.0.0","releaseTime":"2024-01-01T00:00:00Z","requires":linked("1.21.1")}
            ]),
        );
        f.metadata(FORGE, "47.2.0", linked("1.20.1"));
        f.metadata(FORGE, "52.0.0", linked("1.21.1"));
        f.metadata(MC, "1.20.1", json!([]));
        assert!(f.reload().unwrap().warning.is_none());
        let original = fs::read(&pack).unwrap();
        let original_config = fs::read(&config).unwrap();
        let before = f.open().unwrap();
        assert_eq!(before.components.len(), 2);
        assert!(!before.components[1].enabled);

        assert!(f.change_minecraft(automatic).is_err());
        assert_eq!(fs::read(&pack).unwrap(), original);
        assert_eq!(fs::read(&config).unwrap(), original_config);
        assert_eq!(f.open().unwrap(), before);

        f.metadata(MC, "1.21.1", json!([]));
        f.change_minecraft(automatic).unwrap();
        let saved = f.profile();
        assert_eq!(saved["components"][0]["version"], "1.21.1");
        assert_eq!(saved["components"][1]["version"], "52.0.0");
        assert_eq!(saved["components"][1]["disabled"], true);
        assert_eq!(saved["vendorData"]["keep"], true);
        let profile = f.engine.profile(&f.root, true).unwrap();
        assert_eq!(profile.minecraft["version"], "1.21.1");
        assert_eq!(profile.components.len(), 1);
        assert_eq!(f.profile(), saved);
        if automatic {
            assert_eq!(fs::read(&config).unwrap(), original_config);
        } else {
            let settings = crate::read_config(&config).unwrap();
            assert_eq!(settings["UseLatestMinecraftVersion"], "false");
            assert_eq!(settings["VendorSetting"], "keep");
        }
    }
}

#[test]
fn linked_migration_uses_the_latest_compatible_build_without_cached_requirements() {
    let f = Fixture::new();
    let mut manifest = f.profile();
    let rows = manifest["components"].as_array_mut().unwrap();
    rows[0]["cachedVersion"] = json!("1.20.1");
    rows[0]["version"] = json!("1.21.1");
    rows[1]["disabled"] = json!(true);
    rows[1].as_object_mut().unwrap().remove("cachedRequires");
    rows.push(json!({"uid":"qa.shared","version":"1","dependencyOnly":true}));
    fs::write(f.root.join("mmc-pack.json"), manifest.to_string()).unwrap();
    let linked = |version| json!([{"uid":MC,"equals":version}]);
    f.catalog(
        FORGE,
        json!([
            {"version":"52.0.0","releaseTime":"2024-01-01T00:00:00Z","requires":linked("1.21.1")},
            {"version":"52.1.0","releaseTime":"2025-01-01T00:00:00Z","requires":linked("1.21.1")},
            {"version":"47.3.0","releaseTime":"2026-01-01T00:00:00Z","requires":linked("1.20.1"),"recommended":true}
        ]),
    );
    f.metadata(FORGE, "47.2.0", linked("1.20.1"));
    f.metadata(FORGE, "52.1.0", linked("1.21.1"));
    for (version, suggested) in [("1.20.1", "1"), ("1.21.1", "2")] {
        f.metadata(
            MC,
            version,
            json!([{"uid":"qa.shared","suggests":suggested}]),
        );
        f.metadata("qa.shared", suggested, linked(version));
    }
    let saved = f.engine.resolve_profile(&f.root, true).unwrap();
    assert_eq!(saved["components"][1]["version"], "52.1.0");
    assert_eq!(saved["components"][1]["disabled"], true);
    assert_eq!(saved["components"][2]["version"], "2");
    assert_eq!(f.engine.resolve_profile(&f.root, true).unwrap(), saved);
}

#[test]
fn local_pack_ids_do_not_enable_curseforge_links() {
    let f = Fixture::new();
    let config = fs::read_to_string(f.root.join("instance.cfg")).unwrap();
    for (kind, id, project, url) in [
        (
            "modrinth",
            "Ab_c-1",
            Some("Ab_c-1"),
            Some("https://modrinth.com/modpack/Ab_c-1"),
        ),
        ("flame", "12345", Some("12345"), None),
        ("flame", "../42", None, None),
        ("modrinth", "a/b", None, None),
    ] {
        fs::write(f.root.join("instance.cfg"), format!("{config}\nManagedPack=true\nManagedPackType={kind}\nManagedPackID={id}\nManagedPackVersionID={id}\nManagedPackName=Sample\nManagedPackVersionName=1.0\n")).unwrap();
        let pack = f.open().unwrap().pack.unwrap();
        assert_eq!(pack.platform, kind);
        assert_eq!(pack.name, "Sample");
        assert_eq!(pack.version, "1.0");
        assert_eq!(pack.project.as_deref(), project);
        assert_eq!(pack.version_id.as_deref(), project);
        assert_eq!(pack.homepage.as_deref(), url);
    }
}

#[test]
fn version_page_filters_new_loader_choices_but_keeps_installed_loaders() {
    let f = Fixture::new();
    let quilt = "org.quiltmc.quilt-loader";
    for (base, compatible) in [
        ("1.14-pre1", false),
        ("1.14", true),
        ("1.20-pre1", true),
        ("24w14a", true),
    ] {
        for installed in [false, true] {
            let mut rows = vec![json!({"uid":MC,"version":base,"important":true})];
            if installed {
                rows.push(json!({"uid":FABRIC,"version":"0.16.14","disabled":true}));
            }
            let pack = json!({"formatVersion":1,"components":rows});
            fs::write(f.root.join("mmc-pack.json"), pack.to_string()).unwrap();
            let result = f.open().unwrap();
            let offers = |uid: &str| result.loaders.iter().any(|loader| loader.uid == uid);
            assert_eq!(offers(FABRIC), compatible || installed);
            assert_eq!(offers(quilt), compatible);
            assert!(offers(FORGE));
            assert_eq!(f.profile(), pack);
        }
    }
}

#[test]
fn edits_persist_and_never_overwrite_a_changed_or_invalid_profile() {
    let f = Fixture::new();
    let rows = f.open().unwrap();
    let mc = &rows.components[0];
    assert_eq!(mc.problems[0].description, "Patch is not loaded yet.");
    assert_eq!(mc.name, "Minecraft");
    assert!(!mc.removable);
    let original = f.profile();
    for edit in [Disable(MC.into()), Remove(MC.into()), MoveUp(MC.into())] {
        assert!(f.update(edit).is_err());
    }
    assert_eq!(f.profile(), original);
    for (edit, first) in [
        (MoveUp(FORGE.into()), FORGE),
        (MoveDown(FORGE.into()), MC),
        (
            Move {
                uid: FORGE.into(),
                target: MC.into(),
            },
            FORGE,
        ),
    ] {
        f.update(edit).unwrap();
        assert_eq!(f.profile()["components"][0]["uid"], first);
    }
    f.update(Disable(FORGE.into())).unwrap();
    assert!(!f.open().unwrap().components[0].enabled);
    f.update(Enable(FORGE.into())).unwrap();
    assert!(f.profile()["components"][0].get("disabled").is_none());
    assert_eq!(f.profile()["vendorData"]["keep"], true);
    let profile = f.root.join("mmc-pack.json");
    let revision = f.open().unwrap().revision;
    fs::write(&profile, original.to_string()).unwrap();
    assert_ne!(f.open().unwrap().revision, revision);
    assert_eq!(
        f.apply(revision, Remove(FORGE.into())).unwrap_err(),
        CHANGED
    );
    assert_eq!(f.profile(), original);
    for invalid in [
        "{",
        "{}",
        "{\"formatVersion\":1,\"components\":[{\"uid\":false}]}",
    ] {
        fs::write(&profile, invalid).unwrap();
        assert_eq!(f.open().unwrap_err(), BAD_PROFILE);
        assert!(f.update(Remove(FORGE.into())).is_err());
        assert_eq!(fs::read_to_string(&profile).unwrap(), invalid);
    }
}

#[test]
fn custom_patch_import_keeps_exact_bytes_and_rejects_unsafe_references() {
    let f = Fixture::new();
    let file = f.engine.home.join("patch.json");
    let original = f.profile();
    let import = || f.update(ImportJson(file.clone()));
    for patch in [
        json!({"uid":MC}),
        json!({"uid":"../escape"}),
        json!({"uid":"local.test","libraries":[{"name":"vendor:unsafe:1","path":"../file"}]}),
        json!({"uid":"local.test","libraries":[{"name":"vendor:unsafe:1","url":"file:///input"}]}),
        json!({"uid":"local.test","tweakers":[]}),
    ] {
        fs::write(&file, patch.to_string()).unwrap();
        assert!(import().is_err(), "{patch}");
        assert_eq!(f.profile(), original);
    }
    let body = b"{ \"uid\": \"local.test\", \"version\": \"1\", \"name\": \"Fixture\" }\n";
    fs::write(&file, body).unwrap();
    import().unwrap();
    let target = f.root.join("patches/local.test.json");
    assert_eq!(fs::read(&target).unwrap(), body);
    assert!(import().is_err());
    f.update(Remove("local.test".into())).unwrap();
    assert!(!target.exists());
    assert_eq!(f.profile(), original);
    symlink(&file, &target).unwrap();
    assert!(import().is_err());
    assert_eq!(fs::read(&file).unwrap(), body);
}

#[test]
fn reject_invalid_component_arguments_before_saving_or_launching() {
    let f = Fixture::new();
    let source = f.engine.home.join("args.json");
    let original = f.profile();
    let target = f.root.join("patches/local.args.json");
    let mut patch = json!({"formatVersion":1,"uid":"local.args","name":"Arguments","version":"1"});
    for key in ["+jvmArgs", "+traits", "+tweakers"] {
        for invalid in [json!("-Dtest=true"), json!([42]), json!(null)] {
            patch[key] = invalid;
            fs::write(&source, patch.to_string()).unwrap();
            assert!(f.update(ImportJson(source.clone())).is_err());
            assert_eq!(f.profile(), original);
            assert!(!target.exists());
            assert_eq!(problems(&patch)[0].severity, ProblemSeverity::Error);
        }
        patch[key] = json!([]);
    }
    for (key, value) in [
        ("compatibleJavaMajors", json!(["17"])),
        ("compatibleJavaMajors", json!([17.5])),
        ("+jarMods", json!([false])),
        ("+agents", json!([null])),
    ] {
        patch[key] = value;
        fs::write(&source, patch.to_string()).unwrap();
        assert!(f.update(ImportJson(source.clone())).is_err());
        assert_eq!(f.profile(), original);
        assert!(!target.exists());
        assert_eq!(problems(&patch)[0].severity, ProblemSeverity::Error);
        patch[key] = json!([]);
    }
    patch["compatibleJavaMajors"] = json!([17, 21]);
    patch["+jvmArgs"] = json!(["-Dtest=true"]);
    fs::write(&source, patch.to_string()).unwrap();
    f.update(ImportJson(source.clone())).unwrap();
    assert_eq!(fs::read(&source).unwrap(), fs::read(target).unwrap());
}

#[test]
fn invalid_component_relationships_leave_pack_and_patches_unchanged() {
    let f = Fixture::new();
    let file = f.engine.home.join("patch.json");
    let profile = f.root.join("mmc-pack.json");
    let original = fs::read(&profile).unwrap();
    for key in ["requires", "conflicts"] {
        for relation in [
            json!(null),
            json!({}),
            json!({"uid":""}),
            json!({"uid":MC,"equals":1}),
            json!({"uid":MC,"suggests":false}),
        ] {
            let patch = json!({"formatVersion":1, "uid":"qa.bad", "name":"Bad", "version":"1",
                key:[{"uid":"qa.first"}, relation]});
            fs::write(&file, patch.to_string()).unwrap();
            let error = f.update(ImportJson(file.clone())).err().unwrap();
            assert_eq!(fs::read(&profile).unwrap(), original, "{patch}: {error}");
            assert!(!f.root.join("patches/qa.bad.json").exists());
            assert_eq!(fs::read_to_string(&file).unwrap(), patch.to_string());
            assert!(f.open().is_ok());
        }
    }
}

#[test]
fn bad_catalog_relationships_do_not_poison_the_profile_on_selection_or_reload() {
    let f = Fixture::new();
    let original = fs::read(f.root.join("mmc-pack.json")).unwrap();
    f.catalog(
        FORGE,
        json!([{"version":"47.3.0","releaseTime":"2024-01-01T00:00:00Z",
        "requires":[{"uid":MC,"equals":"1.20.1"}], "conflicts":[{"uid":FABRIC,"suggests":false}]}]),
    );
    assert!(f.set(FORGE, "47.3.0").is_err());
    assert_eq!(fs::read(f.root.join("mmc-pack.json")).unwrap(), original);
    f.metadata(MC, "1.20.1", json!([]));
    f.metadata(FORGE, "47.2.0", json!([{"uid":MC,"equals":false}]));
    assert!(f.engine.resolve_profile(&f.root, true).is_err());
    assert_eq!(fs::read(f.root.join("mmc-pack.json")).unwrap(), original);
    assert!(f.open().is_ok());
}

#[test]
fn adding_components_cannot_leave_an_unreadable_profile() {
    let f = Fixture::new();
    let profile = f.root.join("mmc-pack.json");
    let add = || {
        f.update(AddEmpty {
            uid: "qa.extra".into(),
            name: "Extra".into(),
        })
    };
    let mut components = vec![json!({"uid":MC,"version":"1.20.1","important":true})];
    for index in 1..MAX_COMPONENTS {
        components.push(json!({"uid":format!("qa.component{index}"),"version":"1"}));
    }
    let bytes = json!({"formatVersion":1,"components":components}).to_string();
    fs::write(&profile, &bytes).unwrap();
    assert!(add().is_err());
    assert_eq!(fs::read_to_string(&profile).unwrap(), bytes);
    assert!(!f.root.join("patches/qa.extra.json").exists());
    let mut doc =
        json!({"formatVersion":1,"components":[{"uid":MC,"version":"1.20.1"}],"extra":""});
    let size = MAX_PACK as usize - doc.to_string().len();
    doc["extra"] = Value::String("a".repeat(size));
    fs::write(&profile, doc.to_string()).unwrap();
    assert_eq!(fs::metadata(&profile).unwrap().len(), MAX_PACK);
    assert!(add().is_err());
    assert_eq!(f.profile(), doc);
    assert!(!f.root.join("patches/qa.extra.json").exists());
}

#[test]
fn local_components_cannot_claim_uninstalled_catalog_ids() {
    let f = Fixture::new();
    let file = f.engine.home.join("patch.json");
    let original = f.profile();
    f.catalog("org.lwjgl3", json!([]));
    fs::write(
        f.engine.data.join("meta/index.json"),
        json!({"formatVersion":1,"packages":[{"uid":"org.lwjgl"}]}).to_string(),
    )
    .unwrap();
    for uid in [
        "org.lwjgl",
        "Org.Lwjgl",
        "org.lwjgl3",
        "Org.Lwjgl3",
        "qa.bad.",
    ] {
        fs::write(
            &file,
            json!({"uid":uid,"version":"1","name":"Test"}).to_string(),
        )
        .unwrap();
        for edit in [
            AddEmpty {
                uid: uid.into(),
                name: "Test".into(),
            },
            ImportJson(file.clone()),
        ] {
            assert!(f.update(edit).is_err(), "{uid}");
            assert_eq!(f.profile(), original);
            assert!(!f.root.join(format!("patches/{uid}.json")).exists());
        }
    }
    f.update(AddEmpty {
        uid: "qa.test".into(),
        name: "Test".into(),
    })
    .unwrap();
}

#[test]
fn loader_catalog_matches_displayed_minecraft_version_before_reload() {
    let f = Fixture::new();
    let mut manifest = f.profile();
    manifest["components"][0]["cachedVersion"] = json!("1.20.1");
    manifest["components"][0]["version"] = json!("1.21.1");
    fs::write(f.root.join("mmc-pack.json"), manifest.to_string()).unwrap();
    let linked = |version| json!([{"uid":MC,"equals":version}]);
    f.catalog(
        FORGE,
        json!([
            {"version":"52.1.0","releaseTime":"2025-01-01T00:00:00Z","requires":linked("1.21.1")},
            {"version":"47.3.0","releaseTime":"2026-01-01T00:00:00Z","requires":linked("1.20.1")}
        ]),
    );
    assert_eq!(f.open().unwrap().components[0].version, "1.20.1");
    let catalog = f
        .editor
        .instances_versions_catalog((FORGE.into(), false))
        .unwrap();
    assert_eq!(catalog.choices.len(), 1);
    assert_eq!(catalog.choices[0].version, "47.3.0");
    assert!(f.set(FORGE, "52.1.0").is_err());
    assert_eq!(f.engine.minecraft_version(&f.root).unwrap(), "1.21.1");
    assert_eq!(f.profile(), manifest);
}

#[test]
fn lwjgl_respects_saved_requirements_even_with_cached_metadata() {
    let f = Fixture::new();
    let uid = "org.lwjgl3";
    f.catalog(
        uid,
        json!([
            {"version":"3.3.1","releaseTime":"2024-01-01T00:00:00Z"},
            {"version":"3.3.2","releaseTime":"2024-01-02T00:00:00Z"}
        ]),
    );
    f.metadata(MC, "1.20.1", json!([{"uid":uid,"suggests":"3.3.1"}]));
    for (requires, expected) in [
        (json!([]), None),
        (json!([{"uid":"qa.unrelated","suggests":"3.3.2"}]), None),
        (
            json!([{"uid":uid,"equals":"missing","suggests":"3.3.1"}]),
            None,
        ),
        (
            json!([{"uid":uid,"equals":"missing"},{"uid":uid,"suggests":"3.3.2"}]),
            None,
        ),
        (
            json!([{"uid":uid,"equals":"3.3.2","suggests":"3.3.1"}]),
            Some("3.3.2"),
        ),
        (
            json!([{"uid":uid,"equals":"","suggests":"3.3.2"}]),
            Some("3.3.2"),
        ),
    ] {
        let manifest = json!({"formatVersion":1,"components":[
            {"uid":MC,"version":"1.20.1","important":true,"cachedRequires":requires},
            {"uid":uid,"version":"3.3.1","dependencyOnly":true}
        ]});
        fs::write(f.root.join("mmc-pack.json"), manifest.to_string()).unwrap();
        let catalog = f
            .editor
            .instances_versions_catalog((uid.into(), false))
            .unwrap();
        assert_eq!(
            catalog.recommended_for_minecraft.as_deref(),
            expected,
            "{requires}"
        );
        assert_eq!(f.profile(), manifest);
    }
}

#[test]
fn failed_runtime_refresh_preserves_manual_choices_and_settings_until_retry() {
    const RUNTIME: &str = "org.lwjgl3";
    const MAPPING: &str = "net.fabricmc.intermediary";
    for automatic in [false, true] {
        let f = Fixture::new();
        f.seed_minecraft_change();
        let config = f.root.join("instance.cfg");
        f.catalog(
            RUNTIME,
            json!([{"version":"3.3.3","releaseTime":"2024-01-01T00:00:00Z"}]),
        );
        f.catalog(
            MAPPING,
            json!([{"version":"1.21.1","releaseTime":"2024-01-01T00:00:00Z"}]),
        );
        f.metadata(MC, "1.20.1", json!([{"uid":RUNTIME,"suggests":"3.3.1"}]));
        f.metadata(RUNTIME, "3.3.2", json!([]));
        f.metadata(MAPPING, "1.20.1-custom", json!([]));
        f.metadata(FABRIC, "1", json!([{"uid":MAPPING}]));
        let pack = f.root.join("mmc-pack.json");
        let mut manifest = f.profile();
        manifest["components"] = json!([
            {"uid":RUNTIME,"version":"3.3.2","dependencyOnly":true},
            {"uid":MC,"version":"1.20.1","important":true},
            {"uid":MAPPING,"version":"1.20.1-custom","dependencyOnly":true},
            {"uid":FABRIC,"version":"1"}
        ]);
        fs::write(&pack, manifest.to_string()).unwrap();
        assert!(f.reload().unwrap().warning.is_none());
        let original = fs::read(&pack).unwrap();
        let original_config = fs::read(&config).unwrap();
        let change = || f.change_minecraft(automatic);
        let expect_failure = || {
            let error = change().unwrap_err();
            assert_eq!(fs::read(&pack).unwrap(), original);
            assert_eq!(fs::read(&config).unwrap(), original_config);
            assert_eq!(f.open().unwrap().components[1].version, "1.20.1");
            error
        };
        expect_failure();
        f.metadata(MC, "1.21.1", json!([{"uid":RUNTIME,"suggests":"3.3.3"}]));
        expect_failure();
        f.metadata(RUNTIME, "3.3.3", json!([]));
        expect_failure();
        f.metadata(
            MAPPING,
            "1.21.1",
            json!([{"uid":"qa.missing","equals":"1"}]),
        );
        expect_failure();
        f.metadata(MAPPING, "1.21.1", json!([]));
        let patches = f.root.join("patches");
        fs::create_dir_all(&patches).unwrap();
        let patch = |uid: &str, requires: Value| {
            fs::write(
                patches.join(format!("{uid}.json")),
                json!({"uid":uid,"version":"1.0","requires":requires}).to_string(),
            )
            .unwrap();
        };
        patch("qa.alder", json!([]));
        patch("qa.birch", json!([{"uid":"qa.alder","equals":"9.0"}]));
        let mut conflicting = f.profile();
        conflicting["components"].as_array_mut().unwrap().extend([
            json!({"uid":"qa.alder","version":"1.0"}),
            json!({"uid":"qa.birch","version":"1.0"}),
        ]);
        fs::write(&pack, conflicting.to_string()).unwrap();
        let before = fs::read(&pack).unwrap();
        let error = change().unwrap_err();
        assert_eq!(
            error,
            if automatic {
                "qa.birch requires qa.alder 9.0."
            } else {
                "Could not change the version. qa.birch requires qa.alder 9.0."
            }
        );
        assert_eq!(fs::read(&pack).unwrap(), before);
        assert_eq!(fs::read(&config).unwrap(), original_config);
        patch("qa.birch", json!([{"uid":"qa.alder","equals":"1.0"}]));
        change().unwrap();
        let updated = f.profile();
        assert_eq!(updated["vendorData"]["keep"], true);
        assert_eq!(updated["components"][0]["version"], "3.3.3");
        assert_eq!(updated["components"][1]["version"], "1.21.1");
        assert_eq!(updated["components"][2]["version"], "1.21.1");
        assert_eq!(f.engine.resolve_profile(&f.root, true).unwrap(), updated);
        if automatic {
            assert_eq!(fs::read(&config).unwrap(), original_config);
        } else {
            let saved = crate::read_config(&config).unwrap();
            assert_eq!(saved["UseLatestMinecraftVersion"], "false");
            assert_eq!(saved["OverrideJavaLocation"], "false");
            assert_eq!(saved["JavaPath"], "");
            assert_eq!(saved["VendorSetting"], "keep");
        }
    }
}

fn duplicate_profile(disabled: bool) -> Fixture {
    let f = Fixture::new();
    let pack = f.root.join("mmc-pack.json");
    let mut manifest = f.profile();
    manifest["components"][0]["vendor"] = json!("first");
    manifest["components"][1]["disabled"] = json!(disabled);
    fs::write(&pack, manifest.to_string()).unwrap();
    f.metadata(MC, "1.20.1", json!([]));
    f.metadata(FORGE, "47.2.0", json!([{"uid":MC,"equals":"1.20.1"}]));
    assert!(f.reload().unwrap().warning.is_none());
    let mut cached = f.profile();
    let rows = cached["components"].as_array_mut().unwrap();
    rows.insert(1, json!({"uid":MC,"version":"1.21.1","disabled":true}));
    rows.push(json!({"uid":FORGE,"version":"52.0.0","disabled":!disabled}));
    fs::write(pack, cached.to_string()).unwrap();
    f
}

#[test]
fn duplicate_components_use_first_rows_without_rewriting_clean_profiles() {
    for disabled in [false, true] {
        let f = duplicate_profile(disabled);
        let pack = f.root.join("mmc-pack.json");
        let original = fs::read(&pack).unwrap();
        let snapshot = f.open().unwrap();
        assert_eq!(snapshot.components.len(), 2);
        assert_eq!(snapshot.components[0].version, "1.20.1");
        assert_eq!(snapshot.components[1].version, "47.2.0");
        assert_eq!(snapshot.components[1].enabled, !disabled);
        assert_eq!(f.engine.minecraft_version(&f.root).unwrap(), "1.20.1");
        assert_eq!(f.reload().unwrap(), snapshot);
        for offline in [false, true] {
            let launch = f.engine.profile(&f.root, offline).unwrap();
            assert_eq!(launch.minecraft["version"], "1.20.1");
            assert_eq!(launch.components.len(), if disabled { 1 } else { 2 });
            if !disabled {
                assert_eq!(launch.components[1]["version"], "47.2.0");
            }
        }
        f.catalog(
            MC,
            json!([{"version":"1.20.1","type":"release","releaseTime":"2023-01-01T00:00:00Z"}]),
        );
        assert!(!f.engine.update_latest_minecraft(&f.root, true).unwrap());
        assert_eq!(fs::read(&pack).unwrap(), original);
        let mut external = f.profile();
        external["components"][1]["version"] = json!("1.21.2");
        let bytes = external.to_string();
        fs::write(&pack, &bytes).unwrap();
        assert_eq!(
            f.apply(snapshot.revision, Remove(FORGE.into()))
                .unwrap_err(),
            CHANGED
        );
        assert_eq!(fs::read_to_string(&pack).unwrap(), bytes);
        let edit = if disabled {
            Enable(FORGE.into())
        } else {
            Disable(FORGE.into())
        };
        f.update(edit).unwrap();
        let saved = f.profile();
        assert_eq!(array(&saved["components"]).len(), 2);
        assert_eq!(saved["components"][0]["vendor"], "first");
        assert_eq!(saved["components"][1]["version"], "47.2.0");
        assert_eq!(saved["vendorData"]["keep"], true);
        assert_eq!(f.open().unwrap().components[1].enabled, disabled);
    }
}

#[test]
fn duplicate_components_preserve_first_order_on_migration_and_restart() {
    for automatic in [false, true] {
        let f = duplicate_profile(true);
        f.seed_minecraft_change();
        f.metadata(MC, "1.21.1", json!([]));
        f.catalog(
            FORGE,
            json!([{
                "version":"52.0.0","releaseTime":"2024-01-01T00:00:00Z",
                "requires":[{"uid":MC,"equals":"1.21.1"}]
            }]),
        );
        f.metadata(FORGE, "52.0.0", json!([{"uid":MC,"equals":"1.21.1"}]));
        f.change_minecraft(automatic).unwrap();
        let saved = f.profile();
        let rows = array(&saved["components"]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["uid"], MC);
        assert_eq!(rows[0]["version"], "1.21.1");
        assert_eq!(rows[0]["vendor"], "first");
        assert_eq!(rows[1]["uid"], FORGE);
        assert_eq!(rows[1]["version"], "52.0.0");
        assert_eq!(rows[1]["disabled"], true);
        let (restarted, _) = Engine::open(f.engine.data.clone(), f.engine.home.clone()).unwrap();
        assert_eq!(restarted.resolve_profile(&f.root, true).unwrap(), saved);
        assert_eq!(f.profile(), saved);
    }
}

#[test]
fn malformed_later_components_fail_before_snapshot_or_edit() {
    let f = Fixture::new();
    let revision = f.open().unwrap().revision;
    let pack = f.root.join("mmc-pack.json");
    let manifest = f.profile();
    for row in [
        json!({"uid":MC,"version":false}),
        json!({"uid":MC,"disabled":"true"}),
        json!({"uid":MC,"cachedRequires":[{"uid":FORGE,"equals":false}]}),
        json!({"uid":MC,"cachedConflicts":{}}),
        json!({"uid":false}),
        json!({"uid":"../invalid"}),
    ] {
        let mut invalid = manifest.clone();
        invalid["components"].as_array_mut().unwrap().push(row);
        let original = invalid.to_string();
        fs::write(&pack, &original).unwrap();
        assert_eq!(f.open().unwrap_err(), BAD_PROFILE);
        assert_eq!(
            f.apply(revision.clone(), Remove(FORGE.into())).unwrap_err(),
            BAD_PROFILE
        );
        assert_eq!(f.reload().unwrap_err(), BAD_PROFILE);
        assert_eq!(
            f.engine.resolve_profile(&f.root, true).unwrap_err(),
            BAD_PROFILE
        );
        assert_eq!(
            f.engine.update_latest_minecraft(&f.root, true).unwrap_err(),
            BAD_PROFILE
        );
        assert_eq!(fs::read_to_string(&pack).unwrap(), original);
    }
}

#[test]
fn duplicate_profiles_preserve_original_bytes_on_failed_or_cancelled_resolution() {
    let f = duplicate_profile(true);
    f.seed_minecraft_change();
    let pack = f.root.join("mmc-pack.json");
    let mut dirty = f.profile();
    dirty["components"][0]["cachedName"] = json!("Stale");
    let original = dirty.to_string();
    fs::write(&pack, &original).unwrap();
    let staged = || {
        fs::read_dir(&f.root).unwrap().any(|item| {
            item.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".sheep-document-")
        })
    };
    let result = f.engine.profile_cancellable(&f.root, true, &staged);
    assert!(matches!(result, Err(reason) if reason == "Aborted"));
    assert!(!staged());
    assert_eq!(fs::read_to_string(&pack).unwrap(), original);
    let result = f.engine.update_latest_minecraft_cancellable(
        &f.root,
        true,
        &|| true,
        std::convert::identity,
    );
    assert_eq!(result.unwrap_err(), "Aborted");
    assert_eq!(fs::read_to_string(&pack).unwrap(), original);
    f.metadata(FORGE, "47.2.0", json!([{"uid":MC,"equals":false}]));
    assert!(f.engine.profile(&f.root, true).is_err());
    assert!(f.reload().unwrap().warning.is_some());
    assert_eq!(fs::read_to_string(&pack).unwrap(), original);
    f.metadata(FORGE, "47.2.0", json!([{"uid":MC,"equals":"1.20.1"}]));
    let updated = f.engine.resolve_profile(&f.root, true).unwrap();
    assert_eq!(array(&updated["components"]).len(), 2);
    assert_eq!(updated["components"][0]["vendor"], "first");
    assert_eq!(f.profile(), updated);
}

#[test]
fn saved_lwjgl_choice_survives_reload_until_minecraft_changes() {
    let f = Fixture::new();
    let runtime = "org.lwjgl3";
    let time = "2024-01-01T00:00:00Z";
    let meta = f.engine.data.join("meta");
    f.catalog(
        runtime,
        json!([
            {"version":"3.3.1","releaseTime":time},
            {"version":"3.3.2","releaseTime":time},
            {"version":"3.3.3","releaseTime":time}
        ]),
    );
    for version in ["3.3.1", "3.3.2", "3.3.3"] {
        fs::write(
            meta.join(runtime).join(format!("{version}.json")),
            json!({"formatVersion":1,"uid":runtime,"version":version}).to_string(),
        )
        .unwrap();
    }
    f.catalog(
        MC,
        json!([
            {"version":"1.20.1","releaseTime":time},
            {"version":"1.21.1","releaseTime":time}
        ]),
    );
    for (version, suggested) in [("1.20.1", "3.3.1"), ("1.21.1", "3.3.3")] {
        fs::write(
            meta.join(MC).join(format!("{version}.json")),
            json!({"formatVersion":1,"uid":MC,"version":version,
                   "requires":[{"uid":runtime,"suggests":suggested}]})
            .to_string(),
        )
        .unwrap();
    }
    fs::write(
        f.root.join("mmc-pack.json"),
        json!({
            "formatVersion":1,
            "components":[
                {"uid":runtime,"version":"3.3.1","dependencyOnly":true},
                {"uid":MC,"version":"1.20.1","important":true}
            ]
        })
        .to_string(),
    )
    .unwrap();
    assert!(!meta.join("index.json").exists());
    let catalog = || {
        f.editor
            .instances_versions_catalog((runtime.to_owned(), false))
            .unwrap()
    };
    let original = f.profile();
    assert!(
        f.engine
            .instances_versions_catalog((runtime.to_owned(), false))
            .is_err()
    );
    assert_eq!(
        catalog().recommended_for_minecraft.as_deref(),
        Some("3.3.1")
    );
    assert_eq!(catalog().choices.len(), 3);
    assert_eq!(f.profile(), original);
    assert!(f.open().unwrap().components[0].changeable);
    let saved = f.set(runtime, "3.3.2").unwrap();
    assert!(saved.warning.is_none());
    let manual = f.profile();
    assert_eq!(manual["components"][0]["version"], "3.3.2");
    f.reload().unwrap();
    assert_eq!(f.profile(), manual);
    assert!(f.set(runtime, "missing").is_err());
    assert_eq!(f.profile(), manual);
    f.metadata(runtime, "3.3.3", json!([{"uid":MC,"equals":false}]));
    assert!(f.set(runtime, "3.3.3").is_err());
    assert_eq!(f.profile(), manual);
    f.metadata(runtime, "3.3.3", json!([]));
    let updated = f.set(MC, "1.21.1").unwrap();
    assert!(updated.warning.is_none());
    assert_eq!(f.profile()["components"][0]["version"], "3.3.3");
    assert_eq!(f.profile()["components"][1]["version"], "1.21.1");
    assert_eq!(
        catalog().recommended_for_minecraft.as_deref(),
        Some("3.3.3")
    );
}

#[test]
fn cached_overrides_revert_and_uncommitted_changes_roll_back() {
    let f = Fixture::new();
    let cache = f.engine.data.join("meta").join(MC);
    fs::create_dir_all(&cache).unwrap();
    let data =
        json!({"uid":MC,"name":"Minecraft","version":"1.20.1","formatVersion":1}).to_string();
    fs::write(cache.join("1.20.1.json"), &data).unwrap();
    assert!(f.open().unwrap().components[0].customizable);
    let custom = f.update(Customize(MC.into())).unwrap();
    assert!(custom.components[0].revertible);
    let target = f.root.join("patches/net.minecraft.json");
    let pending = f.root.join("patches/pending.json");
    {
        let reviewed = Profile::load(&f.engine, &f.root, None).unwrap();
        let mut changes = imports::Changes::new(reviewed.files);
        changes.remove(&target).unwrap();
        changes.create(&pending, b"partial".as_slice()).unwrap();
        assert!(!target.exists());
    }
    assert!(!pending.exists());
    assert_eq!(fs::read_to_string(&target).unwrap(), data);
    f.update(Revert(MC.into())).unwrap();
    assert!(!target.exists());
}

#[test]
fn local_agents_require_a_premain_manifest_and_jar_mods_clean_up() {
    let f = Fixture::new();
    let path = f.engine.home.join("sample.jar");
    let write_jar = |content: &[u8]| {
        let mut jar = ZipWriter::new(fs::File::create(&path).unwrap());
        jar.start_file("META-INF/MANIFEST.MF", SimpleFileOptions::default())
            .unwrap();
        jar.write_all(content).unwrap();
        jar.finish().unwrap();
    };
    let agent = || f.update(AddAgent(path.clone()));
    write_jar(b"Manifest-Version: 1.0\r\n");
    assert!(agent().is_err());
    write_jar(b"Manifest-Version: 1.0\r\nPremain-Class: fixture.Agent\r\n\r\n");
    let original = fs::read(&path).unwrap();
    let mut short = original.clone();
    let archive = zip::ZipArchive::new(std::io::Cursor::new(&original)).unwrap();
    let entry = archive.by_index_data(0).unwrap();
    assert_eq!(entry.compression(), zip::CompressionMethod::Deflated);
    let header = entry.central_header_start() as usize;
    let declared = entry.size() as u32 + 1;
    short[header + 24..header + 28].copy_from_slice(&declared.to_le_bytes());
    fs::write(&path, short).unwrap();
    assert!(agent().is_err());
    fs::write(&path, original).unwrap();
    let snapshot = agent().unwrap();
    assert!(snapshot.components[2].uid.starts_with("custom.agent."));
    let snapshot = f.update(AddJarMod(path.clone())).unwrap();
    let uid = snapshot.components[3].uid.as_str();
    let token = uid.strip_prefix("custom.jarmod.").unwrap();
    let payload = f.root.join(format!("jarmods/{token}.jar"));
    assert_eq!(fs::read(&payload).unwrap(), fs::read(&path).unwrap());
    let patch = f.root.join(format!("patches/{uid}.json"));
    let before = (f.profile(), fs::read(&patch).unwrap());
    fs::write(&payload, b"replacement").unwrap();
    let second_view = f.open().unwrap();
    assert_ne!(second_view.revision, snapshot.revision);
    assert_eq!(
        f.apply(snapshot.revision, Remove(uid.into())).unwrap_err(),
        CHANGED
    );
    assert_eq!(fs::read(&payload).unwrap(), b"replacement");
    assert_eq!((f.profile(), fs::read(&patch).unwrap()), before);
    fs::remove_file(&payload).unwrap();
    assert_eq!(
        f.apply(second_view.revision, Remove(uid.into()))
            .unwrap_err(),
        CHANGED
    );
    assert!(patch.is_file());
    fs::copy(&path, &payload).unwrap();
    f.update(Remove(uid.into())).unwrap();
    assert!(!payload.exists());
    assert!(path.exists());
}

#[test]
fn loader_preview_and_resolution_are_bound_to_the_reviewed_profile() {
    for action in [
        ConflictAction::Keep,
        ConflictAction::Disable,
        ConflictAction::Uninstall,
    ] {
        let f = Fixture::new();
        f.catalog(FABRIC,json!([{"version":"0.16.0","releaseTime":"2024-01-01T00:00:00Z","requires":[{"uid":MC,"equals":"1.20.1"}],"conflicts":[{"uid":FORGE}]}]));
        let preview = f
            .editor
            .preview_loader_install(LoaderPreviewRequest {
                revision: f.open().unwrap().revision,
                uid: FABRIC.into(),
                version: "0.16.0".into(),
            })
            .unwrap();
        assert_eq!(preview.conflicts()[0].uid, FORGE);
        assert!(preview.conflicts()[0].can_disable);
        let actions = BTreeMap::from([(FORGE.into(), action)]);
        let mut profile = Profile::load(&f.engine, &f.root, Some(&preview.pack_digest)).unwrap();
        let mut stale = preview.clone();
        stale.conflicts[0].version = "47.0.0".into();
        assert!(
            profile
                .set_version(&f.engine, FABRIC, "0.16.0", Some((&stale, &actions)))
                .is_err()
        );
        profile
            .set_version(&f.engine, FABRIC, "0.16.0", Some((&preview, &actions)))
            .unwrap();
        assert_eq!(profile.row(FABRIC).unwrap()["version"], "0.16.0");
        assert_eq!(
            profile.row(FORGE).map(enabled),
            match action {
                ConflictAction::Keep => Some(true),
                ConflictAction::Disable => Some(false),
                _ => None,
            }
        );
        profile
            .save(&imports::Changes::new(revision::Files::default()))
            .unwrap();
        assert_eq!(
            f.editor
                .instances_versions_update(ComponentUpdate::Install { preview, actions })
                .unwrap_err(),
            STALE
        );
    }
}

#[test]
fn loader_conflict_decisions_persist_through_resolution_and_launch() {
    for action in [
        ConflictAction::Keep,
        ConflictAction::Disable,
        ConflictAction::Uninstall,
    ] {
        let f = Fixture::new();
        let requires = json!([{"uid":MC,"equals":"1.20.1"}]);
        f.metadata(MC, "1.20.1", json!([]));
        f.metadata(FORGE, "47.2.0", requires.clone());
        let metadata = json!({
            "formatVersion":1,"uid":FABRIC,"name":"Fabric Loader","version":"0.16.0",
            "releaseTime":"2024-01-01T00:00:00Z","requires":requires,
            "conflicts":[{"uid":FORGE}]
        });
        f.catalog(FABRIC, json!([metadata]));
        fs::write(
            f.engine.data.join(format!("meta/{FABRIC}/0.16.0.json")),
            metadata.to_string(),
        )
        .unwrap();
        let preview = f
            .editor
            .preview_loader_install(LoaderPreviewRequest {
                revision: f.open().unwrap().revision,
                uid: FABRIC.into(),
                version: "0.16.0".into(),
            })
            .unwrap();
        let installed = f
            .editor
            .instances_versions_update(ComponentUpdate::Install {
                preview,
                actions: BTreeMap::from([(FORGE.into(), action)]),
            })
            .unwrap();
        assert_eq!(installed.warning, None);
        let saved = f.profile();
        let resolved = f.engine.profile(&f.root, true).unwrap();
        let applied: Vec<_> = resolved
            .components
            .iter()
            .map(|c| text(&c["uid"]))
            .collect();
        let expected = match action {
            ConflictAction::Keep => vec![MC, FORGE, FABRIC],
            _ => vec![MC, FABRIC],
        };
        assert_eq!(applied, expected);
        assert_eq!(f.profile(), saved);
        let reopened = f.open().unwrap();
        let fabric = reopened
            .components
            .iter()
            .find(|c| c.uid == FABRIC)
            .unwrap();
        assert!(fabric.enabled);
        assert_eq!(
            fabric.problems.len(),
            usize::from(!matches!(action, ConflictAction::Uninstall))
        );
        if let Some(issue) = fabric.problems.first() {
            assert_eq!(issue.severity, ProblemSeverity::Warning);
            assert!(
                issue.description.contains("Fabric Loader") && issue.description.contains("Forge")
            );
        }
        if matches!(action, ConflictAction::Keep) {
            let patches = f.root.join("patches");
            fs::create_dir_all(&patches).unwrap();
            fs::write(
                patches.join(format!("{FORGE}.json")),
                json!({
                    "formatVersion":1, "uid":FORGE, "version":"47.2.0", "name":"Local Forge"
                })
                .to_string(),
            )
            .unwrap();
            assert_eq!(f.engine.profile(&f.root, true).unwrap().components.len(), 3);
            let reloaded = f.reload().unwrap();
            assert_eq!(reloaded.warning, None);
            assert!(
                reloaded
                    .components
                    .iter()
                    .find(|c| c.uid == FABRIC)
                    .unwrap()
                    .problems
                    .is_empty()
            );
        }
    }
}

#[test]
fn component_diagnostics_follow_loaded_requirements_and_only_outgoing_conflicts() {
    let f = Fixture::new();
    let mut manifest = f.profile();
    let rows = manifest["components"].as_array_mut().unwrap();
    rows[1].as_object_mut().unwrap().remove("version");
    rows[1]["cachedVersion"] = json!("47.2.0");
    rows[1]["disabled"] = json!(true);
    rows.push(json!({"uid":"qa.local","cachedName":"Local patch","version":"1","disabled":true}));
    rows.push(json!({"uid":"qa.parent","version":"1"}));
    fs::write(f.root.join("mmc-pack.json"), manifest.to_string()).unwrap();
    f.metadata(MC, "1.20.1", json!([]));
    f.metadata(FORGE, "47.2.0", json!([{"uid": MC,"suggests":"1.20.2"}]));
    f.metadata(
        "qa.parent",
        "1",
        json!([{"uid":"qa.local","equals":"2"},{"uid":"qa.absent"}]),
    );
    let patches = f.root.join("patches");
    fs::create_dir_all(&patches).unwrap();
    let local = patches.join("qa.local.json");
    fs::write(
        &local,
        json!({
            "formatVersion":1, "uid":"qa.local","version":"1",
            "requires":[{"uid":FORGE}],
            "conflicts":[{"uid":FORGE,"equals":"not-installed"},{"uid":FORGE},{"uid":"qa.absent"}]
        })
        .to_string(),
    )
    .unwrap();
    let view = f.open().unwrap();
    let rows = &view.components;
    assert!(rows[0].problems.is_empty());
    assert_eq!(rows[1].problems.len(), 1);
    assert_eq!(rows[1].problems[0].severity, ProblemSeverity::Warning);
    assert!(rows[1].problems[0].description.contains("1.20.2"));
    assert_eq!(rows[2].problems.len(), 2);
    assert!(
        rows[2]
            .problems
            .iter()
            .all(|p| p.severity == ProblemSeverity::Warning)
    );
    assert!(
        rows[2].problems[1]
            .description
            .contains("Local patch and Forge")
    );
    assert_eq!(
        rows[3]
            .problems
            .iter()
            .map(|p| p.severity)
            .collect::<Vec<_>>(),
        [
            ProblemSeverity::Warning,
            ProblemSeverity::Error,
            ProblemSeverity::Error
        ]
    );
    assert!(rows[3].problems[1].description.contains("2"));
    assert!(rows[3].problems[2].description.contains("qa.absent"));
    assert_eq!(f.profile(), manifest);
}

#[test]
fn explicit_mappings_survive_reloads_until_minecraft_changes() {
    for (loader, mapping) in [
        (FABRIC, "net.fabricmc.intermediary"),
        ("org.quiltmc.quilt-loader", "org.quiltmc.hashed"),
    ] {
        let f = Fixture::new();
        let meta = f.engine.data.join("meta");
        let versions = ["1.20.1", "1.21.1"];
        let releases = |values: &[&str]| {
            Value::Array(
                values
                    .iter()
                    .map(|v| json!({"version":v,"releaseTime":"2024-01-01T00:00:00Z"}))
                    .collect(),
            )
        };
        f.catalog(MC, releases(&versions));
        f.catalog(mapping, releases(&["1.20.1", "1.20.1-custom", "1.21.1"]));
        f.catalog(loader, releases(&["1"]));
        let write = |uid: &str, version: &str, requires: Value| {
            fs::write(
                meta.join(uid).join(format!("{version}.json")),
                json!({"formatVersion":1,"uid":uid,"version":version,"requires":requires})
                    .to_string(),
            )
            .unwrap();
        };
        for version in versions {
            write(MC, version, json!([]));
            write(mapping, version, json!([]));
        }
        write(mapping, "1.20.1-custom", json!([]));
        write(loader, "1", json!([{"uid":mapping}]));
        fs::write(
            f.root.join("mmc-pack.json"),
            json!({"formatVersion":1,"components":[
                {"uid":MC,"version":"1.20.1","important":true},
                {"uid":mapping,"version":"1.20.1","dependencyOnly":true},
                {"uid":loader,"version":"1"}
            ]})
            .to_string(),
        )
        .unwrap();
        let chosen = f.set(mapping, "1.20.1-custom").unwrap();
        assert!(chosen.warning.is_none());
        let manual = f.profile();
        assert_eq!(manual["components"][1]["version"], "1.20.1-custom");
        assert_eq!(manual["components"][1]["dependencyOnly"], true);
        f.reload().unwrap();
        assert_eq!(f.profile(), manual);
        f.set(MC, "1.20.1").unwrap();
        assert_eq!(f.profile(), manual);
        f.set(MC, "1.21.1").unwrap();
        assert_eq!(f.profile()["components"][1]["version"], "1.21.1");
    }
}

#[test]
fn each_view_owns_its_revision_and_cannot_delete_an_unseen_override() {
    let f = Fixture::new();
    let folder = f.root.join("patches");
    fs::create_dir(&folder).unwrap();
    let path = folder.join(format!("{FORGE}.json"));
    let before = f.profile();
    let original = f.open().unwrap();
    let check = |view: &ComponentProfile, expected: &[u8]| {
        let second = f.open().unwrap();
        assert_ne!(view.revision, second.revision);
        for edit in [Remove(FORGE.into()), Revert(FORGE.into())] {
            assert_eq!(f.apply(view.revision.clone(), edit).unwrap_err(), CHANGED);
            assert_eq!(f.profile(), before);
            assert_eq!(fs::read(&path).unwrap(), expected);
        }
        second
    };
    let one = br#"{"name":"one"}"#;
    let two = br#"{"name":"two"}"#;
    fs::write(&path, one).unwrap();
    let added = check(&original, one);
    fs::write(&path, two).unwrap();
    let edited = check(&added, two);
    let other = folder.join("new.json");
    fs::write(&other, two).unwrap();
    fs::rename(other, &path).unwrap();
    let latest = check(&edited, two);
    f.apply(latest.revision, Revert(FORGE.into())).unwrap();
    assert!(!path.exists());
    assert_eq!(f.profile(), before);
}

#[test]
fn replacement_after_review_is_preserved_even_during_transaction_rollback() {
    let f = Fixture::new();
    let folder = f.root.join("patches");
    fs::create_dir(&folder).unwrap();
    let path = folder.join(format!("{FORGE}.json"));
    fs::write(&path, b"original").unwrap();
    let reviewed = Profile::load(&f.engine, &f.root, None).unwrap();
    let added = folder.join("new.json");
    {
        let mut changes = imports::Changes::new(reviewed.files);
        fs::write(&path, b"external edit").unwrap();
        assert_eq!(changes.remove(&path).unwrap_err(), CHANGED);
        changes.create(&added, b"staged".as_slice()).unwrap();
        let replacement = folder.join("replacement.json");
        fs::write(&replacement, b"external replacement").unwrap();
        fs::rename(&replacement, &added).unwrap();
    }
    assert_eq!(fs::read(&path).unwrap(), b"external edit");
    assert_eq!(fs::read(&added).unwrap(), b"external replacement");
}

#[test]
fn rollback_preserves_same_inode_edits_to_published_components() {
    let f = Fixture::new();
    let original = f.profile();
    let added = f.root.join("patches/qa.test.json");
    let pending = f.root.join("libraries/qa.jar");
    let mut profile = Profile::load(&f.engine, &f.root, None).unwrap();
    {
        let mut changes = imports::Changes::new(std::mem::take(&mut profile.files));
        changes.create(&added, b"staged".as_slice()).unwrap();
        changes.create(&pending, b"payload".as_slice()).unwrap();
        fs::write(&added, b"edited").unwrap();
        assert_eq!(profile.save(&changes).unwrap_err(), CHANGED);
        profile.rows.resize(MAX_COMPONENTS + 1, Value::Null);
        assert!(profile.save(&changes).is_err());
    }
    assert_eq!(fs::read(&added).unwrap(), b"edited");
    assert!(!pending.exists());
    assert_eq!(f.profile(), original);
}

#[test]
fn component_cleanup_keeps_edits_to_moved_originals() {
    use std::io::Seek;
    let f = Fixture::new();
    let folder = f.root.join("patches");
    fs::create_dir(&folder).unwrap();
    let path = folder.join(format!("{FORGE}.json"));
    let mut writer = fs::File::create(&path).unwrap();
    writer.write_all(b"original").unwrap();
    let reviewed = Profile::load(&f.engine, &f.root, None).unwrap();
    let mut changes = imports::Changes::new(reviewed.files);
    changes.remove(&path).unwrap();
    assert!(!path.exists());
    writer.rewind().unwrap();
    writer.write_all(b"modified").unwrap();
    assert_eq!(changes.check().unwrap_err(), CHANGED);
    assert!(changes.commit().is_some());
    assert_eq!(fs::read(&path).unwrap(), b"modified");
}

#[test]
fn rollback_preserves_both_edits_when_a_jar_replacement_changes() {
    use std::io::Seek;
    let f = Fixture::new();
    let folder = f.root.join("libraries");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("customjar-1.jar");
    let mut writer = fs::File::create(&path).unwrap();
    writer.write_all(b"original").unwrap();
    let mut profile = Profile::load(&f.engine, &f.root, None).unwrap();
    let original = f.profile();
    {
        let mut changes = imports::Changes::new(std::mem::take(&mut profile.files));
        changes.remove(&path).unwrap();
        changes.create(&path, b"new jar".as_slice()).unwrap();
        assert!(changes.check().is_ok());
        fs::write(&path, b"changed").unwrap();
        writer.rewind().unwrap();
        writer.write_all(b"modified").unwrap();
        assert_eq!(profile.save(&changes).unwrap_err(), CHANGED);
    }
    assert_eq!(fs::read(&path).unwrap(), b"changed");
    let retained = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|file| *file != path)
        .collect::<Vec<_>>();
    assert_eq!(retained.len(), 1);
    assert_eq!(fs::read(&retained[0]).unwrap(), b"modified");
    assert_eq!(f.profile(), original);
}

#[test]
fn changed_patch_target_blocks_removal_before_profile_publication() {
    let f = Fixture::new();
    let folder = f.root.join("patches");
    fs::create_dir(&folder).unwrap();
    let path = folder.join(format!("{FORGE}.json"));
    fs::write(&path, b"original").unwrap();
    let original = f.profile();
    {
        let mut profile = Profile::load(&f.engine, &f.root, None).unwrap();
        let mut changes = imports::Changes::new(std::mem::take(&mut profile.files));
        profile
            .edit(&f.engine, &Remove(FORGE.into()), &mut changes)
            .unwrap();
        assert!(!path.exists());
        fs::write(&path, b"external").unwrap();
        assert_eq!(profile.save(&changes).unwrap_err(), CHANGED);
    }
    assert_eq!(fs::read(&path).unwrap(), b"external");
    assert_eq!(f.profile(), original);
    assert_eq!(fs::read_dir(folder).unwrap().count(), 2);
}

#[test]
fn version_folders_require_the_bound_instance_and_reject_links() {
    let f = Fixture::new();
    let root = &f.root;
    let libraries = root.join("libraries");
    let hidden = root.join(".minecraft");
    fs::rename(root.join("minecraft"), &hidden).unwrap();
    assert_eq!(
        f.editor
            .instances_versions_open_folder(VersionFolder::Minecraft)
            .unwrap(),
        hidden
    );
    assert_eq!(
        f.editor
            .instances_versions_open_folder(VersionFolder::Libraries)
            .unwrap(),
        libraries
    );
    assert!(libraries.is_dir());
    fs::remove_dir(&libraries).unwrap();
    symlink(&hidden, &libraries).unwrap();
    assert!(
        f.editor
            .instances_versions_open_folder(VersionFolder::Libraries)
            .is_err()
    );
    let old = root.with_file_name("old");
    fs::rename(root, &old).unwrap();
    fs::create_dir(root).unwrap();
    for file in ["instance.cfg", "mmc-pack.json"] {
        fs::copy(old.join(file), root.join(file)).unwrap();
    }
    assert!(
        f.editor
            .instances_versions_open_folder(VersionFolder::Libraries)
            .is_err()
    );
    assert!(!libraries.exists());
    assert!(f.open().is_err());
    assert!(f.reload().is_err());
}

#[test]
fn opening_is_read_only_and_stale_preview_or_incomplete_choices_cannot_install() {
    let f = Fixture::new();
    let path = f.root.join("mmc-pack.json");
    let bytes = fs::read(&path).unwrap();
    let revision = f.open().unwrap().revision;
    assert_eq!(fs::read(&path).unwrap(), bytes);
    f.catalog(FABRIC, json!([{"version":"0.16.0","releaseTime":"2024-01-01T00:00:00Z","conflicts":[{"uid":FORGE}]}]));
    let request = || LoaderPreviewRequest {
        revision: revision.clone(),
        uid: FABRIC.into(),
        version: "0.16.0".into(),
    };
    let preview = f.editor.preview_loader_install(request()).unwrap();
    let install = |actions| {
        f.editor
            .instances_versions_update(ComponentUpdate::Install {
                preview: preview.clone(),
                actions,
            })
    };
    assert!(install(BTreeMap::new()).is_err());
    assert!(install(BTreeMap::from([(MC.into(), ConflictAction::Keep)])).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    f.update(Disable(FORGE.into())).unwrap();
    let disabled = fs::read(&path).unwrap();
    assert_eq!(
        f.editor.preview_loader_install(request()).unwrap_err(),
        CHANGED
    );
    assert_eq!(
        install(BTreeMap::from([(FORGE.into(), ConflictAction::Keep)])).unwrap_err(),
        STALE
    );
    assert_eq!(fs::read(&path).unwrap(), disabled);
}

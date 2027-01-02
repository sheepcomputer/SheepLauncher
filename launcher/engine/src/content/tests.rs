use super::*;
use crate::nbt::{self, Compound, Tag};
use crate::platform_fs::symlink;
use crate::platform_fs::{MetadataExt, Snapshot};
use ContentFolder::{DataPacks, Mods, ResourcePacks, Worlds};
use serde_json::json;
use std::io::Write;
use tempfile::TempDir;
use zip::{ZipWriter, write::SimpleFileOptions};

fn fixture() -> (TempDir, Engine, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let (engine, _) = Engine::open(root.join("data"), home).unwrap();
    let instance = engine.data.join("instances/Seed");
    let game = instance.join(".minecraft");
    fs::create_dir_all(&game).unwrap();
    fs::write(
        instance.join("instance.cfg"),
        "InstanceType=OneSix\nname=Seed\n",
    )
    .unwrap();
    fs::write(
        instance.join("mmc-pack.json"),
        json!({"formatVersion":1,"components":[
            {"uid":"net.minecraft","version":"1.21.1","important":true},
            {"uid":"net.fabricmc.fabric-loader","version":"0.16.0"}
        ]})
        .to_string(),
    )
    .unwrap();
    (temp, engine, game)
}

fn zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut output = ZipWriter::new(fs::File::create(path).unwrap());
    for (name, bytes) in entries {
        output
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        output.write_all(bytes).unwrap();
    }
    output.finish().unwrap();
}

fn level(name: &str) -> Vec<u8> {
    let level = Tag::Compound(Compound::from([(
        "Data".into(),
        Tag::Compound(Compound::from([
            ("LevelName".into(), Tag::String(name.into())),
            ("RandomSeed".into(), Tag::Long(-1234)),
            ("GameType".into(), Tag::Int(1)),
            ("LastPlayed".into(), Tag::Long(123456789)),
        ])),
    )]));
    gzip(&nbt::encode(&level).unwrap())
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    out.write_all(bytes).unwrap();
    out.finish().unwrap()
}

fn world_identity(game: &Path, id: &str) -> String {
    let meta = game.join("saves").join(id).linked_snapshot().unwrap();
    format!("{}:{}", meta.dev(), meta.ino())
}

fn list(engine: &Engine, folder: ContentFolder) -> ContentListing {
    editor(engine).list_content(folder).unwrap()
}

fn selection(game: &Path, id: &str) -> WorldSelection {
    WorldSelection {
        id: id.into(),
        identity: world_identity(game, id),
    }
}

fn world_edit(game: &Path, id: &str, action: WorldAction) -> (ContentFolder, FileEdit) {
    (Worlds, FileEdit::World(selection(game, id), action))
}

#[test]
fn world_import_copy_rename_export_and_data_packs_are_scoped() {
    let (_temp, engine, game) = fixture();
    let source = engine.home.join("Forest.zip");
    let data = level("Canopy");
    zip(
        &source,
        &[
            ("Forest/level.dat", &data),
            ("Forest/session.lock", b"lock"),
        ],
    );
    let editor = editor(&engine);
    let add = |path: &Path| editor.edit_files((Worlds, FileEdit::Add(vec![path.into()])));
    add(&source).unwrap();
    let worlds = list(&engine, Worlds);
    let world = &worlds.items[0];
    assert_eq!(world.name, "Canopy");
    assert_eq!(world.seed.as_deref(), Some("-1234"));
    assert_eq!(world.detail.as_deref(), Some("Creative"));
    assert_eq!(world.last_played, Some(123456789));
    let forest = selection(&game, "Forest");
    assert_eq!(world.world_identity.as_ref(), Some(&forest.identity));
    let copy = (
        Worlds,
        FileEdit::World(forest, WorldAction::Copy("Canopy Copy".into())),
    );
    editor.edit_files(copy.clone()).unwrap();
    assert!(editor.edit_files(copy).is_err());
    let rename = world_edit(&game, "Canopy Copy", WorldAction::Rename("Redwood".into()));
    editor.edit_files(rename).unwrap();
    assert_eq!(list(&engine, Worlds).items[1].name, "Redwood");
    assert_eq!(fs::read(game.join("saves/Forest/level.dat")).unwrap(), data);
    let export = world_edit(&game, "Redwood", WorldAction::Export);
    let path = editor.edit_files(export.clone()).unwrap().unwrap();
    let mut output = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    assert!(output.by_name("Redwood/level.dat").is_ok());
    assert!(output.by_name("Redwood/session.lock").is_err());
    assert!(editor.edit_files(export).is_err());
    let pack = engine.home.join("extra.zip");
    zip(
        &pack,
        &[(
            "pack.mcmeta",
            br#"{"pack":{"pack_format":15,"description":"Wool"}}"#,
        )],
    );
    editor
        .edit_files((
            DataPacks(Some(selection(&game, "Redwood"))),
            FileEdit::Add(vec![pack]),
        ))
        .unwrap();
    assert!(game.join("saves/Redwood/datapacks/extra.zip").is_file());
    assert!(!game.join("datapacks/extra.zip").exists());
    assert!(
        editor
            .list_content(DataPacks(Some(WorldSelection {
                id: "../outside".into(),
                identity: "invalid".into()
            })))
            .is_err()
    );
    let bad = engine.home.join("Bad.zip");
    zip(&bad, &[("../escape", b"unsafe"), ("level.dat", &data)]);
    assert!(add(&bad).is_err());
    assert!(!game.join("saves/Bad").exists());
}

#[test]
fn old_and_new_world_seeds_are_distinguished_from_absent_metadata() {
    let (_temp, engine, game) = fixture();
    let mut legacy = Compound::from([("RandomSeed".into(), Tag::Long(i64::MIN))]);
    let mut current = legacy.clone();
    current.insert(
        "WorldGenSettings".into(),
        Tag::Compound(Compound::from([("seed".into(), Tag::Long(0))])),
    );
    legacy.insert("GameType".into(), Tag::Int(42));
    for (id, data, expected) in [
        ("Legacy", legacy, Some(i64::MIN)),
        ("Current", current, Some(0)),
        ("External", Compound::new(), Some(i64::MAX)),
        ("Absent", Compound::new(), None),
    ] {
        let world = game.join("saves").join(id);
        let folder = world.join("data/minecraft");
        fs::create_dir_all(&folder).unwrap();
        let level = Tag::Compound(Compound::from([("Data".into(), Tag::Compound(data))]));
        fs::write(world.join("level.dat"), gzip(&nbt::encode(&level).unwrap())).unwrap();
        if id != "Absent" {
            let settings = Tag::Compound(Compound::from([(
                "data".into(),
                Tag::Compound(Compound::from([("seed".into(), Tag::Long(i64::MAX))])),
            )]));
            fs::write(
                folder.join("world_gen_settings.dat"),
                gzip(&nbt::encode(&settings).unwrap()),
            )
            .unwrap();
        }
        let items = list(&engine, Worlds).items;
        let item = items.iter().find(|item| item.id == id).unwrap();
        assert_eq!(item.name, id);
        assert_eq!(item.seed, expected.map(|seed| seed.to_string()));
        if id == "Legacy" {
            assert_eq!(item.detail.as_deref(), Some("Unknown (42)"));
        }
    }
}

#[test]
fn malformed_or_extra_world_gzip_data_is_never_silently_discarded() {
    let (_temp, engine, game) = fixture();
    let world = game.join("saves/Forest");
    fs::create_dir_all(&world).unwrap();
    let path = world.join("level.dat");
    let good = level("Canopy");
    for tail in [b"extra".to_vec(), gzip(b"extra"), vec![0x1f, 0x8b]] {
        let mut raw = good.clone();
        raw.extend(tail);
        fs::write(&path, &raw).unwrap();
        assert!(list(&engine, Worlds).items.is_empty());
        for action in [
            WorldAction::Copy("New".into()),
            WorldAction::Rename("New".into()),
        ] {
            let result = editor(&engine).edit_files(world_edit(&game, "Forest", action));
            assert!(result.is_err());
            assert_eq!(fs::read(&path).unwrap(), raw);
            assert!(!game.join("saves/New").exists());
        }
    }
    let raw = nbt::encode(&Tag::Compound(Compound::from([(
        "Data".into(),
        Tag::Compound(Compound::new()),
    )])))
    .unwrap();
    let mut compressed = gzip(&raw[..5]);
    compressed.extend(gzip(&raw[5..]));
    fs::write(&path, compressed).unwrap();
    assert_eq!(list(&engine, Worlds).items[0].name, "Forest");
}

#[test]
fn world_copy_and_rename_preserve_modified_utf8_fields() {
    let (_temp, engine, game) = fixture();
    let saves = game.join("saves");
    let original = saves.join("Forest");
    fs::create_dir_all(&original).unwrap();
    let bytes = gzip(b"\x0a\0\0\x0a\0\x04Data\x08\0\x09LevelName\0\x06\xed\xa0\xbd\xed\xb8\x80\x08\0\x08\xc0\x80\xed\xa0\xbd\xed\xb8\x80\0\x02\xc0\x80\x05\0\x01x\x7f\xc0\0\x01\0\0");
    let mixed = original.join("Level.dat");
    fs::write(&mixed, &bytes).unwrap();
    let case_sensitive = !original.join("level.dat").exists();
    if case_sensitive {
        fs::write(original.join("level.dat"), &bytes).unwrap();
        fs::write(&mixed, b"separate file").unwrap();
    }
    fs::create_dir(original.join("nested")).unwrap();
    fs::write(original.join("nested/level.dat"), b"nested").unwrap();
    assert_eq!(list(&engine, Worlds).items[0].name, "😀");
    for (action, id, name) in [
        (
            WorldAction::Copy as fn(String) -> WorldAction,
            "Forest",
            "Copy 😀",
        ),
        (WorldAction::Rename, "Copy 😀", "New 😀"),
    ] {
        editor(&engine)
            .edit_files(world_edit(&game, id, action(name.into())))
            .unwrap();
        let world = saves.join(name);
        assert_eq!(fs::read(world.join("nested/level.dat")).unwrap(), b"nested");
        if case_sensitive {
            assert_eq!(fs::read(world.join("Level.dat")).unwrap(), b"separate file");
        }
        let root = worlds::read_world(&world).unwrap();
        let data = root["Data"].compound().unwrap();
        assert_eq!(data["LevelName"].string(), Some(name));
        assert_eq!(data["\0😀"].string(), Some("\0"));
        assert!(matches!(&data["x"], Tag::Opaque(5, bytes) if bytes == b"\x7f\xc0\0\x01"));
        let mut raw = Vec::new();
        std::io::Read::read_to_end(
            &mut flate2::read::GzDecoder::new(fs::File::open(world.join("level.dat")).unwrap()),
            &mut raw,
        )
        .unwrap();
        assert!(
            raw.windows(7)
                .any(|part| part == b" \xed\xa0\xbd\xed\xb8\x80")
        );
    }
    assert!(!saves.join("Copy 😀").exists());
    assert_eq!(fs::read(original.join("level.dat")).unwrap(), bytes);
}

fn editor(engine: &Engine) -> Engine {
    engine.for_editor(&engine.load_library().unwrap().instances[0])
}

fn server_save(
    id: Option<String>,
    name: &str,
    address: &str,
    policy: Option<ServerPolicy>,
) -> ServerEdit {
    ServerEdit::Save {
        id,
        name: name.into(),
        address: address.into(),
        policy,
    }
}

#[test]
fn server_edit_preserves_modified_utf8_names_and_unknown_tags() {
    let (_temp, engine, game) = fixture();
    let path = game.join("servers.dat");
    let raw = b"\x0a\0\0\x09\0\x07servers\x0a\0\0\0\x01\x08\0\x04name\0\x06\xed\xa0\xbd\xed\xb8\x80\x08\0\x02ip\0\x01a\x08\0\x02\xc0\x80\0\x06\xed\xa0\xbd\xed\xb8\x80\0\0";
    fs::write(&path, raw).unwrap();
    let editor = editor(&engine);
    let servers = editor.list_servers(()).unwrap();
    assert_eq!(servers.items[0].name, "😀");
    editor
        .update_servers(server_save(
            Some(servers.items[0].id.clone()),
            "New 😀",
            "example.invalid",
            None,
        ))
        .unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(
        bytes
            .windows(10)
            .any(|part| part == b"New \xed\xa0\xbd\xed\xb8\x80")
    );
    let root = nbt::decode(&bytes).unwrap();
    let Tag::List(_, entries) = &root["servers"] else {
        panic!()
    };
    assert_eq!(entries[0].compound().unwrap()["\0"].string(), Some("😀"));
    assert_eq!(editor.list_servers(()).unwrap().items[0].name, "New 😀");
}

fn mod_metadata() -> Vec<u8> {
    let mut raw = b"\x0a\0\x03mod".to_vec();
    for _ in 0..90 {
        raw.extend_from_slice(b"\x0a\0\x01x");
    }
    raw.extend_from_slice(b"\x09\0\x05extra\x01");
    raw.extend_from_slice(&250_005_i32.to_be_bytes());
    raw.extend((0..250_005).map(|n| (n % 251) as u8));
    raw.extend_from_slice(&[0; 91]);
    raw
}

#[test]
fn world_copy_and_rename_preserve_large_nested_mod_metadata() {
    let (_temp, engine, game) = fixture();
    let saves = game.join("saves");
    let world = saves.join("Forest");
    fs::create_dir_all(&world).unwrap();
    let extra = mod_metadata();
    let level = |name: &str| {
        let mut raw = b"\x0a\0\0\x0a\0\x04Data\x08\0\x09LevelName".to_vec();
        raw.extend_from_slice(&(name.len() as u16).to_be_bytes());
        raw.extend_from_slice(name.as_bytes());
        raw.extend_from_slice(&extra);
        raw.extend_from_slice(&[0, 0]);
        raw
    };
    let original = gzip(&level("Forest"));
    fs::write(world.join("level.dat"), &original).unwrap();
    let editor = editor(&engine);
    for (action, source, target) in [
        (
            WorldAction::Copy as fn(String) -> WorldAction,
            "Forest",
            "Copy",
        ),
        (WorldAction::Rename, "Copy", "Renamed"),
    ] {
        assert!(
            editor
                .list_content(Worlds)
                .unwrap()
                .items
                .iter()
                .any(|item| item.name == source)
        );
        editor
            .edit_files(world_edit(&game, source, action(target.into())))
            .unwrap();
        let mut output = Vec::new();
        std::io::Read::read_to_end(
            &mut flate2::read::GzDecoder::new(
                fs::File::open(saves.join(target).join("level.dat")).unwrap(),
            ),
            &mut output,
        )
        .unwrap();
        assert!(output == level(target));
        assert!(
            editor
                .list_content(Worlds)
                .unwrap()
                .items
                .iter()
                .any(|item| item.name == target)
        );
        assert_eq!(fs::read(world.join("level.dat")).unwrap(), original);
    }
}

#[test]
fn server_edits_keep_large_nested_metadata_with_its_original_entry() {
    let (_temp, engine, game) = fixture();
    let path = game.join("servers.dat");
    let extra = mod_metadata();
    let document = |order: [&str; 3]| {
        let mut raw =
            b"\x0a\0\0\x03\0\x0bDataVersion\0\0\x0e\x74\x09\0\x07servers\x0a\0\0\0\x03".to_vec();
        for name in order {
            raw.extend_from_slice(b"\x08\0\x02ip\0\x09localhost");
            if matches!(name, "Old" | "New") {
                raw.extend_from_slice(&extra);
            }
            raw.extend_from_slice(b"\x08\0\x04name");
            raw.extend_from_slice(&(name.len() as u16).to_be_bytes());
            raw.extend_from_slice(name.as_bytes());
            raw.push(0);
        }
        raw.push(0);
        raw
    };
    fs::write(&path, document(["Old", "Second", "Third"])).unwrap();
    let editor = editor(&engine);
    let list = editor.list_servers(()).unwrap();
    assert_eq!(list.items[0].name, "Old");
    editor
        .update_servers(ServerEdit::Move {
            id: list.items[0].id.clone(),
            direction: ServerMove::To(list.items[2].id.clone()),
        })
        .unwrap();
    assert!(fs::read(&path).unwrap() == document(["Second", "Third", "Old"]));
    let list = editor.list_servers(()).unwrap();
    editor
        .update_servers(server_save(
            Some(list.items[2].id.clone()),
            "New",
            "localhost",
            None,
        ))
        .unwrap();
    assert_eq!(editor.list_servers(()).unwrap().items[2].name, "New");
    assert!(fs::read(path).unwrap() == document(["Second", "Third", "New"]));
}

#[test]
fn adding_a_name_or_a_server_does_not_expand_unrelated_byte_lists() {
    let (_temp, engine, game) = fixture();
    let editor = editor(&engine);
    let payload = |name: &str, tag: Tag, count: usize| {
        let root = Tag::Compound(Compound::from([
            (name.into(), tag),
            ("extra".into(), Tag::List(1, vec![Tag::Byte(23); count])),
        ]));
        nbt::encode(&root).unwrap()
    };
    let world = game.join("saves/Forest");
    fs::create_dir_all(&world).unwrap();
    let original = payload("Data", Tag::Compound(Compound::new()), 249_997);
    fs::write(world.join("level.dat"), gzip(&original)).unwrap();
    editor
        .edit_files(world_edit(
            &game,
            "Forest",
            WorldAction::Rename("River".into()),
        ))
        .unwrap();
    let loaded = worlds::read_world(&game.join("saves/River")).unwrap();
    assert_eq!(
        loaded["Data"].compound().unwrap()["LevelName"].string(),
        Some("River")
    );
    assert!(
        matches!(&loaded["extra"], Tag::Opaque(9, raw) if raw.len() == 250_002 && raw[5..].iter().all(|byte| *byte == 23))
    );
    let path = game.join("servers.dat");
    let original = payload("servers", Tag::List(10, Vec::new()), 249_997);
    fs::write(&path, &original).unwrap();
    editor
        .update_servers(server_save(None, "New", "localhost", None))
        .unwrap();
    assert_eq!(editor.list_servers(()).unwrap().items[0].name, "New");
    let updated = fs::read(path).unwrap();
    assert!(updated.starts_with(&original[..original.len() - 6]));
}

fn full_document(name: &str, value: Tag) -> Vec<u8> {
    let root = Tag::Compound(Compound::from([(name.into(), value)]));
    let mut bytes = nbt::encode(&root).unwrap();
    assert_eq!(bytes.pop(), Some(0));
    bytes.extend_from_slice(b"\x09\0\x05extra\x01");
    let count = nbt::LIMIT - bytes.len() - 5;
    bytes.extend_from_slice(&(count as i32).to_be_bytes());
    bytes.resize(nbt::LIMIT, 0);
    bytes
}

#[test]
fn world_edits_never_publish_a_level_that_cannot_be_reopened() {
    let (_temp, engine, game) = fixture();
    let saves = game.join("saves");
    let world = saves.join("Forest");
    fs::create_dir_all(&world).unwrap();
    let bytes = gzip(&full_document("Data", Tag::Compound(Compound::new())));
    fs::write(world.join("level.dat"), &bytes).unwrap();
    let editor = editor(&engine);
    for action in [
        WorldAction::Copy("New".into()),
        WorldAction::Rename("New".into()),
    ] {
        let item = &editor.list_content(Worlds).unwrap().items[0];
        assert_eq!(item.name, "Forest");
        assert!(item.world_identity.is_some());
        let result = editor.edit_files(world_edit(&game, "Forest", action));
        assert!(result.is_err());
        assert!(!saves.join("New").exists());
        assert_eq!(fs::read(world.join("level.dat")).unwrap(), bytes);
        assert!(worlds::read_world(&world).is_ok());
    }
}

#[test]
fn server_edits_never_publish_a_list_that_cannot_be_reopened() {
    let (_temp, engine, game) = fixture();
    let path = game.join("servers.dat");
    let bytes = full_document("servers", Tag::List(10, Vec::new()));
    fs::write(&path, &bytes).unwrap();
    let editor = editor(&engine);
    assert!(editor.list_servers(()).unwrap().items.is_empty());
    let add = server_save(None, "New", "localhost", None);
    assert!(editor.update_servers(add).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(editor.list_servers(()).unwrap().items.is_empty());
}

#[test]
fn malformed_modified_utf8_cannot_overwrite_worlds_or_servers() {
    let (_temp, engine, game) = fixture();
    let saves = game.join("saves");
    let original = saves.join("Forest");
    fs::create_dir_all(&original).unwrap();
    let raw = b"\x0a\0\0\x0a\0\x04Data\x08\0\x09LevelName\0\x03\xed\xa0\x80\0\0";
    let level = gzip(raw);
    fs::write(original.join("level.dat"), &level).unwrap();
    for action in [
        WorldAction::Copy("New".into()),
        WorldAction::Rename("New".into()),
    ] {
        assert!(
            editor(&engine)
                .edit_files(world_edit(&game, "Forest", action))
                .is_err()
        );
        assert!(!saves.join("New").exists());
        assert_eq!(fs::read(original.join("level.dat")).unwrap(), level);
    }
    let path = game.join("servers.dat");
    let invalid_key = b"\x0a\0\0\x08\0\x03\xed\xb0\x80\0\0\0";
    fs::write(&path, invalid_key).unwrap();
    assert!(
        editor(&engine)
            .update_servers(server_save(None, "Other", "example.invalid", None))
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), invalid_key);
}

#[test]
fn server_list_before_first_launch_stays_empty_until_a_server_is_added() {
    let (_temp, engine, game) = fixture();
    fs::remove_dir(&game).unwrap();
    let target = game.parent().unwrap().join("minecraft");
    let editor = editor(&engine);
    assert!(editor.list_servers(()).unwrap().items.is_empty());
    assert!(!target.exists());
    editor
        .update_servers(server_save(None, "Example", "localhost", None))
        .unwrap();
    assert!(target.join("servers.dat").is_file());
    assert_eq!(editor.list_servers(()).unwrap().items[0].name, "Example");
}

#[test]
fn invalid_or_stale_server_edits_never_rewrite_the_list() {
    let (_temp, engine, game) = fixture();
    let editor = editor(&engine);
    assert!(engine.list_servers(()).is_err());
    assert!(
        engine
            .update_servers(server_save(None, "Outside", "localhost", None))
            .is_err()
    );
    let list = editor
        .update_servers(server_save(None, " Local ", " localhost ", None))
        .unwrap();
    let path = game.join("servers.dat");
    let first = &list.items[0];
    assert_eq!(first.name, "Local");
    assert_eq!(first.address, "localhost");
    assert_eq!(first.policy, ServerPolicy::Ask);
    let before = fs::read(&path).unwrap();
    for edit in [
        server_save(None, " ", "localhost", None),
        server_save(None, "invalid", "bad host", None),
        server_save(None, &"x".repeat(256), "localhost", None),
        ServerEdit::Remove(Vec::new()),
        ServerEdit::Remove(vec![first.id.clone(), first.id.clone()]),
        ServerEdit::Remove(vec![first.id.clone(), "1:missing".into()]),
        ServerEdit::Move {
            id: first.id.clone(),
            direction: ServerMove::To("1:missing".into()),
        },
    ] {
        assert!(editor.update_servers(edit).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    for direction in [ServerMove::Up, ServerMove::Down] {
        let old = path.snapshot().unwrap().ino();
        editor
            .update_servers(ServerEdit::Move {
                id: first.id.clone(),
                direction,
            })
            .unwrap();
        assert_eq!(path.snapshot().unwrap().ino(), old);
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

#[test]
fn saved_server_reorder_and_policy_edits_preserve_unknown_server_and_root_data() {
    let (_temp, engine, game) = fixture();
    let path = game.join("servers.dat");
    let mut entries = Vec::new();
    for name in ["First", "Second", "Third"] {
        entries.push(Tag::Compound(Compound::from([
            ("name".into(), Tag::String(name.into())),
            ("ip".into(), Tag::String("example.invalid".into())),
            ("acceptTextures".into(), Tag::Byte(1)),
            ("hidden".into(), Tag::Byte(1)),
            (
                "extra".into(),
                Tag::Opaque(12, vec![0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 7]),
            ),
        ])));
    }
    let root = Tag::Compound(Compound::from([
        ("servers".into(), Tag::List(10, entries)),
        ("DataVersion".into(), Tag::Int(4321)),
    ]));
    fs::write(&path, nbt::encode(&root).unwrap()).unwrap();
    let editor = editor(&engine);
    let servers = editor.list_servers(()).unwrap().items;
    editor
        .update_servers(ServerEdit::Move {
            id: servers[0].id.clone(),
            direction: ServerMove::To(servers[2].id.clone()),
        })
        .unwrap();
    let servers = editor.list_servers(()).unwrap().items;
    assert_eq!(servers[0].name, "Second");
    assert_eq!(servers[2].name, "First");
    editor
        .update_servers(server_save(
            Some(servers[2].id.clone()),
            "Updated",
            "example.invalid",
            None,
        ))
        .unwrap();
    let next = editor.list_servers(()).unwrap();
    assert_eq!(next.items[2].policy, ServerPolicy::Always);
    editor
        .update_servers(server_save(
            Some(next.items[2].id.clone()),
            "Updated",
            "example.invalid",
            Some(ServerPolicy::Ask),
        ))
        .unwrap();
    let root = nbt::decode(&fs::read(&path).unwrap()).unwrap();
    assert!(matches!(root["DataVersion"], Tag::Int(4321)));
    let Tag::List(10, entries) = &root["servers"] else {
        panic!()
    };
    let fields = entries[2].compound().unwrap();
    assert!(!fields.contains_key("acceptTextures"));
    assert!(matches!(fields["hidden"], Tag::Byte(1)));
    assert!(
        matches!(&fields["extra"], Tag::Opaque(12, bytes) if bytes == &[0,0,0,1,0,0,0,0,0,0,0,7])
    );
}

#[test]
fn saved_servers_preserve_unknown_nbt_and_refuse_stale_ids() {
    let (_temp, engine, game) = fixture();
    let path = game.join("servers.dat");
    let mut root = Compound::new();
    root.insert("other".into(), Tag::Int(51));
    root.insert(
        "servers".into(),
        Tag::List(
            10,
            vec![Tag::Compound(Compound::from([
                ("name".into(), Tag::String("Home".into())),
                ("ip".into(), Tag::String("example.invalid".into())),
                ("custom".into(), Tag::Long(99)),
            ]))],
        ),
    );
    fs::write(&path, nbt::encode(&Tag::Compound(root)).unwrap()).unwrap();
    let editor = editor(&engine);
    let old = editor.list_servers(()).unwrap().items[0].id.clone();
    let edit = server_save(
        Some(old),
        "Updated",
        "example.invalid",
        Some(ServerPolicy::Never),
    );
    editor.update_servers(edit.clone()).unwrap();
    let changed = fs::read(&path).unwrap();
    assert!(editor.update_servers(edit).is_err());
    assert_eq!(fs::read(&path).unwrap(), changed);
    let root = nbt::decode(&changed).unwrap();
    assert!(matches!(root["other"], Tag::Int(51)));
    let Tag::List(_, entries) = &root["servers"] else {
        panic!()
    };
    assert_eq!(entries[0].compound().unwrap()["custom"].long(), Some(99));
    editor
        .update_servers(server_save(
            None,
            "Other",
            "example.invalid:1234",
            Some(ServerPolicy::Always),
        ))
        .unwrap();
    let servers = editor.list_servers(()).unwrap().items;
    assert_eq!(servers[0].policy, ServerPolicy::Never);
    assert_eq!(servers[1].policy, ServerPolicy::Always);
    editor
        .update_servers(ServerEdit::Move {
            id: servers[1].id.clone(),
            direction: ServerMove::Up,
        })
        .unwrap();
    let servers = editor.list_servers(()).unwrap().items;
    assert_eq!(servers[0].name, "Other");
    editor
        .update_servers(ServerEdit::Remove(
            servers.into_iter().map(|item| item.id).collect(),
        ))
        .unwrap();
    assert!(editor.list_servers(()).unwrap().items.is_empty());
}

#[test]
fn local_resource_import_checks_identity_and_batch_publication() {
    let (_temp, engine, game) = fixture();
    let source = engine.home.join("Canopy.jar");
    zip(
        &source,
        &[(
            "fabric.mod.json",
            br#"{"id":"qa_canopy","name":"Canopy","version":"1.0"}"#,
        )],
    );
    let target = || {
        let result = engine.instances_resource_target(source.clone()).unwrap();
        assert_eq!(result.name, "Canopy.jar");
        let choice = result
            .instances
            .into_iter()
            .find(|item| item.id == "Seed")
            .unwrap();
        assert!(choice.compatible && choice.available);
        choice
    };
    let chosen = target();
    fs::write(
        game.parent().unwrap().join("instance.cfg"),
        "InstanceType=OneSix\nname=Changed\n",
    )
    .unwrap();
    assert_eq!(
        engine.install_resource(chosen).unwrap_err(),
        "The destination changed. Open the resource again and choose an instance."
    );
    assert!(!game.join("mods").exists());
    let chosen = target();
    zip(
        &source,
        &[("fabric.mod.json", br#"{"id":"changed","name":"Changed"}"#)],
    );
    assert_eq!(
        engine.install_resource(chosen).unwrap_err(),
        "The resource changed. Open the file again before importing it."
    );
    assert!(!game.join("mods/Canopy.jar").exists());
    engine.install_resource(target()).unwrap();
    assert_eq!(list(&engine, Mods).items[0].name, "Changed");
    let extra = engine.home.join("Other.jar");
    fs::write(&extra, b"opaque synthetic mod").unwrap();
    assert!(
        editor(&engine)
            .edit_files((Mods, FileEdit::Add(vec![extra, source])))
            .is_err()
    );
    assert!(!game.join("mods/Other.jar").exists());
    symlink(&engine.home, game.join("resourcepacks")).unwrap();
    assert!(editor(&engine).list_content(ResourcePacks).is_err());
}

#[test]
fn resource_and_screenshot_actions_require_the_files_selected_before_confirmation() {
    use ContentFolder::Screenshots;
    let (_temp, engine, game) = fixture();
    let editor = editor(&engine);
    let shots = game.join("screenshots");
    fs::create_dir_all(&shots).unwrap();
    fs::write(shots.join("first.png"), b"one").unwrap();
    fs::write(shots.join("second.png"), b"two").unwrap();
    let listed = list(&engine, Screenshots);
    let select = |id| {
        listed
            .items
            .iter()
            .find(|item| item.id == id)
            .unwrap()
            .file_selection()
    };
    let second = select("second.png");
    let removal = FileEdit::TrashScreenshots {
        files: vec![select("first.png"), second.clone()],
        allow_permanent_delete: true,
    };
    fs::write(shots.join("replacement"), b"two").unwrap();
    fs::rename(shots.join("replacement"), shots.join("second.png")).unwrap();
    let fresh = shots.join("second.png").linked_snapshot().unwrap();
    let rename = FileEdit::RenameScreenshot {
        file: second,
        name: "new.png".into(),
    };
    for edit in [removal, rename] {
        assert!(
            editor
                .edit_files((Screenshots, edit))
                .unwrap_err()
                .contains("screenshot changed")
        );
        assert_eq!(fs::read(shots.join("first.png")).unwrap(), b"one");
        assert_eq!(
            revision(&shots.join("second.png").linked_snapshot().unwrap()),
            revision(&fresh)
        );
        assert!(!shots.join("new.png").exists());
    }
    let mods = game.join("mods");
    fs::create_dir_all(&mods).unwrap();
    fs::write(mods.join("one.jar"), b"one").unwrap();
    fs::write(mods.join("two.jar"), b"two").unwrap();
    let files = list(&engine, Mods)
        .items
        .iter()
        .map(ContentItem::file_selection)
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 2);
    fs::write(mods.join("two.jar"), b"changed in place").unwrap();
    for action in [ResourceAction::Enable(false), ResourceAction::Trash] {
        let edit = ResourceEdit {
            files: files.clone(),
            action,
            confirmation: None,
        };
        assert!(
            editor
                .edit_resources((Mods, edit))
                .unwrap_err()
                .contains("content changed")
        );
        assert_eq!(fs::read(mods.join("one.jar")).unwrap(), b"one");
        assert_eq!(fs::read(mods.join("two.jar")).unwrap(), b"changed in place");
    }
    let files = list(&engine, Mods)
        .items
        .iter()
        .map(ContentItem::file_selection)
        .collect::<Vec<_>>();
    let toggle = ResourceEdit {
        files,
        action: ResourceAction::Enable(false),
        confirmation: None,
    };
    let ResourceResult::Toggled(updated) = editor.edit_resources((Mods, toggle)).unwrap() else {
        panic!()
    };
    let enabled = ResourceEdit {
        files: updated
            .resource_changes
            .into_iter()
            .map(|change| FileSelection {
                id: change.to,
                revision: change.revision,
            })
            .collect(),
        action: ResourceAction::Enable(true),
        confirmation: None,
    };
    editor.edit_resources((Mods, enabled)).unwrap();
    assert_eq!(fs::read(mods.join("two.jar")).unwrap(), b"changed in place");
}

#[test]
fn mixed_loader_dependency_prompts_follow_archive_order_and_recheck_pending_changes() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    fs::create_dir(&mods).unwrap();
    let base = mods.join("Base.jar");
    let child = mods.join("Child.jar");
    zip(
        &base,
        &[("fabric.mod.json", br#"{"id":"base","name":"Base"}"#)],
    );
    let forge = (
        "META-INF/mods.toml",
        br#"[[mods]]
modId = "child"
displayName = "Forge Child"
version = "1"
[[dependencies.child]]
modId = "base"
mandatory = true
"#
        .as_slice(),
    );
    let fabric = (
        "fabric.mod.json",
        br#"{"id":"child","name":"Fabric Child"}"#.as_slice(),
    );
    let editor = editor(&engine);
    let disable = || ResourceEdit {
        files: vec![
            list(&engine, Mods)
                .items
                .iter()
                .find(|item| item.id == "Base.jar")
                .unwrap()
                .file_selection(),
        ],
        action: ResourceAction::Enable(false),
        confirmation: None,
    };
    let prompt = |edit: ResourceEdit| {
        let ResourceResult::Confirm {
            token,
            related,
            enable,
        } = editor.edit_resources((Mods, edit)).unwrap()
        else {
            panic!("Expected the Forge dependency prompt");
        };
        assert_eq!(related, ["Forge Child (Child.jar)"]);
        assert!(!enable);
        assert!(base.exists() && child.exists());
        token
    };

    zip(&child, &[forge, fabric]);
    let mut edit = disable();
    let token = prompt(edit.clone());
    edit.confirmation = Some(RelatedChoice {
        token: token.clone(),
        apply: true,
    });
    zip(&mods.join("replacement"), &[forge, fabric]);
    fs::rename(mods.join("replacement"), &child).unwrap();
    let replacement = prompt(edit.clone());
    assert_ne!(replacement, token);
    edit.confirmation = Some(RelatedChoice {
        token: replacement,
        apply: true,
    });
    let ResourceResult::Toggled(result) = editor.edit_resources((Mods, edit)).unwrap() else {
        panic!("Expected both mods to be disabled");
    };
    assert_eq!(result.resource_changes.len(), 2);
    assert!(mods.join("Base.jar.disabled").exists() && mods.join("Child.jar.disabled").exists());

    fs::rename(mods.join("Base.jar.disabled"), &base).unwrap();
    fs::remove_file(mods.join("Child.jar.disabled")).unwrap();
    zip(&child, &[fabric, forge]);
    let ResourceResult::Toggled(result) = editor.edit_resources((Mods, disable())).unwrap() else {
        panic!("Expected the Fabric descriptor to take precedence");
    };
    assert_eq!(result.resource_changes.len(), 1);
    assert!(mods.join("Base.jar.disabled").exists() && child.exists());
}

#[test]
fn installed_pack_columns_map_ranges_and_sort_by_numeric_format() {
    let (_temp, engine, game) = fixture();
    for (folder, expected) in [
        (ResourcePacks, "8 (1.18 - 1.18.2)"),
        (DataPacks(None), "8 (1.18 - 1.18.1)"),
    ] {
        let path = game.join(folder.key());
        fs::create_dir(&path).unwrap();
        zip(
            &path.join("A.zip"),
            &[("pack.mcmeta", br#"{"pack":{"pack_format":15}}"#)],
        );
        zip(
            &path.join("B.zip"),
            &[("pack.mcmeta", br#"{"pack":{"pack_format":8}}"#)],
        );
        fs::create_dir(path.join("C")).unwrap();
        fs::write(
            path.join("C/pack.mcmeta"),
            br#"{"pack":{"min_format":[15,0],"max_format":16}}"#,
        )
        .unwrap();
        let rows = list(&engine, folder).items;
        assert_eq!(rows[0].resource_cells[3], "15 (1.20 - 1.20.1)");
        assert_eq!(rows[1].resource_cells[3], expected);
        assert_eq!(rows[2].resource_cells[3], "[15 - 16] (1.20 - 23w31a)");
        assert_eq!(
            rows[0].resource_details.as_ref().unwrap().pack_format,
            Some(15)
        );
        assert_eq!(rows[2].resource_details.as_ref().unwrap().pack_format, None);
        assert_eq!(
            rows.iter()
                .map(|row| row.resource_ranks[3])
                .collect::<Vec<_>>(),
            [2, 1, 0]
        );
    }
}

#[test]
fn mod_exports_preserve_full_metadata_and_unindexed_stems_without_expanding_gui_rows() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    fs::create_dir_all(&mods).unwrap();
    let name = "Long name ".repeat(40);
    let version = "1234567890".repeat(40);
    let descriptor = json!({"id":"long","name":name,"version":version});
    zip(
        &mods.join("Long.jar"),
        &[("fabric.mod.json", descriptor.to_string().as_bytes())],
    );
    fs::write(mods.join("Example.jar.disabled"), b"opaque").unwrap();
    let rows = list(&engine, Mods).items;
    assert_eq!(rows[0].name, "Example.jar");
    assert_eq!(rows[1].name, format!("{}…", &name[..255]));
    assert_eq!(rows[1].resource_cells[2], format!("{}…", &version[..255]));
    let export = |id: &str, format: &str| {
        editor(&engine)
            .export_mod_metadata((
                Mods,
                ResourceExport {
                    ids: vec![id.to_owned()],
                    format: format.into(),
                    fields: 4,
                    template: "{name}|{mod_id}|{version}".into(),
                },
            ))
            .unwrap()
            .0
    };
    assert_eq!(export("Example.jar.disabled", "custom"), "Example|Example|");
    assert_eq!(
        export("Long.jar", "custom"),
        format!("{name}|long|{version}")
    );
    let data: serde_json::Value = serde_json::from_str(&export("Long.jar", "json")).unwrap();
    assert_eq!(data[0]["name"], name);
    assert_eq!(data[0]["version"], version);
    for (filename, descriptor) in [
        ("Legacy.jar", br#"[{"modid":"child"}]"#.as_slice()),
        (
            "Sample.jar.disabled",
            br#"[{"modid":"child","name":"Example Mod"}]"#.as_slice(),
        ),
    ] {
        zip(&mods.join(filename), &[("mcmod.info", descriptor)]);
        let archive = filename.trim_end_matches(".disabled");
        let stem = archive.trim_end_matches(".jar");
        assert_eq!(export(filename, "custom"), format!("{stem}|child|"));
        let row = list(&engine, Mods)
            .items
            .into_iter()
            .find(|row| row.id == filename)
            .unwrap();
        assert_eq!(row.name, archive);
    }
}

#[test]
fn mod_exports_preserve_fallback_ids_versions_and_safe_forge_homepages() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    fs::create_dir_all(mods.join(".index")).unwrap();
    fs::write(mods.join("Base.jar"), b"opaque").unwrap();
    fs::write(mods.join("Other.nilmod.disabled"), b"opaque").unwrap();
    fs::write(
        mods.join(".index/base.pw.toml"),
        r#"name = "Tracked"
filename = "Base.jar"
[download]
mode = "url"
[update.modrinth]
mod-id = "base"
version = "v123"
"#,
    )
    .unwrap();
    zip(
        &mods.join("Legacy.jar"),
        &[(
            "mcmod.info",
            br#"[{"modid":"legacy","url":"example.invalid/project"}]"#,
        )],
    );
    zip(
        &mods.join("Forge.jar"),
        &[(
            "META-INF/mods.toml",
            br#"displayURL = "example.invalid/forge"
[[mods]]
modId = "forge"
version = "2"
"#,
        )],
    );
    zip(
        &mods.join("Unsafe.jar"),
        &[(
            "mcmod.info",
            br#"[{"modid":"unsafe","url":"user@example.invalid"}]"#,
        )],
    );
    let export = |id: &str, format: &str| {
        editor(&engine)
            .export_mod_metadata((
                Mods,
                ResourceExport {
                    ids: vec![id.to_owned()],
                    format: format.into(),
                    fields: 6,
                    template: if format == "custom" {
                        "{mod_id},{version},{url}".into()
                    } else {
                        String::new()
                    },
                },
            ))
            .unwrap()
            .0
    };
    assert_eq!(
        export("Base.jar", "custom"),
        "Tracked,v123,https://modrinth.com/mod/base"
    );
    assert!(export("Base.jar", "json").contains(r#""version":"v123""#));
    assert_eq!(export("Other.nilmod.disabled", "custom"), "Other,,");
    assert_eq!(
        export("Legacy.jar", "custom"),
        "legacy,,http://example.invalid/project"
    );
    assert_eq!(
        export("Forge.jar", "custom"),
        "forge,2,http://example.invalid/forge"
    );
    assert_eq!(export("Unsafe.jar", "custom"), "unsafe,,");
}

#[test]
fn related_mods_require_confirmation_and_export_is_safe() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    fs::create_dir(&mods).unwrap();
    zip(&mods.join("Aster.jar"),&[("fabric.mod.json",br#"{"id":"qa_base","version":"1.0","name":"Aster","contact":{"homepage":"https://example.invalid/wool?a=1&b=2"}}"#)]);
    zip(&mods.join("Birch.jar"),&[("fabric.mod.json",br#"{"id":"qa_child","version":"2.0","name":"=Wool & <Yarrow>","depends":{"qa_base":"*"},"contact":{"homepage":"file:///synthetic"}}"#)]);
    let editor = editor(&engine);
    let mut params = ResourceEdit {
        files: vec![
            list(&engine, Mods)
                .items
                .iter()
                .find(|item| item.id == "Aster.jar")
                .unwrap()
                .file_selection(),
        ],
        action: ResourceAction::Enable(false),
        confirmation: None,
    };
    let ResourceResult::Confirm {
        token,
        related,
        enable: false,
    } = editor.edit_resources((Mods, params.clone())).unwrap()
    else {
        panic!("expected confirmation")
    };
    assert_eq!(related, ["=Wool & <Yarrow> (Birch.jar)"]);
    assert!(mods.join("Aster.jar").exists());
    params.confirmation = Some(RelatedChoice { token, apply: true });
    let ResourceResult::Toggled(applied) = editor.edit_resources((Mods, params)).unwrap() else {
        panic!("expected toggles")
    };
    assert_eq!(applied.resource_changes.len(), 2);
    assert!(mods.join("Aster.jar.disabled").is_file() && mods.join("Birch.jar.disabled").is_file());
    let export = |format: &str| {
        editor
            .export_mod_metadata((
                Mods,
                ResourceExport {
                    ids: vec![],
                    format: format.into(),
                    fields: 2,
                    template: String::new(),
                },
            ))
            .unwrap()
            .0
    };
    assert!(export("html").contains("https://example.invalid/wool?a=1&amp;b=2"));
    assert!(export("html").contains("=Wool &amp; &lt;Yarrow&gt;"));
    assert!(!export("html").contains("file:"));
    assert!(export("csv").contains("'=Wool & <Yarrow>,"));
}

#[test]
fn mod_metadata_save_bounds_output_and_preserves_invalid_destinations() {
    let (_temp, engine, game) = fixture();
    let editor = editor(&engine);
    let target = game.join("export.txt");
    let save = |path: &Path, text: String| {
        editor.save_mod_metadata(ModMetadataSave {
            path: path.to_owned(),
            text,
        })
    };
    let preview = "é".repeat(1024 * 1024);
    save(&target, preview.clone()).unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), preview);
    assert!(save(&target, format!("{preview}a")).is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), preview);
    fs::write(&target, vec![0; 2 * 1024 * 1024 + 1]).unwrap();
    save(&target, "replacement".into()).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"replacement");
    let large = fs::File::create(&target).unwrap();
    large.set_len(16 * 1024 * 1024 + 1).unwrap();
    assert!(save(&target, "short".into()).is_err());
    assert_eq!(large.snapshot().unwrap().len(), 16 * 1024 * 1024 + 1);

    let original = game.join("original.txt");
    fs::write(&original, b"original").unwrap();
    fs::remove_file(&target).unwrap();
    symlink(&original, &target).unwrap();
    assert!(save(&target, "link".into()).is_err());
    fs::remove_file(&target).unwrap();
    fs::hard_link(&original, &target).unwrap();
    assert!(save(&target, "hard link".into()).is_err());
    symlink(&game, game.join("alias")).unwrap();
    for path in [
        game.join("alias/output.txt"),
        game.join("../output.txt"),
        PathBuf::from("output.txt"),
        game.clone(),
    ] {
        assert!(save(&path, "invalid".into()).is_err());
    }
    assert_eq!(fs::read(original).unwrap(), b"original");
    assert_eq!(fs::read(target).unwrap(), b"original");
    assert!(!game.join("output.txt").exists());
    assert!(!game.parent().unwrap().join("output.txt").exists());
}

#[cfg(feature = "qa-fixtures")]
#[test]
fn mod_metadata_save_rechecks_held_destinations_and_shutdown() {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    for change in [
        "arrival",
        "replacement",
        "edit",
        "folder",
        "instance",
        "shutdown",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let guest = home.join("SheepQA");
        let gate = guest.join("runtime").join(format!(
            ".hold-stage-mod-metadata-export-{}",
            std::process::id()
        ));
        fs::create_dir_all(&gate).unwrap();
        fs::write(guest.join(".guest-only"), []).unwrap();
        let (engine, _) = Engine::open(guest.join("sheep"), home.clone()).unwrap();
        let instance = engine.data.join("instances/Seed");
        fs::create_dir_all(&instance).unwrap();
        let config = instance.join("instance.cfg");
        fs::write(&config, "InstanceType=OneSix\nname=Seed\n").unwrap();
        let editor = editor(&engine);
        let directory = home.join("output");
        fs::create_dir(&directory).unwrap();
        let target = directory.join("export.txt");
        if change != "arrival" {
            fs::write(&target, b"original").unwrap();
        }
        let save = ModMetadataSave {
            path: target.clone(),
            text: "preview".into(),
        };
        let task = thread::spawn(move || editor.save_mod_metadata(save));
        let deadline = Instant::now() + Duration::from_secs(5);
        while !fs::read_dir(&directory).unwrap().flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".sheep-document-")
                && fs::read(entry.path()).is_ok_and(|data| data == b"preview")
        }) {
            assert!(Instant::now() < deadline && !task.is_finished(), "{change}");
            thread::sleep(Duration::from_millis(5));
        }
        let moved = home.join("moved");
        match change {
            "arrival" | "edit" => fs::write(&target, b"external").unwrap(),
            "replacement" => {
                fs::remove_file(&target).unwrap();
                fs::write(&target, b"original").unwrap();
            }
            "folder" => {
                fs::rename(&directory, &moved).unwrap();
                fs::create_dir(&directory).unwrap();
                fs::write(&target, b"external").unwrap();
            }
            "instance" => {
                fs::rename(&instance, home.join("previous")).unwrap();
                fs::create_dir(&instance).unwrap();
                fs::write(&config, "InstanceType=OneSix\nname=Seed\n").unwrap();
            }
            "shutdown" => engine.shutdown(),
            _ => unreachable!(),
        }
        let identity = target.snapshot().unwrap().ino();
        fs::remove_dir(&gate).unwrap();
        assert!(task.join().unwrap().is_err(), "{change}");
        assert_eq!(target.snapshot().unwrap().ino(), identity);
        let expected = match change {
            "arrival" | "edit" | "folder" => b"external",
            _ => b"original",
        };
        assert_eq!(fs::read(&target).unwrap(), expected);
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        if change == "folder" {
            assert_eq!(fs::read(moved.join("export.txt")).unwrap(), b"original");
            assert_eq!(fs::read_dir(&moved).unwrap().count(), 1);
        }
    }
}

#[test]
fn resource_preferences_bind_to_the_selected_instance_and_validate_the_folder() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    fs::create_dir_all(&mods).unwrap();
    fs::write(mods.join("Ash.jar.disabled"), b"original").unwrap();
    let editor = editor(&engine);
    let config = game.parent().unwrap().join("instance.cfg");
    let by_name = || SortEdit::Column {
        column: "Name".into(),
        descending: true,
    };
    let before = fs::read(&config).unwrap();
    assert!(engine.set_resource_channel((Mods, "beta".into())).is_err());
    assert!(editor.set_resource_channel((Mods, "daily".into())).is_err());
    assert!(
        editor
            .set_resource_channel((Worlds, "beta".into()))
            .is_err()
    );
    assert!(editor.save_resource_sort((Worlds, by_name())).is_err());
    assert!(
        editor
            .save_resource_sort((Mods, SortEdit::Manual(vec!["Ash.jar".into(); 2])))
            .is_err()
    );
    assert!(
        editor
            .set_mod_update_lock(("../Ash.jar".into(), true))
            .is_err()
    );
    assert_eq!(fs::read(&config).unwrap(), before);

    editor.set_resource_channel((Mods, "beta".into())).unwrap();
    editor
        .set_resource_channel((ResourcePacks, "release".into()))
        .unwrap();
    editor
        .set_mod_update_lock(("Ash.jar.disabled".into(), true))
        .unwrap();
    let order = editor.save_resource_sort((Mods, by_name())).unwrap();
    assert_eq!(order.column, "Name");
    assert!(order.descending);
    let rows = list(&engine, Mods);
    assert_eq!(rows.column_preferences.resource_sort, Some(order));
    assert_eq!(rows.update_channel.as_deref(), Some("beta"));
    assert_eq!(
        list(&engine, ResourcePacks).update_channel.as_deref(),
        Some("release")
    );
    assert!(rows.items[0].update_locked);
    fs::rename(mods.join("Ash.jar.disabled"), mods.join("Ash.jar")).unwrap();
    assert!(list(&engine, Mods).items[0].update_locked);
    editor
        .set_mod_update_lock(("Ash.jar".into(), false))
        .unwrap();
    assert!(!list(&engine, Mods).items[0].update_locked);
    let saved = fs::read(&config).unwrap();
    fs::write(mods.join("Ash.jar.disabled"), b"duplicate").unwrap();
    assert!(
        editor
            .set_mod_update_lock(("Ash.jar".into(), true))
            .is_err()
    );
    assert_eq!(fs::read(&config).unwrap(), saved);

    let instance = game.parent().unwrap();
    fs::rename(instance, instance.with_file_name("Previous")).unwrap();
    fs::create_dir_all(&mods).unwrap();
    fs::write(&config, &saved).unwrap();
    fs::write(mods.join("Ash.jar"), b"replacement").unwrap();
    assert!(editor.set_resource_channel((Mods, "alpha".into())).is_err());
    assert!(
        editor
            .set_mod_update_lock(("Ash.jar".into(), true))
            .is_err()
    );
    assert!(editor.save_resource_sort((Mods, by_name())).is_err());
    assert_eq!(fs::read(&config).unwrap(), saved);
    assert_eq!(fs::read(mods.join("Ash.jar")).unwrap(), b"replacement");
}

#[test]
fn screenshot_edits_validate_the_entire_selection_before_changing_files() {
    use ContentFolder::Screenshots;

    let (_temp, engine, game) = fixture();
    let editor = editor(&engine);
    let images = game.join("screenshots");
    fs::create_dir_all(&images).unwrap();
    fs::write(images.join("Meadow.png"), b"first").unwrap();
    fs::write(images.join("Lake.jpeg"), b"second").unwrap();
    symlink("Lake.jpeg", images.join("Link.jpg")).unwrap();
    let meadow = list(&engine, Screenshots)
        .items
        .iter()
        .find(|item| item.id == "Meadow.png")
        .unwrap()
        .file_selection();
    let rename = |name: &str| FileEdit::RenameScreenshot {
        file: meadow.clone(),
        name: name.into(),
    };
    assert!(editor.edit_files((Worlds, rename("Other.png"))).is_err());
    for invalid in ["../Other.png", "Lake.jpeg", "Link.jpg", "Other.txt"] {
        assert!(editor.edit_files((Screenshots, rename(invalid))).is_err());
    }
    for invalid in ["Meadow.png", "Missing.png", "Link.jpg", "../Lake.jpeg"] {
        let removal = FileEdit::TrashScreenshots {
            files: vec![
                meadow.clone(),
                FileSelection {
                    id: invalid.into(),
                    ..meadow.clone()
                },
            ],
            allow_permanent_delete: true,
        };
        assert!(editor.edit_files((Screenshots, removal)).is_err());
        assert_eq!(fs::read(images.join("Meadow.png")).unwrap(), b"first");
    }
    editor
        .edit_files((Screenshots, rename(" Hills.png ")))
        .unwrap();
    assert!(!images.join("Meadow.png").exists());
    assert_eq!(fs::read(images.join("Hills.png")).unwrap(), b"first");
    assert_eq!(fs::read(images.join("Lake.jpeg")).unwrap(), b"second");
    assert!(images.join("Link.jpg").is_symlink());
    assert_eq!(list(&engine, Screenshots).items.len(), 2);
}

#[test]
fn hide_installed_includes_duplicate_copies_but_updates_require_a_unique_archive() {
    let (_temp, engine, game) = fixture();
    let projects = || engine.installed_modrinth_projects("Seed").unwrap();
    assert!(projects().is_empty());
    let mods = game.join("mods");
    let index = mods.join(".index");
    fs::create_dir_all(&index).unwrap();
    for name in [
        "Oak.jar",
        "Ash.jar.disabled",
        "Fir.jar.disabled",
        "Elm.jar",
        "Elm.jar.disabled",
        "Yew.jar",
        "Palm.jar",
        "Pine.jar",
        "Birch.jar",
        "Bad.txt",
    ] {
        fs::write(mods.join(name), b"fixture").unwrap();
    }
    symlink("Oak.jar", mods.join("Link.jar")).unwrap();
    let sidecar = |key: &str, filename: &str, provider: &str| {
        fs::write(
            index.join(format!("{key}.pw.toml")),
            format!("filename = \"{filename}\"\n[download]\nmode=\"url\"\n{provider}\n"),
        )
        .unwrap();
    };
    for (key, filename) in [
        ("Oak", "Oak.jar"),
        ("Ash", "Ash.jar"),
        ("Fir", "Fir.jar.disabled"),
        ("Elm", "Elm.jar"),
        ("Pine", "Pine.jar"),
        ("Pine2", "Pine.jar"),
        ("Palm", "Palm.jar"),
        ("Link", "Link.jar"),
        ("Birch", "Birch.jar.disabled"),
        ("Bad", "Bad.txt"),
        ("Orphan", "Orphan.jar"),
    ] {
        sidecar(
            key,
            filename,
            &format!("[update.modrinth]\nmod-id=\"{key}\""),
        );
    }
    for key in ["Yew", "Palm"] {
        sidecar(
            &format!("{key}-other"),
            &format!("{key}.jar"),
            "[update.curseforge]\nproject-id=123",
        );
    }
    fs::write(index.join("broken.pw.toml"), b"[").unwrap();
    assert_eq!(
        projects(),
        ["Ash", "Birch", "Elm", "Fir", "Oak"]
            .map(String::from)
            .into()
    );
    for name in ["Elm.jar", "Elm.jar.disabled"] {
        assert!(
            engine
                .installed_resource("Seed", "mods", None, name)
                .is_err()
        );
    }
    fs::remove_file(mods.join("Oak.jar")).unwrap();
    assert_eq!(
        projects(),
        ["Ash", "Birch", "Elm", "Fir"].map(String::from).into()
    );
    engine
        .settings_update(crate::Config::from([(
            "ModMetadataDisabled".into(),
            "true".into(),
        )]))
        .unwrap();
    assert!(projects().is_empty());
    assert_eq!(fs::read(mods.join("Ash.jar.disabled")).unwrap(), b"fixture");
    assert_eq!(fs::read(index.join("broken.pw.toml")).unwrap(), b"[");
}

fn resource_index(filename: &str) -> String {
    format!(
        r#"name = "Tracked"
filename = "{filename}"
[download]
mode = "url"
[update.modrinth]
mod-id = "tracked"
"#
    )
}

#[test]
fn resource_compatibility_warnings_follow_saved_preferences_and_game_versions() {
    for (folder, directory, file) in [
        (Mods, "mods", "Tracked.jar"),
        (ResourcePacks, "resourcepacks", "Tracked.zip"),
    ] {
        let (_temp, engine, game) = fixture();
        let path = game.join(directory);
        fs::create_dir_all(path.join(".index")).unwrap();
        fs::write(path.join(file), b"unchanged").unwrap();
        let index = path.join(".index/tracked.pw.toml");
        let detail = || list(&engine, folder.clone()).items.remove(0).detail;
        let metadata = |versions: &str| {
            format!(
                "x-prismlauncher-mc-versions = [{versions}]\n{}",
                resource_index(file)
            )
        };
        let old = metadata("\"1.19.4\"");
        fs::write(&index, &old).unwrap();
        assert_eq!(detail(), None);
        let prefs = |disabled: bool| {
            engine
                .settings_update(crate::Config::from([
                    ("ShowModIncompat".into(), "true".into()),
                    ("ModMetadataDisabled".into(), disabled.to_string()),
                ]))
                .unwrap()
        };
        prefs(false);
        assert_eq!(
            detail().as_deref(),
            Some("Minecraft 1.21.1 · Not marked as compatible with the instance's game version.")
        );
        prefs(true);
        assert_eq!(detail(), None);
        assert_eq!(fs::read_to_string(&index).unwrap(), old);
        prefs(false);
        for versions in ["\"1.19.4\", \"1.21.1\"", ""] {
            fs::write(&index, metadata(versions)).unwrap();
            assert_eq!(detail(), None);
        }
        assert_eq!(fs::read(path.join(file)).unwrap(), b"unchanged");
    }
}

#[test]
fn resource_actions_reject_changed_matching_indexes_before_any_mutation() {
    for change in ["added", "removed", "replaced", "edited"] {
        let (_temp, engine, game) = fixture();
        let mods = game.join("mods");
        let index = mods.join(".index");
        fs::create_dir_all(&index).unwrap();
        for name in ["Aster.jar", "Birch.jar.disabled"] {
            fs::write(mods.join(name), b"fixture").unwrap();
        }
        let tracked = index.join("tracked.pw.toml");
        let second = index.join("second.pw.toml");
        let original = resource_index("Birch.jar.disabled");
        fs::write(&tracked, &original).unwrap();
        let files = list(&engine, Mods)
            .items
            .iter()
            .map(ContentItem::file_selection)
            .collect::<Vec<_>>();
        match change {
            "added" => fs::write(&second, resource_index("Birch.jar")).unwrap(),
            "removed" => fs::remove_file(&tracked).unwrap(),
            "replaced" => {
                fs::copy(&tracked, &second).unwrap();
                fs::rename(&second, &tracked).unwrap();
            }
            "edited" => {
                fs::write(&tracked, original.replace("Tracked", "Updated metadata")).unwrap()
            }
            _ => unreachable!(),
        }
        let before = fs::read(&tracked).ok();
        let editor = editor(&engine);
        for action in [ResourceAction::Trash, ResourceAction::Enable(false)] {
            let request = ResourceEdit {
                files: files.clone(),
                action,
                confirmation: None,
            };
            assert_eq!(
                editor.edit_resources((Mods, request)).unwrap_err(),
                "The selected content changed. Select it again.",
                "{change}"
            );
        }
        let reset = ResetMetadata {
            files: vec![files[1].clone()],
            confirmation: None,
        };
        assert_eq!(
            editor.reset_resource_metadata((Mods, reset)).unwrap_err(),
            "The selected content or update metadata changed. Select the items again."
        );
        assert_eq!(fs::read(&tracked).ok(), before);
        assert_eq!(second.exists(), change == "added");
        if change == "added" {
            assert!(
                engine
                    .installed_resource("Seed", "mods", None, "Birch.jar.disabled")
                    .unwrap_err()
                    .contains("Multiple metadata entries")
            );
        }
        assert_eq!(fs::read(mods.join("Aster.jar")).unwrap(), b"fixture");
        assert_eq!(
            fs::read(mods.join("Birch.jar.disabled")).unwrap(),
            b"fixture"
        );
    }
}

#[test]
fn single_resource_reset_rejects_same_name_archive_replacement() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    let index = mods.join(".index/tracked.pw.toml");
    fs::create_dir_all(index.parent().unwrap()).unwrap();
    let archive = mods.join("Aster.jar");
    fs::write(&archive, b"fixture").unwrap();
    fs::write(&index, resource_index("Aster.jar")).unwrap();
    let request = ResetMetadata {
        files: vec![list(&engine, Mods).items[0].file_selection()],
        confirmation: None,
    };
    let next = mods.join("next");
    fs::copy(&archive, &next).unwrap();
    fs::rename(&next, &archive).unwrap();
    let editor = editor(&engine);
    assert_eq!(
        editor.reset_resource_metadata((Mods, request)).unwrap_err(),
        "The selected content or update metadata changed. Select the items again."
    );
    assert_eq!(
        fs::read_to_string(&index).unwrap(),
        resource_index("Aster.jar")
    );
    assert_eq!(fs::read(&archive).unwrap(), b"fixture");
}

#[test]
fn disabled_texture_index_follows_reenabled_archive_and_reset() {
    use ContentFolder::TexturePacks;
    let (_temp, engine, game) = fixture();
    let packs = game.join("texturepacks");
    let index = packs.join(".index/tracked.pw.toml");
    fs::create_dir_all(index.parent().unwrap()).unwrap();
    fs::write(packs.join("Birch.zip.disabled"), b"fixture").unwrap();
    fs::write(&index, resource_index("Birch.zip.disabled")).unwrap();
    let row = || list(&engine, TexturePacks).items.remove(0);
    let item = row();
    assert_eq!(item.name, "Tracked");
    let editor = editor(&engine);
    let toggle = ResourceEdit {
        files: vec![item.file_selection()],
        action: ResourceAction::Enable(true),
        confirmation: None,
    };
    let ResourceResult::Toggled(result) = editor.edit_resources((TexturePacks, toggle)).unwrap()
    else {
        panic!("expected a toggle")
    };
    let item = row();
    assert_eq!(item.name, "Tracked");
    assert_eq!(item.revision, result.resource_changes[0].revision);
    assert_eq!(
        engine
            .installed_resource("Seed", "texturepacks", None, "Birch.zip")
            .unwrap()
            .project,
        "tracked"
    );
    let request = ResetMetadata {
        files: vec![item.file_selection()],
        confirmation: None,
    };
    assert_eq!(
        editor
            .reset_resource_metadata((TexturePacks, request))
            .unwrap(),
        MetadataResult::Removed(1)
    );
    assert!(!index.exists());
    assert_eq!(fs::read(packs.join("Birch.zip")).unwrap(), b"fixture");
    assert_eq!(row().name, "Birch.zip");
}

#[test]
fn update_metadata_and_manual_column_preferences_are_persistent() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    let index = mods.join(".index");
    fs::create_dir_all(&index).unwrap();
    for name in ["Aster", "Birch"] {
        fs::write(mods.join(format!("{name}.jar")), b"fixture").unwrap();
        fs::write(
            index.join(format!("{name}.pw.toml")),
            format!(
                r#"name = "{name} Tracked"
filename = "{name}.jar"
x-prismlauncher-mc-versions = ["1.19.4"]
[download]
mode = "url"
url = "https://example.invalid/{name}.jar"
hash-format = "sha1"
hash = "fixture"
[update.modrinth]
mod-id = "test-{name}"
version = "v1"
"#
            ),
        )
        .unwrap();
    }
    engine
        .settings_update(crate::Config::from([(
            "ShowModIncompat".into(),
            "true".into(),
        )]))
        .unwrap();
    let data = list(&engine, Mods);
    assert_eq!(data.items[0].name, "Aster Tracked");
    assert_eq!(
        data.items[0].detail.as_deref(),
        Some("Minecraft 1.21.1 · Not marked as compatible with the instance's game version.")
    );
    let target = engine
        .installed_resource("Seed", "mods", None, "Aster.jar")
        .unwrap();
    assert_eq!(target.project, "test-Aster");
    assert!(!target.root_index);
    let editor = editor(&engine);
    let review = || {
        let mut reset = ResetMetadata {
            files: list(&engine, Mods)
                .items
                .iter()
                .map(ContentItem::file_selection)
                .collect(),
            confirmation: None,
        };
        let MetadataResult::Confirm(token) = editor
            .reset_resource_metadata((Mods, reset.clone()))
            .unwrap()
        else {
            panic!("expected metadata confirmation")
        };
        reset.confirmation = Some(token);
        reset
    };
    let reset = review();
    fs::copy(index.join("Aster.pw.toml"), index.join("next")).unwrap();
    fs::rename(index.join("next"), index.join("Aster.pw.toml")).unwrap();
    assert_eq!(
        editor.reset_resource_metadata((Mods, reset)).unwrap_err(),
        "The selected content or update metadata changed. Select the items again."
    );
    assert_eq!(
        editor.reset_resource_metadata((Mods, review())).unwrap(),
        MetadataResult::Removed(2)
    );
    assert_eq!(list(&engine, Mods).items[0].name, "Aster.jar");
    let columns = editor
        .save_resource_columns((
            Mods,
            ColumnEdit::Visibility {
                column: "Size".into(),
                visible: true,
            },
        ))
        .unwrap();
    assert!(columns.resource_columns[5].shown);
    editor
        .save_resource_sort((
            Mods,
            SortEdit::Manual(vec!["Birch.jar".into(), "Aster.jar".into()]),
        ))
        .unwrap();
    assert_eq!(
        list(&engine, Mods)
            .column_preferences
            .resource_sort
            .unwrap()
            .manual_order,
        ["Birch.jar", "Aster.jar"]
    );
}

#[test]
fn same_named_logs_have_distinct_relative_labels_and_restore_short_names() {
    let (_temp, engine, game) = fixture();
    for folder in ["crash-reports", "logs"] {
        fs::create_dir(game.join(folder)).unwrap();
    }
    let ids = ["crash-reports/latest.log", "logs/latest.log", "latest.log"];
    for id in ids {
        fs::write(game.join(id), id).unwrap();
    }
    fs::write(game.join("logs/other.log"), "other").unwrap();
    let editor = engine.for_editor(&engine.load_library().unwrap().instances[0]);
    let items = editor.list_logs(LogSource::Instance).unwrap().items;
    assert_eq!(items.len(), 4);
    for id in ids {
        let item = items.iter().find(|item| item.id == id).unwrap();
        assert_eq!(item.name, id);
        let log = editor.read_log((LogSource::Instance, id.into())).unwrap();
        assert_eq!(log.text, id);
    }
    assert!(items.iter().any(|item| item.name == "other.log"));
    fs::remove_file(game.join(ids[0])).unwrap();
    fs::remove_file(game.join(ids[2])).unwrap();
    let items = editor.list_logs(LogSource::Instance).unwrap().items;
    assert_eq!(items[0].id, ids[1]);
    assert_eq!(items[0].name, "latest.log");
}

#[test]
fn log_folders_detect_new_directories_and_preserve_unmodified_selections() {
    let (_temp, engine, game) = fixture();
    let editor = engine.for_editor(&engine.load_library().unwrap().instances[0]);
    fs::write(game.join("z.log"), "original").unwrap();
    let original = editor.list_logs(LogSource::Instance).unwrap();
    assert!(!original.folders.changed());
    fs::create_dir(game.join("crash-reports")).unwrap();
    assert!(original.folders.changed());
    let next = editor.list_logs(LogSource::Instance).unwrap();
    let crash = game.join("crash-reports/a.txt");
    fs::write(&crash, "new").unwrap();
    assert!(next.folders.changed());
    let next = editor.list_logs(LogSource::Instance).unwrap();
    assert!(next.items[1].selection == original.items[0].selection);
    assert!(next.items[0].selection != original.items[0].selection);
    fs::remove_file(&crash).unwrap();
    assert!(next.folders.changed());
}

#[test]
fn log_trash_rechecks_all_files_before_moving_the_first_selection() {
    let (_temp, engine, game) = fixture();
    let editor = engine.for_editor(&engine.load_library().unwrap().instances[0]);
    assert!(engine.list_logs(LogSource::Instance).is_err());
    let logs = game.join("logs");
    fs::create_dir(&logs).unwrap();
    let a = logs.join("a.log");
    let b = logs.join("b.log");
    fs::write(&a, "first").unwrap();
    fs::write(&b, "second").unwrap();
    let selections = || {
        editor
            .list_logs(LogSource::Instance)
            .unwrap()
            .items
            .into_iter()
            .map(|item| item.selection)
            .collect::<Vec<_>>()
    };
    let selected = selections();
    fs::write(logs.join("new"), "second").unwrap();
    fs::rename(logs.join("new"), &b).unwrap();
    assert_eq!(
        editor.trash_logs(selected).unwrap_err(),
        "The selected log changed. Refresh the list and try again."
    );
    let selected = selections();
    assert!(
        editor
            .trash_logs(vec![selected[0].clone(), selected[0].clone()])
            .is_err()
    );
    let launcher = engine.list_logs(LogSource::Launcher).unwrap();
    assert!(
        editor
            .trash_logs(vec![
                selected[0].clone(),
                launcher.items[0].selection.clone()
            ])
            .is_err()
    );
    fs::rename(&logs, game.join("old")).unwrap();
    symlink("old", &logs).unwrap();
    assert!(editor.trash_logs(selected).is_err());
    assert_eq!(fs::read(&a).unwrap(), b"first");
    assert_eq!(fs::read(&b).unwrap(), b"second");
}

#[test]
fn archived_logs_have_bounded_text_and_rechecked_upload_snapshots() {
    let (_temp, engine, game) = fixture();
    let logs = game.join("logs");
    fs::create_dir(&logs).unwrap();
    let file = logs.join("old.log.gz");
    let mut gz = flate2::write::GzEncoder::new(
        fs::File::create(&file).unwrap(),
        flate2::Compression::default(),
    );
    gz.write_all(b"synthetic\0 log\n").unwrap();
    gz.finish().unwrap();
    let editor = engine.for_editor(&engine.load_library().unwrap().instances[0]);
    let data = editor
        .read_log((LogSource::Instance, "logs/old.log.gz".into()))
        .unwrap();
    assert_eq!(data.text, "synthetic log\n");
    assert!(!data.truncated);
    let upload = || crate::upload::UploadRequest::ArchivedLog {
        instance: "Seed".into(),
        name: "logs/old.log.gz".into(),
        revision: data.revision.clone(),
    };
    let plan = engine.prepare_upload(upload()).unwrap();
    assert_eq!(plan.count(), 1);
    fs::write(&file, gzip(b"synthetic\x01 log\n")).unwrap();
    assert_eq!(
        engine.publish_upload(plan).unwrap_err(),
        "The archived log changed. Reload it before uploading."
    );
    fs::write(&file, b"broken").unwrap();
    assert!(engine.prepare_upload(upload()).is_err());
    fs::write(logs.join("large.log"), vec![b'x'; 512 * 1024 + 1]).unwrap();
    assert!(
        editor
            .read_log((LogSource::Instance, "logs/large.log".into()))
            .unwrap()
            .truncated
    );
    let launcher = engine.list_logs(LogSource::Launcher).unwrap();
    assert!(launcher.items[0].active);
    let active = launcher.items[0].path.clone();
    assert_eq!(
        engine
            .trash_logs(vec![launcher.items[0].selection.clone()])
            .unwrap_err(),
        "The current launcher log cannot be moved to the Trash."
    );
    assert!(active.is_file());
}

#[test]
fn status_stream_reports_online_players_and_preserves_server_file() {
    use std::net::TcpListener;
    let (_temp, engine, game) = fixture();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let addr = server.local_addr().unwrap().to_string();
    let editor = editor(&engine);
    let list = editor
        .update_servers(server_save(None, "Synthetic", &addr, None))
        .unwrap();
    let data = fs::read(game.join("servers.dat")).unwrap();
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        let mut expected = b"\x10\0\xfb\x05\x09127.0.0.1".to_vec();
        expected.extend(port.to_be_bytes());
        expected.extend([1, 1, 0]);
        let mut input = vec![0; expected.len()];
        stream.read_exact(&mut input).unwrap();
        assert_eq!(input, expected);
        let status = br#"{"players":{"online":3,"max":8}}"#;
        let mut packet = vec![(status.len() + 2) as u8, 0, status.len() as u8];
        packet.extend(status);
        stream.write_all(&packet).unwrap();
    });
    let events = editor.server_status(()).unwrap();
    let first = events.recv_blocking().unwrap();
    assert_eq!(first.server_id, list.items[0].id);
    assert_eq!(
        first.status,
        ServerStatus {
            online: true,
            players: Some(3),
            maximum: Some(8),
            icon: None
        }
    );
    assert!(events.recv_blocking().is_err());
    worker.join().unwrap();
    assert_eq!(fs::read(game.join("servers.dat")).unwrap(), data);
}

#[test]
fn status_stream_uses_saved_proxy_and_sends_minecraft_only_after_connect() {
    let (_temp, engine, game) = fixture();
    let editor = editor(&engine);
    let list = editor
        .update_servers(server_save(None, "Synthetic", "192.0.2.1:25566", None))
        .unwrap();
    let path = game.join("servers.dat");
    let original = fs::read(&path).unwrap();
    for kind in ["HTTP", "SOCKS5"] {
        for auth in [false, true] {
            let (port, worker) = crate::proxy::tests::listener(move |mut stream| {
                if kind == "HTTP" {
                    let mut expected =
                        b"CONNECT 192.0.2.1:25566 HTTP/1.1\r\nHost: 192.0.2.1:25566\r\n".to_vec();
                    if auth {
                        expected.extend_from_slice(b"Proxy-Authorization: Basic dXNlcjpwQHNz\r\n");
                    }
                    expected.extend_from_slice(b"\r\n");
                    let mut request = vec![0; expected.len()];
                    stream.read_exact(&mut request).unwrap();
                    assert_eq!(request, expected);
                    stream
                        .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                        .unwrap();
                } else {
                    if auth {
                        let mut greeting = [0; 4];
                        stream.read_exact(&mut greeting).unwrap();
                        assert_eq!(greeting, [5, 2, 2, 0]);
                        stream.write_all(&[5, 2]).unwrap();
                        let mut credentials = [0; 11];
                        stream.read_exact(&mut credentials).unwrap();
                        assert_eq!(&credentials, b"\x01\x04user\x04p@ss");
                        stream.write_all(&[1, 0]).unwrap();
                    } else {
                        let mut greeting = [0; 3];
                        stream.read_exact(&mut greeting).unwrap();
                        assert_eq!(greeting, [5, 1, 0]);
                        stream.write_all(&[5, 0]).unwrap();
                    }
                    let mut request = [0; 10];
                    stream.read_exact(&mut request).unwrap();
                    assert_eq!(request, [5, 1, 0, 1, 192, 0, 2, 1, 0x63, 0xde]);
                    stream.write_all(&[5, 0, 0, 3, 1, b'x', 0, 0]).unwrap();
                }
                let mut packet = [0; 19];
                stream.read_exact(&mut packet).unwrap();
                assert_eq!(&packet, b"\x10\0\xfb\x05\x09192.0.2.1\x63\xde\x01\x01\0");
                let status = br#"{"players":{"online":3,"max":8}}"#;
                let mut response = vec![(status.len() + 2) as u8, 0, status.len() as u8];
                response.extend(status);
                stream.write_all(&response).unwrap();
            });
            let mut config = crate::Config::from([
                ("ProxyType".into(), kind.into()),
                ("ProxyAddr".into(), "::1".into()),
                ("ProxyPort".into(), port.to_string()),
            ]);
            if auth {
                config.insert("ProxyUser".into(), "user".into());
                config.insert("ProxyPass".into(), "p@ss".into());
            }
            crate::write_config(&engine.data.join("sheeplauncher.cfg"), &config).unwrap();
            let events = editor.server_status(()).unwrap();
            let first = events.recv_blocking().unwrap();
            assert_eq!(first.server_id, list.items[0].id);
            assert_eq!(first.status.players, Some(3));
            assert_eq!(first.status.maximum, Some(8));
            assert!(events.recv_blocking().is_err());
            worker.join().unwrap();
            assert_eq!(fs::read(&path).unwrap(), original);
        }
    }
}

#[cfg(unix)]
#[test]
fn unsafe_sources_and_protected_settings_leave_files_untouched() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp, engine, game) = fixture();
    let config = game.parent().unwrap().join("instance.cfg");
    let original = fs::read(&config).unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o444)).unwrap();
    let editor = editor(&engine);
    assert_eq!(fs::read(&config).unwrap(), original);
    assert!(config.snapshot().unwrap().permissions().readonly());
    let sort = || {
        editor.save_resource_sort((
            ResourcePacks,
            SortEdit::Column {
                column: "Name".into(),
                descending: true,
            },
        ))
    };
    assert_eq!(
        sort().unwrap_err(),
        "Could not save the resource sort order. Check the instance configuration and try again."
    );
    assert_eq!(fs::read(&config).unwrap(), original);
    fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
    let lock = engine.lock_instance("Seed").unwrap();
    assert!(sort().is_err());
    drop(lock);
    sort().unwrap();
    let source = engine.home.join("source.zip");
    fs::write(&source, b"synthetic").unwrap();
    let link = engine.home.join("linked.zip");
    symlink(&source, &link).unwrap();
    let add = || editor.edit_files((ResourcePacks, FileEdit::Add(vec![link.clone()])));
    assert_eq!(
        add().unwrap_err(),
        "The selected entry is not supported or is a link."
    );
    fs::remove_file(&link).unwrap();
    fs::hard_link(&source, &link).unwrap();
    assert_eq!(
        add().unwrap_err(),
        "The selected entry is not supported or is a link."
    );
    assert!(!game.join("resourcepacks/linked.zip").exists());
    assert_eq!(fs::read(source).unwrap(), b"synthetic");
    let path = game.join("servers.dat");
    fs::write(&path, b"bad nbt").unwrap();
    let invalid = editor.update_servers(server_save(None, "Test", "example.invalid", None));
    assert_eq!(invalid.err().unwrap(), "Could not read servers.dat.");
    assert_eq!(fs::read(path).unwrap(), b"bad nbt");
}

#[test]
fn unindexed_resource_columns_use_provider_defaults_and_keep_embedded_metadata() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    fs::create_dir_all(&mods).unwrap();
    zip(
        &mods.join("Example.jar"),
        &[(
            "fabric.mod.json",
            br#"{"id":"example","environment":"client","version":"1.2"}"#,
        )],
    );
    let rows = list(&engine, Mods).items;
    let cells = &rows[0].resource_cells;
    assert_eq!(cells[2], "1.2");
    assert_eq!(cells[4], "Unknown");
    assert_eq!(cells[6], "both");
    assert_eq!(cells[7], "");
    assert_eq!(cells[9], "Unknown");
    assert_eq!(rows[0].resource_details.as_ref().unwrap().provider, None);
    let packs = game.join("resourcepacks");
    fs::create_dir_all(&packs).unwrap();
    fs::write(packs.join("Example.zip"), b"opaque").unwrap();
    let rows = list(&engine, ResourcePacks).items;
    assert_eq!(rows[0].resource_cells[5], "Unknown");
}

#[test]
fn resource_rows_preserve_filenames_folder_counts_and_unicode_limits() {
    let (_temp, engine, game) = fixture();
    let folder = game.join("resourcepacks");
    fs::create_dir_all(folder.join("Directory")).unwrap();
    fs::write(folder.join("Directory/pack.mcmeta"), b"{}").unwrap();
    fs::write(folder.join("Directory/.hidden"), b"private").unwrap();
    fs::write(folder.join("Disabled.zip.disabled"), vec![0; 1500]).unwrap();
    let rows = list(&engine, ResourcePacks).items;
    assert_eq!(rows[0].name, "Directory");
    assert_eq!(rows[0].resource_cells[6], "1 item");
    assert_eq!(rows[0].resource_ranks[6], 0);
    assert_eq!(rows[1].name, "Disabled.zip");
    assert_eq!(rows[1].resource_cells[6], "1.5 kB");
    assert_eq!(rows[1].resource_cells[7], "Disabled.zip.disabled");

    let mods = game.join("mods");
    fs::create_dir_all(&mods).unwrap();
    let name = format!("{}🌟abc", "a".repeat(254));
    let meta = json!({"id":"example","name":name,"version":"1.0"});
    zip(
        &mods.join("Example.jar"),
        &[("fabric.mod.json", meta.to_string().as_bytes())],
    );
    assert_eq!(
        list(&engine, Mods).items[0].name,
        format!("{}…", "a".repeat(254))
    );
}

#[test]
fn duplicate_mod_ids_share_dependents_and_prefer_enabled_archives() {
    for (old, current) in [
        ("A-old.jar.disabled", "Z-current.jar"),
        ("Z-old.jar.disabled", "A-current.jar"),
    ] {
        let (_temp, engine, game) = fixture();
        let mods = game.join("mods");
        fs::create_dir(&mods).unwrap();
        for (filename, id, dependency) in [
            (old, "base", "leaf"),
            (current, "base", "leaf"),
            ("Child.jar", "child", "base"),
            ("Leaf.jar", "leaf", "child"),
        ] {
            let manifest = json!({"id": id, "depends": {(dependency): "*"}});
            zip(
                &mods.join(filename),
                &[("fabric.mod.json", manifest.to_string().as_bytes())],
            );
        }
        let rows = list(&engine, Mods).items;
        let row = |filename: &str| rows.iter().find(|row| row.id == filename).unwrap();
        for filename in [old, current] {
            assert_eq!(row(filename).resource_cells[11], "1");
        }
        let editor = editor(&engine);
        for files in [vec![current], vec![old], vec![old, current]] {
            for action in [ResourceAction::Enable(false), ResourceAction::Trash] {
                let request = ResourceEdit {
                    files: files
                        .iter()
                        .map(|name| row(name).file_selection())
                        .collect(),
                    action,
                    confirmation: None,
                };
                let ResourceResult::Confirm {
                    related,
                    enable: false,
                    ..
                } = editor.edit_resources((Mods, request)).unwrap()
                else {
                    panic!("expected a dependent mod warning");
                };
                assert_eq!(related, ["child (Child.jar)", "leaf (Leaf.jar)"]);
            }
        }
        fs::rename(mods.join("Child.jar"), mods.join("Child.jar.disabled")).unwrap();
        let child = list(&engine, Mods)
            .items
            .into_iter()
            .find(|row| row.id == "Child.jar.disabled")
            .unwrap();
        let request = ResourceEdit {
            files: vec![child.file_selection()],
            action: ResourceAction::Enable(true),
            confirmation: None,
        };
        assert!(matches!(
            editor.edit_resources((Mods, request)).unwrap(),
            ResourceResult::Toggled(_)
        ));
        assert!(mods.join("Child.jar").exists());
        assert!(mods.join(old).exists());
    }
}

#[test]
fn duplicate_dependents_on_unequal_paths_are_reported_once_per_file() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    fs::create_dir(&mods).unwrap();
    for (filename, id, dependency) in [
        ("Base.jar", "base", "leaf"),
        ("BaseAlias.jar", "base", "leaf"),
        ("First.jar", "child", "base"),
        ("Middle.jar", "middle", "base"),
        ("Second.jar", "child", "middle"),
        ("Leaf.jar", "leaf", "child"),
    ] {
        let manifest = json!({"id": id, "depends": {(dependency): "*"}});
        zip(
            &mods.join(filename),
            &[("fabric.mod.json", manifest.to_string().as_bytes())],
        );
    }
    let rows = list(&engine, Mods).items;
    let editor = editor(&engine);
    for base in ["Base.jar", "BaseAlias.jar"] {
        let request = ResourceEdit {
            files: vec![
                rows.iter()
                    .find(|row| row.id == base)
                    .unwrap()
                    .file_selection(),
            ],
            action: ResourceAction::Enable(false),
            confirmation: None,
        };
        let ResourceResult::Confirm { related, .. } =
            editor.edit_resources((Mods, request)).unwrap()
        else {
            panic!("expected a dependent mod warning");
        };
        assert_eq!(
            related,
            [
                "child (First.jar)",
                "leaf (Leaf.jar)",
                "middle (Middle.jar)",
                "child (Second.jar)",
            ]
        );
    }
}

#[test]
fn duplicate_project_dependencies_respect_provider_and_missing_mod_ids() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    let metadata = mods.join(".index");
    fs::create_dir_all(&metadata).unwrap();
    for (filename, provider) in [
        (
            "A-old.jar.disabled",
            r#"[update.modrinth]
mod-id = "42""#,
        ),
        (
            "B-other.jar",
            "[update.curseforge]
project-id = 42",
        ),
        (
            "Z-current.jar",
            r#"[update.modrinth]
mod-id = "42""#,
        ),
        (
            "Child.jar",
            r#"[update.modrinth]
mod-id = "child""#,
        ),
    ] {
        fs::write(mods.join(filename), b"fixture").unwrap();
        let required = if filename == "Child.jar" {
            "42"
        } else {
            "missing"
        };
        let sidecar = format!(
            r#"filename = "{filename}"
x-prismlauncher-dependencies = [{{addonId="{required}",type="required"}}]
[download]
mode = "url"
{provider}
"#
        );
        fs::write(metadata.join(format!("{filename}.pw.toml")), sidecar).unwrap();
    }
    let rows = list(&engine, Mods).items;
    let editor = editor(&engine);
    for row in &rows {
        let expected = if row.id == "Z-current.jar" { "1" } else { "0" };
        assert_eq!(row.resource_cells[11], expected);
    }
    let request = ResourceEdit {
        files: vec![
            rows.iter()
                .find(|row| row.id == "Z-current.jar")
                .unwrap()
                .file_selection(),
        ],
        action: ResourceAction::Trash,
        confirmation: None,
    };
    let ResourceResult::Confirm { related, .. } = editor.edit_resources((Mods, request)).unwrap()
    else {
        panic!("expected a project dependency warning");
    };
    assert_eq!(related, ["Child.jar"]);
}

#[test]
fn mixed_mod_and_project_requirements_prefer_enabled_then_exact_project() {
    for (other, manifest, expected) in [
        ("A.jar", r#"{"id":"child","depends":{"base":"*"}}"#, None),
        (
            "A.jar.disabled",
            r#"{"id":"child","depends":{"base":"*"}}"#,
            Some("base (Z.jar.disabled)"),
        ),
        ("A.jar", r#"{"id":"child"}"#, Some("base (Z.jar.disabled)")),
    ] {
        let (_temp, engine, game) = fixture();
        let mods = game.join("mods");
        let metadata = mods.join(".index");
        fs::create_dir_all(&metadata).unwrap();
        for name in [other, "Z.jar.disabled"] {
            zip(
                &mods.join(name),
                &[("fabric.mod.json", br#"{"id":"base"}"#)],
            );
        }
        zip(
            &mods.join("Child.jar.disabled"),
            &[("fabric.mod.json", manifest.as_bytes())],
        );
        fs::write(
            metadata.join("base.pw.toml"),
            r#"filename = "Z.jar"
[download]
mode = "url"
[update.modrinth]
mod-id = "exact-project"
"#,
        )
        .unwrap();
        fs::write(
            metadata.join("child.pw.toml"),
            r#"filename = "Child.jar"
x-prismlauncher-dependencies = [{addonId="exact-project",type="required"}]
[download]
mode = "url"
[update.modrinth]
mod-id = "child"
"#,
        )
        .unwrap();
        let rows = list(&engine, Mods).items;
        let child = rows
            .iter()
            .find(|row| row.id == "Child.jar.disabled")
            .unwrap();
        assert_eq!(child.resource_cells[10], "1");
        let request = ResourceEdit {
            files: vec![child.file_selection()],
            action: ResourceAction::Enable(true),
            confirmation: None,
        };
        match (
            expected,
            editor(&engine).edit_resources((Mods, request)).unwrap(),
        ) {
            (None, ResourceResult::Toggled(_)) => assert!(mods.join("Child.jar").exists()),
            (
                Some(name),
                ResourceResult::Confirm {
                    related,
                    enable: true,
                    ..
                },
            ) => assert_eq!(related, [name]),
            _ => panic!("unexpected dependency decision"),
        }
        assert!(mods.join("Z.jar.disabled").exists());
    }
}

#[test]
fn required_sidecar_dependencies_cross_enabled_intermediates() {
    let (_temp, engine, game) = fixture();
    let mods = game.join("mods");
    let metadata = mods.join(".index");
    fs::create_dir_all(&metadata).unwrap();
    for (name, filename, dependency) in [
        ("Leaf", "Leaf.jar.disabled", "Branch"),
        ("Branch", "Branch.jar", "Root"),
        ("Root", "Root.jar.disabled", ""),
    ] {
        fs::write(mods.join(filename), b"synthetic").unwrap();
        let sidecar = format!(
            r#"name="{name}"
filename="{filename}"
x-prismlauncher-dependencies=[{{addonId="{dependency}",type="required"}},{{addonId="Other",type="optional"}}]
[download]
url="https://example.invalid/mod"
[update.modrinth]
mod-id="{name}"
version="test"
"#
        );
        fs::write(metadata.join(format!("{name}.pw.toml")), sidecar).unwrap();
    }
    let editor = editor(&engine);
    let mut params = ResourceEdit {
        files: vec![
            list(&engine, Mods)
                .items
                .iter()
                .find(|item| item.id == "Leaf.jar.disabled")
                .unwrap()
                .file_selection(),
        ],
        action: ResourceAction::Enable(true),
        confirmation: None,
    };
    let ResourceResult::Confirm {
        token,
        related,
        enable: true,
    } = editor.edit_resources((Mods, params.clone())).unwrap()
    else {
        panic!("expected confirmation")
    };
    assert_eq!(related, ["Root (Root.jar.disabled)"]);
    assert!(!mods.join("Root.jar").exists());
    params.confirmation = Some(RelatedChoice { token, apply: true });
    editor.edit_resources((Mods, params)).unwrap();
    assert!(mods.join("Root.jar").exists() && mods.join("Leaf.jar").exists());
}

#[test]
fn replacing_a_world_rejects_pending_edits_trash_and_data_pack_actions() {
    let (_root, engine, game) = fixture();
    let saves = game.join("saves");
    let world = saves.join("Forest");
    let other = saves.join("Shore");
    for folder in [&world, &other] {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("level.dat"), level("Canopy")).unwrap();
    }
    let editor = editor(&engine);
    let listed = editor.list_content(Worlds).unwrap();
    let selected = |row: &ContentItem| WorldSelection {
        id: row.id.clone(),
        identity: row.world_identity.clone().unwrap(),
    };
    let old = selected(&listed.items[0]);
    assert_eq!(old.id, "Forest");
    let sibling = selected(&listed.items[1]);
    let data = DataPacks(Some(old.clone()));
    editor.list_content(data.clone()).unwrap();
    fs::rename(&world, saves.join("Original")).unwrap();
    fs::create_dir(&world).unwrap();
    let replacement = level("Replacement");
    fs::write(world.join("level.dat"), &replacement).unwrap();
    fs::write(world.join("icon.png"), b"keep icon").unwrap();
    for action in [
        WorldAction::Rename("New".into()),
        WorldAction::Copy("New".into()),
        WorldAction::ResetIcon,
        WorldAction::Export,
        WorldAction::LaunchTool("tool".into()),
    ] {
        let result = editor.edit_files((Worlds, FileEdit::World(old.clone(), action)));
        assert!(result.unwrap_err().contains("world changed"));
    }
    let trash = FileEdit::TrashWorlds(vec![sibling, old]);
    assert!(
        editor
            .edit_files((Worlds, trash))
            .unwrap_err()
            .contains("world changed")
    );
    assert!(
        editor
            .list_content(data.clone())
            .unwrap_err()
            .contains("world changed")
    );
    assert!(
        editor
            .edit_files((data, FileEdit::Add(Vec::new())))
            .unwrap_err()
            .contains("world changed")
    );
    assert!(other.join("level.dat").is_file());
    assert_eq!(fs::read(world.join("icon.png")).unwrap(), b"keep icon");
    assert_eq!(fs::read(world.join("level.dat")).unwrap(), replacement);
    assert!(!world.join("datapacks").exists());
    assert!(!saves.join("New").exists());
}

use super::*;
use crate::InstalledInstance;
use serde_json::{Value, json};
use std::fs;
use std::io::{Cursor, Write};
use std::time::{Duration, Instant};
use zip::{ZipWriter, write::SimpleFileOptions};

const PROFILE: &[u8] =
    br#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"}]}"#;
const CONFIG:&[u8] = br#"InstanceType=OneSix
OverrideCommands=true
PreLaunchCommand="$INST_JAVA" -jar packwiz-installer-bootstrap.jar https://packs.example.org/pack.toml
"#;
const MODRINTH:&[u8] = br#"{"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"Fixture","files":[],"dependencies":{"minecraft":"1.21.1"}}"#;
const CURSE:&[u8] = br#"{"manifestType":"minecraftModpack","manifestVersion":1,"minecraft":{"version":"1.21.1","modLoaders":[{"id":"fabric-0.16.10","primary":true}]},"files":[{"projectID":1,"fileID":2,"required":true}],"overrides":"overrides"}"#;

fn engine() -> (tempfile::TempDir, Engine) {
    let root = tempfile::tempdir().unwrap();
    let engine = Engine::open(root.path().join("data"), root.path().to_owned())
        .unwrap()
        .0;
    std::fs::write(
        engine.data.join("sheeplauncher.cfg"),
        "DownloadGameFilesDuringInstanceCreation=false\n",
    )
    .unwrap();
    (root, engine)
}

fn settings(name: &str) -> CreationSettings {
    CreationSettings {
        name: name.into(),
        ..Default::default()
    }
}

fn archive_request(path: &Path, name: &str) -> ImportRequest {
    ImportRequest::archive(path.to_owned(), settings(name))
}

fn local(path: &Path) -> ImportRequest {
    archive_request(path, path.file_stem().unwrap().to_str().unwrap())
}

fn bundled_request(path: &Path, remote: bool, allow: Option<bool>) -> ImportRequest {
    let mut request = local(path);
    let ImportSource::Archive {
        remote: is_remote,
        allow_bundled_mods,
        ..
    } = &mut request.source
    else {
        unreachable!()
    };
    *is_remote = remote;
    *allow_bundled_mods = allow;
    request
}

fn ftb(path: &Path, name: &str) -> ImportRequest {
    ImportRequest {
        source: ImportSource::FtbApp(path.to_owned()),
        settings: settings(name),
        interactive: false,
        operation_id: None,
        offer_duplicate_update: false,
    }
}

fn created(outcome: CreationOutcome) -> InstalledInstance {
    let CreationOutcome::Created(instance) = outcome else {
        panic!("Expected a newly imported instance.");
    };
    instance
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn mixed_compression_survives_import_and_corrupt_entries_do_not_publish() {
    use zip::CompressionMethod as Method;
    let (root, engine) = engine();
    let path = root.path().join("mixed.zip");
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let entries: [(&str, &[u8], Method); 6] = [
        ("instance.cfg", b"InstanceType=OneSix", Method::Bzip2),
        ("mmc-pack.json", PROFILE, Method::Xz),
        ("minecraft/config/one", b"stored", Method::Stored),
        ("minecraft/config/two", b"deflated", Method::Deflated),
        ("minecraft/config/three", b"zstd", Method::Zstd),
        ("minecraft/config/four", b"ppmd", Method::Ppmd),
    ];
    for (name, bytes, method) in entries {
        writer
            .start_file(
                name,
                SimpleFileOptions::default().compression_method(method),
            )
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    let bytes = writer.finish().unwrap().into_inner();
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let profile = archive.by_index_data(1).unwrap().central_header_start() as usize;
    for offset in [16, 24] {
        let mut invalid = bytes.clone();
        invalid[profile + offset] ^= 1;
        fs::write(&path, invalid).unwrap();
        assert!(engine.instances_import(local(&path)).is_err());
        assert!(engine.instance("mixed").is_err());
    }
    let payload = archive.by_index_raw(5).unwrap().data_start().unwrap() as usize;
    let mut excessive = bytes.clone();
    excessive[payload + 1] |= 8;
    fs::write(&path, excessive).unwrap();
    assert!(engine.instances_import(local(&path)).is_err());
    assert!(engine.instance("mixed").is_err());

    fs::write(&path, &bytes).unwrap();
    let installed = created(engine.instances_import(local(&path)).unwrap());
    assert_eq!(installed.id, "mixed");
    let target = engine.instance(&installed.id).unwrap();
    for (name, expected, _) in &entries[2..] {
        assert_eq!(fs::read(target.join(name)).unwrap(), *expected);
    }
}

#[test]
fn packwiz_requires_exact_consent() {
    let (root, engine) = engine();
    let path = root.path().join("pack.zip");
    let archive = |bootstrap: &[u8]| {
        zip(&[
            ("wrapped/instance.cfg", CONFIG),
            ("wrapped/mmc-pack.json", PROFILE),
            (
                "wrapped/.minecraft/packwiz-installer-bootstrap.jar",
                bootstrap,
            ),
            ("wrapped/.minecraft/config/fixture", b"data"),
        ])
    };
    let original = archive(b"original");
    fs::write(&path, &original).unwrap();
    let mut params = bundled_request(&path, false, Some(false));
    params.settings.name = "Consent".into();
    params.operation_id = Some("test".into());
    let prompt = engine.instances_import(params.clone()).unwrap_err();
    let parts = prompt.splitn(4, ':').collect::<Vec<_>>();
    assert_eq!(parts[0], "PACKWIZ_CONFIRMATION_REQUIRED");
    assert_eq!(parts[1].len(), 64);
    assert_eq!(&parts[2..], ["https", "packs.example.org"]);
    let ImportSource::Archive { packwiz, .. } = &mut params.source else {
        unreachable!()
    };
    *packwiz = Some(PackwizReview {
        digest: parts[1].to_owned(),
        trust: true,
    });
    fs::write(&path, archive(b"changed")).unwrap();
    assert!(engine.instances_import(params.clone()).is_err());
    fs::write(&path, &original).unwrap();
    let reply = created(engine.instances_import(params.clone()).unwrap());
    let instance = engine.instance(&reply.id).unwrap();
    assert!(
        fs::read_to_string(instance.join("instance.cfg"))
            .unwrap()
            .contains("https://packs.example.org/pack.toml")
    );
    assert_eq!(
        fs::read(instance.join("minecraft").join(BOOTSTRAP)).unwrap(),
        b"original"
    );
    params.settings.name = "Skip".into();
    let ImportSource::Archive { packwiz, .. } = &mut params.source else {
        unreachable!()
    };
    packwiz.as_mut().unwrap().trust = false;
    let reply = created(engine.instances_import(params).unwrap());
    let instance = engine.instance(&reply.id).unwrap();
    assert!(!instance.join("minecraft").join(BOOTSTRAP).exists());
    assert!(
        !fs::read_to_string(instance.join("instance.cfg"))
            .unwrap()
            .contains("pack.toml")
    );
}

#[test]
fn imports_with_the_same_name_preserve_the_first_instance_and_reject_invalid_template_ids() {
    let (root, engine) = engine();
    let path = root.path().join("pack.zip");
    let write = |body: &[u8]| {
        fs::write(
            &path,
            zip(&[
                ("instance.cfg", b"InstanceType=OneSix"),
                ("mmc-pack.json", PROFILE),
                ("minecraft/config/fixture", body),
            ]),
        )
        .unwrap();
    };
    let request = archive_request(&path, "Wool");
    write(b"first");
    let original = created(engine.instances_import(request.clone()).unwrap());
    write(b"second");
    let copy = created(engine.instances_import(request.clone()).unwrap());
    assert_eq!(original.id, "Wool");
    assert_eq!(copy.id, "Wool(1)");
    for (id, expected) in [
        (original.id, b"first".as_slice()),
        (copy.id, b"second".as_slice()),
    ] {
        let saved = engine
            .instance(&id)
            .unwrap()
            .join("minecraft/config/fixture");
        assert_eq!(fs::read(saved).unwrap(), expected);
    }
    let mut stale = request;
    stale.settings.template_id = Some("stale".into());
    assert!(engine.instances_import(stale).is_err());
    assert!(engine.instance("Wool(2)").is_err());
}

#[test]
fn rejects_conflicting_and_unsafe_entries() {
    let (root, engine) = engine();
    let path = root.path().join("pack.zip");
    for file in ["../bad", "/bad", "a\\bad", "C:/bad", "a/../b", "a//b"] {
        fs::write(
            &path,
            zip(&[
                ("instance.cfg", CONFIG),
                ("mmc-pack.json", PROFILE),
                (file, b"bad"),
            ]),
        )
        .unwrap();
        assert!(engine.instances_import(local(&path)).is_err());
    }
    for entries in [
        vec![
            ("bin/version.json", b"{}".as_slice()),
            ("manifest.json", CURSE),
        ],
        vec![("config/test", b"a".as_slice()), ("config/TEST", b"b")],
        vec![
            ("config/test", b"a".as_slice()),
            ("config/test/nested", b"b"),
        ],
    ] {
        fs::write(&path, zip(&entries)).unwrap();
        let error = engine.instances_import(local(&path)).unwrap_err();
        assert!(error.contains("conflicting"), "{error}");
    }
    fs::write(&path, zip(&[("manifest.json", CURSE)])).unwrap();
    assert!(
        engine
            .instances_import(bundled_request(&path, true, None))
            .is_err()
    );
    assert!(engine.instance("pack").is_err());
}

#[test]
fn duplicate_zip_filenames_and_remote_trust_fail_closed() {
    let (root, engine) = engine();
    let path = root.path().join("pack.zip");
    let mut bytes = zip(&[("fixture-a", b"original"), ("fixture-b", b"other")]);
    let positions = bytes
        .windows(9)
        .enumerate()
        .filter_map(|(n, word)| (word == b"fixture-b").then_some(n))
        .collect::<Vec<_>>();
    for offset in positions {
        bytes[offset + 8] = b'a';
    }
    fs::write(&path, bytes).unwrap();
    let error = engine.instances_import(local(&path)).unwrap_err();
    assert!(error.contains("conflicting"));
    let path = root.path().join("local.mrpack");
    fs::write(
        &path,
        zip(&[
            ("modrinth.index.json", MODRINTH),
            ("overrides/mods/fixture.jar", b"fixture"),
        ]),
    )
    .unwrap();
    for variants in [
        bundled_request(&path, true, None),
        bundled_request(&path, true, Some(true)),
        bundled_request(&path, false, Some(false)),
    ] {
        assert!(engine.instances_import(variants).is_err());
    }
    assert_eq!(
        engine
            .instances_import(bundled_request(&path, false, Some(false)))
            .unwrap_err(),
        "BUNDLED_MODS_CONFIRMATION_REQUIRED"
    );
    let result = created(
        engine
            .instances_import(bundled_request(&path, false, Some(true)))
            .unwrap(),
    );
    assert_eq!(
        fs::read(
            engine
                .instance(&result.id)
                .unwrap()
                .join("minecraft/mods/fixture.jar")
        )
        .unwrap(),
        b"fixture"
    );
}

#[test]
fn malicious_packwiz_commands_and_unsafe_jvm_flags_never_survive() {
    let (root, engine) = engine();
    let path = root.path().join("pack.zip");
    let config = br#"InstanceType=OneSix
OverrideCommands=true
PreLaunchCommand="$INST_JAVA" -jar packwiz-installer-bootstrap.jar https://example.invalid/pack.toml && echo wool
JavaPath=unsafe
JvmArgs=-javaagent:mod.jar
"#;
    fs::write(
        &path,
        zip(&[
            ("instance.cfg", config),
            ("mmc-pack.json", PROFILE),
            ("minecraft/packwiz-installer-bootstrap.jar", b"fixture"),
        ]),
    )
    .unwrap();
    let result = created(engine.instances_import(local(&path)).unwrap());
    assert_eq!(
        result.warning.as_deref().unwrap(),
        "Imported without the archive's unsupported or unapproved launch commands."
    );
    let instance = engine.instance(&result.id).unwrap();
    let settings = crate::read_config(&instance.join("instance.cfg")).unwrap();
    for key in [
        "JavaPath",
        "JvmArgs",
        "PreLaunchCommand",
        "OverrideCommands",
    ] {
        assert!(!settings.contains_key(key));
    }
    assert!(!instance.join("minecraft").join(BOOTSTRAP).exists());
    let source = root.path().join("ftb");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("instance.json"),br#"{"name":"Test","mcVersion":"1.21.1","jvmArgs":"-Dflag=true -Xmx2G","modLoader":"forge-1.2.3"}"#).unwrap();
    let response = created(engine.instances_import(ftb(&source, "FTB")).unwrap());
    assert_eq!(
        response.warning.as_deref().unwrap(),
        "The imported JVM arguments were invalid or unsupported and were skipped."
    );
    let config = crate::read_config(&engine.instance("FTB").unwrap().join("instance.cfg")).unwrap();
    assert!(!config.contains_key("JvmArgs"));
}

#[test]
fn cancellation_is_bound_to_operation() {
    let (root, engine) = engine();
    let path = root.path().join("pack.zip");
    let names = (0..5000)
        .map(|i| format!("minecraft/config/{i}"))
        .collect::<Vec<_>>();
    let mut entries = names
        .iter()
        .map(|name| (name.as_str(), b"test".as_slice()))
        .collect::<Vec<_>>();
    entries.extend([
        ("instance.cfg", b"InstanceType=OneSix".as_slice()),
        ("mmc-pack.json", PROFILE),
    ]);
    fs::write(&path, zip(&entries)).unwrap();
    let worker = engine.clone();
    let pending = std::thread::spawn(move || {
        worker.instances_import(ImportRequest {
            operation_id: Some("active".into()),
            ..archive_request(&path, "Cancelled")
        })
    });
    assert!(!engine.cancel_import("stale"));
    let start = Instant::now();
    while !engine
        .import_progress("active")
        .is_some_and(|s| s.percent > 0)
    {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(engine.cancel_import("active"));
    assert!(!engine.cancel_import("active"));
    assert!(matches!(
        pending.join().unwrap().unwrap(),
        CreationOutcome::Cancelled
    ));
    assert!(engine.import_progress("active").is_none());
    assert!(engine.instance("Cancelled").is_err());
    let staging = engine.data.join("instances/.tmp");
    assert!(!staging.exists() || fs::read_dir(staging).unwrap().next().is_none());
}

#[cfg(feature = "qa-fixtures")]
#[test]
fn cancellation_after_a_staged_file_removes_only_the_import() {
    let (root, engine) = crate::shutdown_tests::paused("archive-extraction");
    let path = root.path().join("pack.zip");
    let raw = zip(&[
        ("instance.cfg", b"InstanceType=OneSix"),
        ("mmc-pack.json", PROFILE),
        ("minecraft/config/entry-1", b"first"),
        ("minecraft/config/entry-2", b"second"),
    ]);
    fs::write(&path, &raw).unwrap();
    let staging = engine.data.join("instances/.tmp");
    let untouched = staging.join("unrelated");
    fs::create_dir_all(&untouched).unwrap();
    let request = ImportRequest {
        operation_id: Some("active".into()),
        ..archive_request(&path, "Cancelled")
    };
    let worker = engine.clone();
    let pending = std::thread::spawn(move || worker.instances_import(request));
    let start = Instant::now();
    let first = loop {
        if let Some(file) = fs::read_dir(&staging)
            .unwrap()
            .flatten()
            .map(|entry| entry.path().join("minecraft/config/entry-1"))
            .find(|file| fs::read(file).is_ok_and(|data| data == b"first"))
        {
            break file;
        }
        assert!(start.elapsed() < Duration::from_secs(5) && !pending.is_finished());
        std::thread::sleep(Duration::from_millis(5));
    };
    let progress = engine.import_progress("active").unwrap();
    assert!((40..100).contains(&progress.percent) && progress.can_cancel);
    assert!(!first.with_file_name("entry-2").exists());
    assert!(engine.cancel_import("active"));
    assert!(!engine.import_progress("active").unwrap().can_cancel);
    let gate = engine
        .home
        .join("SheepQA/runtime")
        .join(format!(".hold-archive-extraction-{}", std::process::id()));
    fs::remove_dir(gate).unwrap();
    assert!(matches!(
        pending.join().unwrap().unwrap(),
        CreationOutcome::Cancelled
    ));
    assert_eq!(fs::read(path).unwrap(), raw);
    assert!(!engine.data.join("instances/Cancelled").exists());
    assert_eq!(fs::read_dir(&staging).unwrap().count(), 1);
    assert!(untouched.is_dir());
}

#[test]
fn import_export_roundtrips() {
    let (root, engine) = engine();
    let path = root.path().join("input.zip");
    fs::write(
        &path,
        zip(&[
            ("manifest.json", CURSE),
            ("overrides/config/fixture", b"before"),
            ("overrides/config/.env", b"hidden"),
            ("overrides/debug-profile.json", b"{}"),
            ("overrides/saves/test", b"world"),
        ]),
    )
    .unwrap();
    let result = created(
        engine
            .instances_import(archive_request(&path, "Original"))
            .unwrap(),
    );
    let original = engine.instance(&result.id).unwrap();
    assert!(original.join("curseforge-files.json").is_file());
    assert!(!original.join("minecraft/config/.env").exists());
    let preview = engine.instances_export_preview("Original".into()).unwrap();
    let mut files: Vec<_> = preview.files.into_iter().zip(preview.sizes).collect();
    files.sort();
    assert_eq!(
        files,
        [
            ("config/fixture".into(), 6),
            ("debug-profile.json".into(), 2),
            ("saves/test".into(), 5),
        ]
    );
    let selection = ExportSelection {
        files: files
            .into_iter()
            .map(|(path, _)| path)
            .filter(|path| ArchivePreview::default_file(path))
            .collect(),
        include_directories: true,
    };
    fs::write(original.join("minecraft/config/after-preview"), b"exclude").unwrap();
    fs::create_dir(original.join("minecraft/config/empty")).unwrap();
    for (name, format, suffix) in [
        ("instance", ExportFormat::Instance, "zip"),
        (
            "curseforge",
            ExportFormat::CurseForge {
                name: String::new(),
                version: "1.0.0".into(),
                author: String::new(),
                references: true,
            },
            "zip",
        ),
        (
            "modrinth",
            ExportFormat::Modrinth {
                name: String::new(),
                version: "1.0.0".into(),
                summary: String::new(),
            },
            "mrpack",
        ),
    ] {
        let output = root.path().join(format!("{name}.{suffix}"));
        let request = ExportRequest {
            instance_id: "Original".into(),
            path: output.clone(),
            format,
            selection: Some(selection.clone()),
        };
        engine.instances_export(request.clone()).unwrap();
        assert!(engine.instances_export(request.clone()).is_err());
        let archive = zip::ZipArchive::new(fs::File::open(&output).unwrap()).unwrap();
        assert!(
            !archive
                .file_names()
                .any(|p| p.unwrap().ends_with("debug-profile.json"))
        );
        assert!(
            archive
                .file_names()
                .any(|path| path.unwrap().ends_with("config/empty/"))
        );
        assert!(
            !archive
                .file_names()
                .any(|path| path.unwrap().ends_with("after-preview"))
        );
        let result = created(
            engine
                .instances_import(archive_request(&output, name))
                .unwrap(),
        );
        let instance = engine.instance(&result.id).unwrap();
        assert_eq!(
            fs::read(instance.join("minecraft/config/fixture")).unwrap(),
            b"before"
        );
        assert!(!instance.join("minecraft/saves").exists());
        assert!(!instance.join("minecraft/debug-profile.json").exists());
        if name == "curseforge" {
            assert!(instance.join("curseforge-files.json").exists());
        }
        if name != "instance" {
            let mut included = request;
            included.path = root.path().join(format!("settings-{name}.{suffix}"));
            included
                .selection
                .as_mut()
                .unwrap()
                .files
                .insert("debug-profile.json".into());
            engine.instances_export(included.clone()).unwrap();
            let mut pack = zip::ZipArchive::new(fs::File::open(&included.path).unwrap()).unwrap();
            let mut bytes = Vec::new();
            std::io::copy(
                &mut pack.by_name("overrides/debug-profile.json").unwrap(),
                &mut bytes,
            )
            .unwrap();
            assert_eq!(bytes, b"{}");
            assert!(
                !pack
                    .file_names()
                    .any(|p| p.unwrap().starts_with("overrides/saves/"))
            );
        }
    }
    let output = root.path().join("stale.zip");
    fs::remove_file(original.join("minecraft/config/fixture")).unwrap();
    let stale = ExportRequest {
        instance_id: "Original".into(),
        path: output.clone(),
        format: ExportFormat::Instance,
        selection: Some(selection),
    };
    assert!(
        engine
            .instances_export(stale)
            .unwrap_err()
            .contains("no longer available")
    );
    assert!(!output.exists());
}

#[test]
fn root_debug_profile_requires_independent_selection_and_survives_reimport() {
    let (root, engine) = engine();
    let input = root.path().join("input.zip");
    let profile = br#"{"custom":{},"DataVersion":3955}"#;
    fs::write(
        &input,
        zip(&[
            ("instance.cfg", CONFIG),
            ("mmc-pack.json", PROFILE),
            (".minecraft/debug-profile.json", profile),
            (".minecraft/options.txt", b"options"),
            (".minecraft/debug-profile.json.bak", b"backup"),
            (".minecraft/other.json", b"other"),
            (".minecraft/credentials.json", b"private"),
        ]),
    )
    .unwrap();
    let original = created(engine.instances_import(local(&input)).unwrap());
    let game = engine.instance(&original.id).unwrap().join("minecraft");
    assert_eq!(fs::read(game.join("debug-profile.json")).unwrap(), profile);
    for name in ["debug-profile.json.bak", "other.json", "credentials.json"] {
        assert!(!game.join(name).exists());
        fs::write(game.join(name), b"excluded").unwrap();
    }
    let preview = engine
        .instances_export_preview(original.id.clone())
        .unwrap();
    let mut files: Vec<_> = preview.files.into_iter().zip(preview.sizes).collect();
    files.sort();
    assert_eq!(
        files,
        [
            ("debug-profile.json".into(), profile.len() as u64),
            ("options.txt".into(), 7),
        ]
    );
    assert!(
        files
            .iter()
            .all(|(path, _)| !ArchivePreview::default_file(path))
    );
    for (name, selected) in [
        ("implicit", None),
        ("options", Some(vec!["options.txt"])),
        ("profile", Some(vec!["debug-profile.json"])),
        ("both", Some(vec!["options.txt", "debug-profile.json"])),
    ] {
        let path = root.path().join(format!("{name}.zip"));
        let selection = selected.as_ref().map(|files| ExportSelection {
            files: files.iter().map(|file| file.to_string()).collect(),
            include_directories: true,
        });
        engine
            .instances_export(ExportRequest {
                instance_id: original.id.clone(),
                path: path.clone(),
                format: ExportFormat::Instance,
                selection,
            })
            .unwrap();
        let archive = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        let mut included: Vec<_> = archive
            .file_names()
            .filter_map(|file| file.unwrap().strip_prefix("minecraft/").map(str::to_owned))
            .filter(|file| !file.is_empty())
            .collect();
        included.sort();
        let mut expected = selected.unwrap_or_default();
        expected.sort();
        assert_eq!(included, expected);
        let copy = created(engine.instances_import(local(&path)).unwrap());
        let game = engine.instance(&copy.id).unwrap().join("minecraft");
        for (file, bytes) in [
            ("debug-profile.json", profile.as_slice()),
            ("options.txt", b"options"),
        ] {
            if expected.contains(&file) {
                assert_eq!(fs::read(game.join(file)).unwrap(), bytes);
            } else {
                assert!(!game.join(file).exists());
            }
        }
    }
}

#[test]
fn root_debug_profile_rejects_non_files_and_unsafe_paths() {
    let (root, engine) = engine();
    let input = root.path().join("input.zip");
    for path in [
        "minecraft/debug-profile.json/",
        "minecraft/../debug-profile.json",
    ] {
        fs::write(
            &input,
            zip(&[
                ("instance.cfg", CONFIG),
                ("mmc-pack.json", PROFILE),
                (path, b""),
            ]),
        )
        .unwrap();
        assert!(engine.instances_import(local(&input)).is_err());
    }
    let mut archive = ZipWriter::new(fs::File::create(&input).unwrap());
    archive
        .add_symlink(
            "minecraft/debug-profile.json",
            "options.txt",
            SimpleFileOptions::default(),
        )
        .unwrap();
    archive.finish().unwrap();
    assert!(
        engine
            .instances_import(local(&input))
            .unwrap_err()
            .contains("links")
    );
    fs::write(
        &input,
        zip(&[("instance.cfg", CONFIG), ("mmc-pack.json", PROFILE)]),
    )
    .unwrap();
    let original = created(engine.instances_import(local(&input)).unwrap());
    let game = engine.instance(&original.id).unwrap().join("minecraft");
    let profile = game.join("debug-profile.json");
    let output = root.path().join("output.zip");
    let request = ExportRequest {
        instance_id: original.id.clone(),
        path: output.clone(),
        format: ExportFormat::Instance,
        selection: Some(ExportSelection {
            files: ["debug-profile.json".into()].into(),
            include_directories: true,
        }),
    };
    fs::create_dir(&profile).unwrap();
    for link in [false, true] {
        if link {
            fs::remove_dir(&profile).unwrap();
            crate::platform_fs::symlink(&input, &profile).unwrap();
        }
        assert!(
            engine
                .instances_export_preview(original.id.clone())
                .is_err()
        );
        assert!(engine.instances_export(request.clone()).is_err());
        assert!(!output.exists());
    }
}

#[test]
fn only_complete_manifests_are_eligible_for_local_duplicate_updates() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("index.mrpack");
    let original: Value = serde_json::from_slice(MODRINTH).unwrap();
    for field in ["name", "versionId"] {
        for value in [
            Value::Null,
            json!(0),
            json!(""),
            json!("  "),
            json!("Value"),
        ] {
            let mut data = original.clone();
            if value.is_null() {
                data.as_object_mut().unwrap().remove(field);
            } else {
                data[field] = value.clone();
            }
            fs::write(
                &path,
                zip(&[("modrinth.index.json", &serde_json::to_vec(&data).unwrap())]),
            )
            .unwrap();
            let mut pack = import::Archive::open(
                &path,
                &import::ArchiveOptions::default(),
                &Operation::default(),
            )
            .unwrap();
            assert_eq!(pack.local_modrinth().unwrap().is_some(), value == "Value");
        }
    }
}

#[test]
fn modrinth_catalog_artwork_prefers_user_then_root_then_overrides() {
    let (root, engine) = engine();
    let path = root.path().join("artwork.mrpack");
    let art = |color| {
        let pixels = image::RgbaImage::from_pixel(2, 2, image::Rgba(color));
        crate::icons::encode(&pixels.into(), image::ImageFormat::Png).unwrap()
    };
    let root_art = art([255, 0, 0, 255]);
    let override_art = art([0, 0, 255, 255]);
    let prior = engine.data.join("icons/Modrinth-0123456789abcdef.png");
    fs::create_dir_all(prior.parent().unwrap()).unwrap();
    fs::write(&prior, &override_art).unwrap();
    let install = ModrinthInstall {
        source: ModrinthSource::VerifiedCatalog,
        ..Default::default()
    };
    let create = |name: &str, choice: Option<&str>| {
        let mut settings = settings(name);
        settings.icon = choice.map(str::to_owned);
        let instance = engine
            .stage_instance_with_icon(&settings, None, |stage| {
                engine.stage_modrinth(&install, stage, &path)
            })
            .unwrap();
        let folder = engine.instance(&instance.id).unwrap();
        crate::read_config(&folder.join("instance.cfg")).unwrap()["iconKey"].clone()
    };
    fs::write(
        &path,
        zip(&[
            ("modrinth.index.json", MODRINTH),
            ("icon.png", &root_art),
            ("overrides/icon.png", &override_art),
        ]),
    )
    .unwrap();
    assert_eq!(create("Explicit", Some("grass")), "grass");
    assert_eq!(
        create("Existing", Some("Modrinth-0123456789abcdef")),
        "Modrinth-0123456789abcdef"
    );
    let key = create("Root", None);
    assert!(key.starts_with("Modrinth-"));
    assert_eq!(
        engine.icon_image(&key).unwrap().to_rgba8(),
        image::load_from_memory(&root_art).unwrap().to_rgba8()
    );
    let imported = created(
        engine
            .instances_import(archive_request(&path, "Portable"))
            .unwrap(),
    );
    let folder = engine.instance(&imported.id).unwrap();
    assert_eq!(
        crate::read_config(&folder.join("instance.cfg")).unwrap()["iconKey"],
        "grass"
    );
    let update = root.path().join("update");
    fs::create_dir(&update).unwrap();
    let (_, icon) = engine
        .stage_modrinth(
            &ModrinthInstall {
                updating: true,
                source: ModrinthSource::VerifiedCatalog,
                ..Default::default()
            },
            &update,
            &path,
        )
        .unwrap();
    assert!(icon.is_none());
    for (name, bytes) in [("Override", None), ("InvalidRoot", Some(&b"bad"[..]))] {
        let mut files = vec![
            ("modrinth.index.json", MODRINTH),
            ("overrides/icon.png", override_art.as_slice()),
        ];
        if let Some(bytes) = bytes {
            files.push(("icon.png", bytes));
        }
        fs::write(&path, zip(&files)).unwrap();
        let key = create(name, None);
        assert_eq!(
            engine.icon_image(&key).unwrap().to_rgba8(),
            image::load_from_memory(&override_art).unwrap().to_rgba8()
        );
        let folder = engine.instance(name).unwrap();
        assert_eq!(
            fs::read(folder.join("minecraft/icon.png")).unwrap(),
            override_art
        );
    }
    fs::write(
        &path,
        zip(&[("modrinth.index.json", MODRINTH), ("icon.png", b"bad")]),
    )
    .unwrap();
    assert_eq!(create("Fallback", None), "grass");
    assert_eq!(engine.custom_icons().len(), 4);
    assert_eq!(fs::read(prior).unwrap(), override_art);
}

#[test]
fn cancelled_modrinth_catalog_creation_leaves_no_bundled_icon() {
    let (root, engine) = engine();
    let path = root.path().join("cancel.mrpack");
    let art = crate::icons::encode(
        &image::DynamicImage::new_rgba8(2, 2),
        image::ImageFormat::Png,
    )
    .unwrap();
    fs::write(
        &path,
        zip(&[("modrinth.index.json", MODRINTH), ("icon.png", &art)]),
    )
    .unwrap();
    let operation = Operation::default();
    let result =
        engine.stage_instance_with_icon(&settings("Cancelled"), Some(&operation), |stage| {
            let staged = engine.stage_modrinth(
                &ModrinthInstall {
                    source: ModrinthSource::VerifiedCatalog,
                    ..Default::default()
                },
                stage,
                &path,
            )?;
            assert!(staged.1.is_some());
            operation.cancelled.store(true, Ordering::Release);
            Ok(staged)
        });
    assert_eq!(result.unwrap_err(), CANCELLED);
    assert!(engine.instance("Cancelled").is_err());
    assert!(engine.custom_icons().is_empty());
}

#[test]
fn modrinth_overrides_and_technic_metadata() {
    let (root, engine) = engine();
    let path = root.path().join("sample.mrpack");
    fs::write(
        &path,
        zip(&[
            ("modrinth.index.json", MODRINTH),
            ("overrides/config/test", b"base"),
            ("client-overrides/config/test", b"client"),
            ("overrides/saves/world", b"save"),
        ]),
    )
    .unwrap();
    let target = root.path().join("target");
    fs::create_dir(&target).unwrap();
    engine
        .stage_modrinth(
            &ModrinthInstall {
                updating: true,
                ..Default::default()
            },
            &target,
            &path,
        )
        .unwrap();
    assert_eq!(
        fs::read(target.join("minecraft/config/test")).unwrap(),
        b"client"
    );
    assert!(!target.join("minecraft/saves").exists());
    let hashes: Value =
        serde_json::from_slice(&fs::read(target.join("mrpack/override-hashes.json")).unwrap())
            .unwrap();
    assert_eq!(hashes["config/test"].as_str().unwrap().len(), 64);
    let unpacked = root.path().join("unpacked");
    engine
        .extract_modrinth(&path, &unpacked, &|| false)
        .unwrap();
    assert_eq!(
        fs::read(unpacked.join("modrinth.index.json")).unwrap(),
        MODRINTH
    );
    let nested = zip(&[(
        "version.json",
        br#"{"inheritsFrom":"1.21","libraries":[{"name":"net.fabricmc:fabric-loader:0.15.11"}]}"#,
    )]);
    let path = root.path().join("technic.zip");
    fs::write(
        &path,
        zip(&[("bin/modpack.jar", &nested), ("mods/test.jar", b"fixture")]),
    )
    .unwrap();
    let target = root.path().join("technic");
    fs::create_dir(&target).unwrap();
    engine
        .stage_technic_archives(None, &target, &[path])
        .unwrap();
    let profile: Value =
        serde_json::from_slice(&fs::read(target.join("mmc-pack.json")).unwrap()).unwrap();
    assert_eq!(
        profile["components"][1]["uid"],
        "net.fabricmc.fabric-loader"
    );
    assert_eq!(profile["components"][1]["version"], "0.15.11");
}

#[test]
fn technic_catalog_preserves_pack_files_and_overlays_without_expanding_local_imports() {
    let (root, engine) = engine();
    let package = root.path().join("catalog.zip");
    fs::write(
        &package,
        zip(&[
            ("bin/version.json", br#"{"inheritsFrom":"1.20.1"}"#),
            ("bin/extra/patch.dat", b"other bin payload"),
            ("pack-data/theme.conf", b"initial"),
            ("optionsof.txt", b"mod settings"),
            ("debug-profile.json", b"{}"),
            ("mods/sample.jar", b"mod"),
            ("pack-data/accounts.json", b"ignored"),
            ("Packwiz-Installer-Bootstrap.JAR", b"ignored"),
            ("unused/.git/config", b"ignored"),
            (".env", b"ignored"),
        ]),
    )
    .unwrap();
    let layer = root.path().join("layer.zip");
    fs::write(
        &layer,
        zip(&[
            ("pack-data/theme.conf", b"updated"),
            ("new-folder/manual.txt", b"additional data"),
            ("new-folder/.ssh/config", b"ignored"),
        ]),
    )
    .unwrap();
    for (name, files, expected) in [
        ("single", vec![package.clone()], b"initial".as_slice()),
        (
            "solder",
            vec![package.clone(), layer],
            b"updated".as_slice(),
        ),
    ] {
        let stage = root.path().join(name);
        engine.stage_technic_archives(None, &stage, &files).unwrap();
        let game = stage.join("minecraft");
        assert_eq!(
            fs::read(game.join("pack-data/theme.conf")).unwrap(),
            expected
        );
        assert_eq!(
            fs::read(game.join("bin/extra/patch.dat")).unwrap(),
            b"other bin payload"
        );
        assert_eq!(
            fs::read(game.join("optionsof.txt")).unwrap(),
            b"mod settings"
        );
        assert_eq!(fs::read(game.join("mods/sample.jar")).unwrap(), b"mod");
        if name == "solder" {
            assert_eq!(
                fs::read(game.join("new-folder/manual.txt")).unwrap(),
                b"additional data"
            );
        }
        for path in [
            "pack-data/accounts.json",
            "Packwiz-Installer-Bootstrap.JAR",
            "unused/.git",
            ".env",
            "new-folder/.ssh",
        ] {
            assert!(!game.join(path).exists());
        }
    }
    let imported = created(
        engine
            .instances_import(archive_request(&package, "Local"))
            .unwrap(),
    );
    let game = engine.instance(&imported.id).unwrap().join("minecraft");
    assert_eq!(fs::read(game.join("mods/sample.jar")).unwrap(), b"mod");
    assert_eq!(fs::read(game.join("debug-profile.json")).unwrap(), b"{}");
    for path in ["bin/extra", "pack-data", "optionsof.txt", ".env"] {
        assert!(!game.join(path).exists());
    }
    fs::write(&package, zip(&[("../outside", b"invalid")])).unwrap();
    assert!(
        engine
            .stage_technic_archives(None, &root.path().join("invalid"), &[package])
            .is_err()
    );
    assert!(!root.path().join("invalid/outside").exists());
}

#[test]
fn ftb_discovery_merges_remembered_and_detected_folders_without_following_links() {
    let (_root, engine) = engine();
    let settings = engine.home.join(if cfg!(target_os = "macos") {
        "Library/Application Support/.ftba"
    } else {
        ".ftba"
    });
    let detected = engine.home.join("detected");
    let custom = engine.home.join("custom");
    for (folder, name) in [(&detected, "Detected"), (&custom, "Custom")] {
        let source = folder.join(".pack");
        fs::create_dir_all(&source).unwrap();
        fs::write(
            source.join("instance.json"),
            json!({"name":name,"mcVersion":"1.21.1"}).to_string(),
        )
        .unwrap();
    }
    fs::create_dir_all(settings.join("storage")).unwrap();
    fs::create_dir_all(settings.join("bin")).unwrap();
    fs::write(settings.join("storage/settings.json"), b"bad json").unwrap();
    fs::write(
        settings.join("bin/settings.json"),
        json!({"instanceLocation":detected}).to_string(),
    )
    .unwrap();
    fs::create_dir(custom.join("invalid")).unwrap();
    fs::write(custom.join("invalid/instance.json"), b"{}").unwrap();
    let link = custom.join("linked");
    crate::platform_fs::symlink(detected.join(".pack"), &link).unwrap();

    let list = engine.instances_ftb_app_list(None).unwrap();
    assert_eq!(
        list.directory,
        detected.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(list.items.len(), 1);
    assert!(!engine.global().unwrap().contains_key("FTBAppInstancesPath"));
    let list = engine.instances_ftb_app_list(Some(detected)).unwrap();
    assert_eq!(list.items.len(), 1);

    let list = engine.instances_ftb_app_list(Some(custom.clone())).unwrap();
    assert_eq!(
        list.directory,
        custom.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(list.items.len(), 2);
    assert_eq!(list.items[0].name, "Custom");
    assert_eq!(list.items[1].name, "Detected");
    assert!(engine.instances_ftb_app_list(Some(link)).is_err());
    let remembered = engine.instances_ftb_app_list(None).unwrap();
    assert_eq!(remembered.directory, list.directory);
    assert_eq!(remembered.items.len(), 2);
}

#[test]
fn ftb_local_import_only() {
    let (root, engine) = engine();
    let folder = root.path().join("local");
    let source = folder.join("instance");
    fs::create_dir_all(source.join(".ftbapp")).unwrap();
    fs::write(source.join("instance.json"),br#"{"name":"FTB","mcVersion":"1.21.1","version":"1","totalPlayTime":42000,"jvmArgs":"-Dtest=true"}"#).unwrap();
    fs::write(source.join(".ftbapp/version.json"),br#"{"targets":[{"name":"minecraft","version":"1.21.1"},{"name":"fabric","version":"0.16.10"}]}"#).unwrap();
    let color = image::Rgba([10, 20, 30, 255]);
    image::RgbaImage::from_pixel(256, 128, color)
        .save_with_format(source.join("folder.jpg"), image::ImageFormat::Png)
        .unwrap();
    let list = engine.instances_ftb_app_list(Some(folder)).unwrap();
    assert_eq!(list.items[0].loader, "Fabric 0.16.10");
    assert_eq!(
        list.items[0].path,
        source.canonicalize().unwrap().to_str().unwrap()
    );
    let icon = list.items[0].icon.as_ref().unwrap();
    assert_eq!(icon.dimensions(), (128, 64));
    assert_eq!(*icon.get_pixel(0, 0), color);
    let result = created(engine.instances_import(ftb(&source, "Local")).unwrap());
    let instance = engine.instance(&result.id).unwrap();
    let config = crate::read_config(&instance.join("instance.cfg")).unwrap();
    assert_eq!(config["totalTimePlayed"], "42");
    assert_eq!(config["JvmArgs"], "-Dtest=true");
    assert!(config["iconKey"].starts_with("ftb-app-"));
    let icon = engine.icon_image(&config["iconKey"]).unwrap().into_rgba8();
    assert_eq!(*icon.get_pixel(0, 0), color);
    crate::platform_fs::symlink("instance.json", source.join("bad")).unwrap();
    assert!(engine.instances_import(ftb(&source, "Unsafe")).is_err());
    assert!(engine.instance("Unsafe").is_err());
}

#[test]
fn import_events_are_bounded_and_close_cancellation_at_publication() {
    let (sender, receiver) = async_channel::unbounded();
    let op = Operation {
        id: "example".into(),
        events: Some(sender),
        ..Operation::default()
    };
    op.notify();
    for current in 0..=950 {
        op.report(current);
    }
    op.publish().unwrap();
    let mut values = Vec::new();
    while let Ok(Event::Import(status)) = receiver.try_recv() {
        assert_eq!(status.id, "example");
        assert_eq!(status.can_cancel, status.percent != 100);
        values.push(status.percent);
    }
    assert_eq!(values, (0..=95).chain([100]).collect::<Vec<_>>());
}

#[test]
fn publication_closes_the_cancellation_window_for_the_exact_operation() {
    let (_tmp, engine) = engine();
    *engine.archive.current.lock().unwrap() = Some(Arc::new(Operation {
        id: "commit".into(),
        ..Operation::default()
    }));
    assert!(engine.publish_updated_pack(Some("other")).is_err());
    assert!(engine.import_progress("commit").unwrap().can_cancel);
    engine.publish_updated_pack(Some("commit")).unwrap();
    let status = engine.import_progress("commit").unwrap();
    assert!(!status.can_cancel);
    assert_eq!(status.percent, 100);
    assert!(!engine.cancel_import("commit"));
}

#[test]
fn creation_prefetch_honors_setting_preserves_warnings_and_cancels() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (_root, engine) = engine();
    let path = engine.data.join("staging");
    fs::create_dir_all(path.join("patches")).unwrap();
    fs::write(path.join("instance.cfg"), b"InstanceType=OneSix\n").unwrap();
    fs::write(path.join("mmc-pack.json"), PROFILE).unwrap();
    fs::write(path.join("patches/net.minecraft.json"), json!({
        "formatVersion":1, "uid":"net.minecraft", "version":"1.21.1",
        "name":"Minecraft", "mainJar":{"name":"fixture:game:1","MMC-hint":"local","MMC-filename":"fixture.jar"}
    }).to_string()).unwrap();

    let response = Some("Existing installer notice.".to_owned());
    let prepare = || {
        engine
            .prepare_created_instance(&path, response.clone(), || false)
            .unwrap()
    };
    assert_eq!(prepare(), response);
    let saves = path.join("minecraft/saves");
    assert!(!saves.exists());
    fs::write(engine.data.join("sheeplauncher.cfg"), "").unwrap();
    let notice = prepare();
    assert!(saves.is_dir());
    let warning = notice.as_deref().unwrap();
    assert!(warning.starts_with("Existing installer notice.\n\n"));
    assert!(warning.contains("retry at launch"));
    fs::create_dir_all(path.join("libraries")).unwrap();
    fs::write(path.join("libraries/fixture.jar"), b"fixture").unwrap();
    assert_eq!(prepare(), response);
    let checks = AtomicUsize::new(0);
    assert_eq!(
        engine
            .prepare_created_instance(&path, response.clone(), || checks
                .fetch_add(1, Ordering::Relaxed)
                >= 2)
            .unwrap_err(),
        "Aborted"
    );
    assert_eq!(
        engine
            .prepare_created_instance(&path, response, || true)
            .unwrap_err(),
        "Aborted"
    );
    assert!(engine.instance("Fixture").is_err());
}

#[test]
fn curseforge_zip_does_not_attempt_creation_prefetch() {
    let (root, engine) = engine();
    fs::write(
        engine.data.join("sheeplauncher.cfg"),
        "DownloadGameFilesDuringInstanceCreation=true\nMetaURLOverride=http://127.0.0.1:1\n",
    )
    .unwrap();
    let path = root.path().join("local.zip");
    fs::write(&path, zip(&[("manifest.json", CURSE)])).unwrap();
    let result = created(
        engine
            .instances_import(archive_request(&path, "LocalPack"))
            .unwrap(),
    );
    let instance = engine.instance(&result.id).unwrap();
    assert!(instance.join("curseforge-files.json").is_file());
    assert!(
        !result
            .warning
            .as_deref()
            .unwrap_or("")
            .contains("retry at launch")
    );
    assert!(!engine.data.join("meta/net.minecraft").exists());
}

#[test]
fn staged_template_import_can_be_cancelled_until_publication_or_stopped() {
    for shutdown in [false, true] {
        let (root, engine) = engine();
        let path = root.path().join("pack.zip");
        fs::write(
            &path,
            zip(&[
                ("instance.cfg", b"InstanceType=OneSix"),
                ("mmc-pack.json", PROFILE),
            ]),
        )
        .unwrap();
        fs::create_dir_all(engine.data.join("template")).unwrap();
        fs::write(engine.data.join("template/options.txt"), b"fixture").unwrap();
        fs::write(
            engine.data.join("sheeplauncher.cfg"),
            "TemplateDir=template\nDownloadGameFilesDuringInstanceCreation=false\n",
        )
        .unwrap();
        let template = engine.instances_template(()).unwrap().unwrap();
        assert_ne!(template, "");
        let guard = engine.library.mutations.lock().unwrap();
        let worker = engine.clone();
        let pending = std::thread::spawn(move || {
            let mut request = archive_request(&path, "Interrupted");
            request.operation_id = Some("template".into());
            request.settings.template_id = Some(template);
            request.settings.group = "Draft".into();
            worker.instances_import(request)
        });
        let staging = engine.data.join("instances/.tmp");
        let start = Instant::now();
        while !fs::read_dir(&staging).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|entry| entry.path().join("minecraft/options.txt").is_file())
        }) {
            assert!(!pending.is_finished() && start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(engine.import_progress("template").unwrap().can_cancel);
        let close = shutdown.then(|| {
            let closing = engine.clone();
            let worker = std::thread::spawn(move || closing.shutdown());
            while !engine.stopping() {
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::yield_now();
            }
            worker
        });
        if !shutdown {
            assert!(engine.cancel_import("template"));
        }
        drop(guard);
        if let Some(close) = close {
            close.join().unwrap();
            assert!(engine.import_progress("template").is_none());
            assert_eq!(fs::read_dir(&staging).unwrap().count(), 0);
        }
        assert!(matches!(
            pending.join().unwrap().unwrap(),
            CreationOutcome::Cancelled
        ));
        assert!(engine.import_progress("template").is_none());
        assert_eq!(fs::read_dir(staging).unwrap().count(), 0);
        assert!(!engine.data.join("instances/Interrupted").exists());
        assert!(!engine.data.join("instgroups.json").exists());
    }
}

#[test]
fn mixed_case_mods_in_both_override_roots_require_consent() {
    for bundled in [
        "overrides/Mods/fixture.jar",
        "client-overrides/mOdS/fixture.jar",
    ] {
        let (root, engine) = engine();
        let path = root.path().join("mixed.mrpack");
        fs::write(
            &path,
            zip(&[("modrinth.index.json", MODRINTH), (bundled, b"fixture")]),
        )
        .unwrap();
        for allow in [true, false] {
            let staging = root.path().join(format!("stage-{allow}"));
            fs::create_dir(&staging).unwrap();
            let error = engine
                .stage_modrinth(
                    &ModrinthInstall {
                        remote: true,
                        allow_bundled_mods: Some(allow),
                        ..Default::default()
                    },
                    &staging,
                    &path,
                )
                .unwrap_err();
            assert!(error.contains("bundled mods"));
            assert!(engine.instance("Remote").is_err());
        }
        let catalog = root.path().join("catalog");
        fs::create_dir(&catalog).unwrap();
        engine
            .stage_modrinth(
                &ModrinthInstall {
                    remote: true,
                    allow_bundled_mods: Some(false),
                    source: ModrinthSource::VerifiedCatalog,
                    ..Default::default()
                },
                &catalog,
                &path,
            )
            .unwrap();
        assert_eq!(
            fs::read(
                catalog
                    .join("minecraft")
                    .join(bundled.split_once('/').unwrap().1)
            )
            .unwrap(),
            b"fixture"
        );
        assert_eq!(
            engine
                .instances_import(bundled_request(&path, false, Some(false)))
                .unwrap_err(),
            "BUNDLED_MODS_CONFIRMATION_REQUIRED"
        );
        let result = created(
            engine
                .instances_import(ImportRequest {
                    settings: settings("Local"),
                    ..bundled_request(&path, false, Some(true))
                })
                .unwrap(),
        );
        let game = crate::game_root(&engine.instance(&result.id).unwrap());
        let relative = bundled.split_once('/').unwrap().1;
        assert_eq!(fs::read(game.join(relative)).unwrap(), b"fixture");
    }
}

#[test]
fn optional_mods_cannot_overwrite_an_already_disabled_file() {
    let (root, engine) = engine();
    let mut manifest: Value = serde_json::from_slice(MODRINTH).unwrap();
    let file = |name: &str, client: &str| {
        json!({
            "path":name,"env":{"client":client},"hashes":{"sha512":"0".repeat(128)},
            "downloads":["https://example.invalid/synthetic"]
        })
    };
    manifest["files"] = json!([
        file("mods/sample.jar", "optional"),
        file("mods/sample.jar.disabled", "required")
    ]);
    let path = root.path().join("collision.mrpack");
    fs::write(
        &path,
        zip(&[("modrinth.index.json", manifest.to_string().as_bytes())]),
    )
    .unwrap();
    assert_eq!(
        engine
            .instances_import(archive_request(&path, "Collision"))
            .unwrap_err(),
        "Invalid file path in pack index."
    );
    assert!(engine.instance("Collision").is_err());
}

#[test]
fn ftb_app_import_honors_the_same_cancellation_window() {
    let (root, engine) = engine();
    let source = root.path().join("ftb");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("instance.json"),
        br#"{"name":"Test","mcVersion":"1.21.1"}"#,
    )
    .unwrap();
    let operation = Operation::default();
    operation.cancelled.store(true, Ordering::Release);
    assert_eq!(
        engine
            .import_ftb_app(&settings("Cancelled"), &source, &operation)
            .unwrap_err(),
        CANCELLED
    );
    assert!(engine.instance("Cancelled").is_err());
    assert!(source.join("instance.json").is_file());
    assert!(
        engine
            .instances_import(ImportRequest {
                operation_id: Some("../invalid".into()),
                ..ftb(&source, "Invalid")
            })
            .is_err()
    );
    assert!(engine.instance("Invalid").is_err());
}

#[test]
fn copying_checks_for_cancellation_and_source_changes_between_blocks() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("payload");
    fs::write(&source, vec![b'a'; 2 * 65536]).unwrap();
    let mut output = Vec::new();
    let reads = std::cell::Cell::new(0);
    let result =
        super::fs::copy_regular(std::fs::File::open(&source).unwrap(), &mut output, &|| {
            reads.set(reads.get() + 1);
            reads.get() > 1
        });
    assert_eq!(result.unwrap_err(), "Aborted");
    assert_eq!(output.len(), 65536);
    let mut output = Vec::new();
    #[cfg(windows)]
    {
        // Avoid truncating the file before attempting a competing in-place write.
        let mut writer = fs::OpenOptions::new().write(true).open(&source).unwrap();
        let result =
            super::fs::copy_regular(fs::File::open(&source).unwrap(), &mut output, &|| {
                assert_eq!(
                    writer
                        .try_clone()
                        .unwrap()
                        .write(b"b")
                        .unwrap_err()
                        .raw_os_error(),
                    Some(windows_sys::Win32::Foundation::ERROR_LOCK_VIOLATION as i32)
                );
                false
            });
        result.unwrap();
        assert_eq!(output, vec![b'a'; 2 * 65536]);
        writer.write_all(b"b").unwrap();
    }
    #[cfg(not(windows))]
    {
        let result =
            super::fs::copy_regular(std::fs::File::open(&source).unwrap(), &mut output, &|| {
                fs::write(&source, vec![b'b'; 2 * 65536]).unwrap();
                false
            });
        assert!(result.is_err());
    }
}

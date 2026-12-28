use super::*;
use sheep_engine::{
    ExportFormat, ExportRequest, ExportSelection, ImportRequest, ImportSource, InstalledInstance,
    PackwizReview,
};

fn archive_request(path: &Path, name: &str) -> ImportRequest {
    ImportRequest::archive(
        path.to_owned(),
        CreationSettings {
            name: name.to_owned(),
            ..Default::default()
        },
    )
}

fn created(outcome: CreationOutcome) -> InstalledInstance {
    let CreationOutcome::Created(instance) = outcome else {
        panic!("Expected a new instance.");
    };
    instance
}

fn zip_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for &(name, data) in entries {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn with_archive_backend(check: impl FnOnce(&Backend, &Path, &Path)) {
    let fixture = tempfile::Builder::new()
        .prefix("sheep-archive-")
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
    std::fs::write(
        root.join("data/sheeplauncher.cfg"),
        "DownloadGameFilesDuringInstanceCreation=false\n",
    )
    .unwrap();
    let (backend, _events) = fixture_backend(&root);
    let path = root.join("pack.zip");
    let instances = root.join("data/instances");
    check(&backend, &path, &instances);
    backend.shutdown();
}

#[test]
fn archive_consent_is_bound_to_one_local_snapshot() {
    with_archive_backend(|backend, path, instances| {
        let config = br#"InstanceType=OneSix
OverrideCommands=true
PreLaunchCommand="$INST_JAVA" -jar packwiz-installer-bootstrap.jar https://packs.example.org/pack.toml
"#;
        let profile =
            br#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"}]}"#;
        let pack = |contents: &[u8]| {
            zip_entries(&[
                ("wrapper/instance.cfg", config),
                ("wrapper/mmc-pack.json", profile),
                (
                    "wrapper/.minecraft/packwiz-installer-bootstrap.jar",
                    contents,
                ),
            ])
        };
        let bootstrap = zip_entries(&[("fixture", b"original")]);
        let original = pack(&bootstrap);
        fs::write(path, &original).unwrap();
        let mut args = archive_request(path, "Consent");
        args.operation_id = Some("import-1".into());
        let ImportSource::Archive {
            allow_bundled_mods, ..
        } = &mut args.source
        else {
            unreachable!()
        };
        *allow_bundled_mods = Some(false);
        let import = |params: &ImportRequest| {
            complete(backend.run(Backend::instances_import, params.clone()))
        };
        let prompt = import(&args).unwrap_err();
        let parts: Vec<_> = prompt.splitn(4, ':').collect();
        assert_eq!(parts[0], "PACKWIZ_CONFIRMATION_REQUIRED");
        assert_eq!(parts[1].len(), 64);
        assert_eq!(&parts[2..], ["https", "packs.example.org"]);
        assert!(!instances.join("Consent").exists());
        assert!(backend.import_progress("import-1").is_none());
        assert!(!backend.cancel_import("import-1"));
        let reviewed = |remote, bundled, trust| {
            let mut request = args.clone();
            let ImportSource::Archive {
                remote: source,
                allow_bundled_mods,
                packwiz,
                ..
            } = &mut request.source
            else {
                unreachable!()
            };
            *source = remote;
            *allow_bundled_mods = Some(bundled);
            *packwiz = Some(PackwizReview {
                digest: parts[1].to_owned(),
                trust,
            });
            request
        };
        assert!(import(&reviewed(true, false, true)).is_err());
        assert!(import(&reviewed(false, true, true)).is_err());
        let args = reviewed(false, false, true);
        fs::write(path, pack(&zip_entries(&[("fixture", b"changed")]))).unwrap();
        assert!(import(&args).is_err());
        assert!(!instances.join("Consent").exists());
        fs::write(path, original).unwrap();
        let result = created(import(&args).unwrap());
        let imported = instances.join(&result.id);
        let settings = fs::read_to_string(imported.join("instance.cfg")).unwrap();
        assert!(settings.contains("OverrideCommands=true"));
        assert!(settings.contains("https://packs.example.org/pack.toml"));
        assert_eq!(
            fs::read(imported.join("minecraft/packwiz-installer-bootstrap.jar")).unwrap(),
            bootstrap
        );
        let mut args = reviewed(false, false, false);
        args.settings.name = "WithoutSetup".into();
        let result = created(import(&args).unwrap());
        let skipped = instances.join(&result.id);
        assert!(
            !skipped
                .join("minecraft/packwiz-installer-bootstrap.jar")
                .exists()
        );
        assert!(
            !fs::read_to_string(skipped.join("instance.cfg"))
                .unwrap()
                .contains("pack.toml")
        );
    });
}

#[test]
fn reject_conflicting_archive_before_processing() {
    with_archive_backend(|backend, path, instances| {
        fs::write(
            path,
            zip_entries(&[
                ("bin/version.json", b"{}"),
                ("manifest.json", br#"{"manifestType":"minecraftModpack"}"#),
            ]),
        )
        .unwrap();
        let params = archive_request(path, "Mixed");
        let error = complete(backend.run(Backend::instances_import, params)).unwrap_err();
        assert!(error.contains("conflicting"));
        assert!(!instances.join("Mixed").exists());
    });
}

#[test]
fn archive_cancel_only_affects_the_active_operation() {
    with_archive_backend(|backend, path, instances| {
        let names: Vec<String> = (0..5000)
            .map(|id| format!("minecraft/config/{id}"))
            .collect();
        let mut entries: Vec<_> = names
            .iter()
            .map(|name| (name.as_str(), b"test".as_slice()))
            .collect();
        entries.push(("instance.cfg", b"InstanceType=OneSix"));
        entries.push((
            "mmc-pack.json",
            br#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"}]}"#,
        ));
        fs::write(path, zip_entries(&entries)).unwrap();
        let pending = backend
            .queue(
                Backend::instances_import,
                ImportRequest {
                    operation_id: Some("active".into()),
                    ..archive_request(path, "Cancelled")
                },
            )
            .unwrap();
        assert!(!backend.cancel_import("earlier"));
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let status = backend.import_progress("active");
            assert!(Instant::now() < deadline && pending.is_empty());
            if let Some(status) = status
                && status.percent > 0
            {
                assert!(status.can_cancel);
                assert!(status.percent <= 100);
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(backend.cancel_import("active"));
        assert!(matches!(
            complete(pending.recv()).unwrap().unwrap(),
            CreationOutcome::Cancelled
        ));
        assert!(backend.import_progress("active").is_none());
        assert!(!instances.join("Cancelled").exists());
        let staging = instances.join(".tmp");
        assert!(!staging.exists() || fs::read_dir(staging).unwrap().next().is_none());
    });
}

#[test]
fn remote_archives_cannot_bypass_local_consent() {
    with_archive_backend(|backend, path, instances| {
        let denial = |remote: bool, approved: bool, error: &str| {
            let mut args = archive_request(path, "Synthetic");
            let ImportSource::Archive {
                remote: source,
                allow_bundled_mods,
                ..
            } = &mut args.source
            else {
                unreachable!()
            };
            *source = remote;
            *allow_bundled_mods = approved.then_some(true);
            let result = complete(backend.run(Backend::instances_import, args)).unwrap_err();
            assert!(result.contains(error), "{result}");
        };
        let manifest = json!({"manifestType":"minecraftModpack","manifestVersion":1,"minecraft":{"version":"1.20.1","modLoaders":[]},"files":[]});
        fs::write(
            path,
            zip_entries(&[("manifest.json", &serde_json::to_vec(&manifest).unwrap())]),
        )
        .unwrap();
        denial(true, false, "only be imported from local archive files");
        let mut index = json!({"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"Wool Local","files":[],"dependencies":{"minecraft":"1.21.1"}});
        let pack = |index: &Value| {
            fs::write(
                path,
                zip_entries(&[
                    ("modrinth.index.json", &serde_json::to_vec(index).unwrap()),
                    ("overrides/mods/fixture.jar", b"synthetic"),
                ]),
            )
            .unwrap()
        };
        pack(&index);
        denial(true, false, "bundled mods or downloads");
        denial(true, true, "locally selected archive");
        index["files"] = json!([{"path":"mods/example.jar","hashes":{"sha512":"0".repeat(128)},"downloads":["https://example.invalid/fixture.jar"]}]);
        pack(&index);
        denial(false, false, "downloads outside Modrinth");
        denial(false, true, "downloads outside Modrinth");
        index["files"][0]["downloads"] = json!([
            "https://cdn.modrinth.com/fixture.jar",
            "https://example.invalid/fixture.jar"
        ]);
        pack(&index);
        denial(false, true, "downloads outside Modrinth");
        assert!(backend.packs_prompt(()).unwrap().is_none());
        assert!(complete(backend.instances()).unwrap().instances.is_empty());
        for entry in fs::read_dir(instances).unwrap() {
            let entry = entry.unwrap();
            assert_eq!(entry.file_name(), ".tmp");
            assert!(entry.file_type().unwrap().is_dir());
            assert_eq!(fs::read_dir(entry.path()).unwrap().count(), 0);
        }
    });
}

#[test]
fn stock_quilt_mappings_round_trip_in_an_instance_zip() {
    with_archive_backend(|engine, path, instances| {
        let mappings = json!({"uid":"org.quiltmc.hashed","version":"1.20.1","dependencyOnly":true});
        let pack = json!({"formatVersion":1,"components":[
            {"uid":"net.minecraft","version":"1.20.1","important":true},
            mappings,
            {"uid":"org.quiltmc.quilt-loader","version":"0.26.0"}
        ]});
        fs::write(
            path,
            zip_entries(&[
                ("instance.cfg", b"InstanceType=OneSix\nname=Original\n"),
                ("mmc-pack.json", &serde_json::to_vec(&pack).unwrap()),
                ("minecraft/config/fixture", b"example"),
            ]),
        )
        .unwrap();
        let import = |file: &Path, name: &str| {
            created(request(
                engine,
                Backend::instances_import,
                archive_request(file, name),
            ))
        };
        let original = import(path, "Original");
        let export = path.with_file_name("Quilt.zip");
        complete(engine.run(
            Backend::instances_export,
            ExportRequest {
                instance_id: original.id,
                path: export.clone(),
                format: ExportFormat::Instance,
                selection: None,
            },
        ))
        .unwrap();
        let copy = import(&export, "Copy");
        let stored = instances.join(copy.id).join("mmc-pack.json");
        let restored: Value = serde_json::from_slice(&fs::read(stored).unwrap()).unwrap();
        assert_eq!(restored["components"][1], mappings);
    });
}

#[test]
fn local_archive_selection_and_reimport_preserve_references_and_trust() {
    use std::io::Read;
    with_archive_backend(|engine, path, instances| {
        let root = path.parent().unwrap();
        let refs = json!([{"projectID":42,"fileID":123,"required":true}]);
        let manifest = json!({"manifestType":"minecraftModpack","manifestVersion":1,"files":refs,
            "overrides":"payload","name":"Test","version":"1","author":"Test",
            "minecraft":{"version":"1.20.1","modLoaders":[{"id":"fabric-0.16.0","primary":true}]}});
        let import = |params| complete(engine.run(Backend::instances_import, params));
        let export = |params| complete(engine.run(Backend::instances_export, params));
        for kind in ["invalid-id", "ambiguous", "traversal", "loader"] {
            let mut payload = manifest.clone();
            match kind {
                "invalid-id" => payload["files"][0]["projectID"] = json!(-1),
                "loader" => payload["minecraft"]["modLoaders"][0]["id"] = json!("forge-latest"),
                _ => {}
            }
            let data = serde_json::to_vec(&payload).unwrap();
            let mut entries = vec![("manifest.json", data.as_slice())];
            match kind {
                "ambiguous" => entries.push(("modrinth.index.json", b"{}")),
                "traversal" => entries.push(("payload/../escape", b"invalid")),
                _ => {}
            }
            fs::write(path, zip_entries(&entries)).unwrap();
            assert!(import(archive_request(path, kind)).is_err(), "{kind}");
            assert!(!instances.join(kind).exists());
        }
        fs::write(
            path,
            zip_entries(&[
                ("manifest.json", &serde_json::to_vec(&manifest).unwrap()),
                ("payload/config/a.txt", b"included"),
                ("payload/config/b.txt", b"excluded"),
                ("payload/config/.env", b"private"),
                ("payload/mods/fixture.jar", b"synthetic bundled mod"),
            ]),
        )
        .unwrap();
        let original = created(import(archive_request(path, "Imported")).unwrap());
        assert!(
            original
                .warning
                .as_deref()
                .unwrap()
                .contains("curseforge-files.json")
        );
        let instance_id = original.id;
        let preview =
            complete(engine.run(Backend::instances_export_preview, instance_id.clone())).unwrap();
        let mut files = preview.files;
        files.sort_unstable();
        assert_eq!(files, ["config/a.txt", "config/b.txt", "mods/fixture.jar"]);
        let missing = instances.join(&instance_id).join("minecraft/config/b.txt");
        fs::remove_file(&missing).unwrap();
        let stale = root.join("stale.zip");
        let error = export(ExportRequest {
            instance_id: instance_id.clone(),
            path: stale.clone(),
            format: ExportFormat::Instance,
            selection: Some(ExportSelection {
                files: ["config/a.txt".into(), "config/b.txt".into()].into(),
                include_directories: false,
            }),
        })
        .unwrap_err();
        assert!(error.contains("selected files are no longer available"));
        assert!(!stale.exists());
        assert!(!fs::read_dir(root).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".sheep-export-")
        }));
        fs::write(missing, b"excluded").unwrap();
        for (format, filename) in [
            ("instance", "instance.zip"),
            ("curseforge", "curse.zip"),
            ("modrinth", "pack.mrpack"),
        ] {
            let target = root.join(filename);
            let mut selected = vec!["config/a.txt"];
            if format == "modrinth" {
                selected.push("mods/fixture.jar");
            }
            let params = ExportRequest {
                instance_id: instance_id.clone(),
                path: target.clone(),
                format: match format {
                    "modrinth" => ExportFormat::Modrinth {
                        name: String::new(),
                        version: "1.2".into(),
                        summary: String::new(),
                    },
                    "curseforge" => ExportFormat::CurseForge {
                        name: String::new(),
                        version: "1.2".into(),
                        author: String::new(),
                        references: true,
                    },
                    _ => ExportFormat::Instance,
                },
                selection: Some(ExportSelection {
                    files: selected.into_iter().map(String::from).collect(),
                    include_directories: false,
                }),
            };
            export(params.clone()).unwrap();
            assert!(export(params).is_err());
            let mut zip = zip::ZipArchive::new(fs::File::open(&target).unwrap()).unwrap();
            let mut read = |entry: &str| {
                let mut bytes = Vec::new();
                zip.by_name(entry).ok()?.read_to_end(&mut bytes).unwrap();
                Some(bytes)
            };
            let prefix = if format == "instance" {
                "minecraft"
            } else {
                "overrides"
            };
            assert_eq!(
                read(&format!("{prefix}/config/a.txt")).unwrap(),
                b"included"
            );
            assert!(read(&format!("{prefix}/config/b.txt")).is_none());
            assert!(read(&format!("{prefix}/config/.env")).is_none());
            if format == "curseforge" {
                let index: Value = serde_json::from_slice(&read("manifest.json").unwrap()).unwrap();
                assert_eq!(index["files"], refs);
                assert_eq!(index["minecraft"], manifest["minecraft"]);
            }
            if format != "modrinth" {
                let mut args = archive_request(&target, &format!("Imported {format}"));
                let ImportSource::Archive { remote, .. } = &mut args.source else {
                    unreachable!()
                };
                *remote = format == "instance";
                import(args).unwrap();
                continue;
            }
            let index: Value =
                serde_json::from_slice(&read("modrinth.index.json").unwrap()).unwrap();
            assert_eq!(
                index["dependencies"],
                json!({"minecraft":"1.20.1","fabric-loader":"0.16.0"})
            );
            assert_eq!(
                read("overrides/mods/fixture.jar").unwrap(),
                b"synthetic bundled mod"
            );
            let renamed = root.join("renamed.zip");
            fs::rename(target, &renamed).unwrap();
            let identities = || {
                complete(engine.instances())
                    .unwrap()
                    .instances
                    .into_iter()
                    .map(|row| row.id)
                    .collect::<std::collections::BTreeSet<_>>()
            };
            let before = identities();
            let unconfirmed = archive_request(&renamed, "Unconfirmed");
            assert!(
                import(unconfirmed)
                    .unwrap_err()
                    .contains("bundled mods or downloads")
            );
            let bundled = |name, approved| {
                let mut args = archive_request(&renamed, name);
                let ImportSource::Archive {
                    allow_bundled_mods, ..
                } = &mut args.source
                else {
                    unreachable!()
                };
                *allow_bundled_mods = Some(approved);
                args
            };
            assert_eq!(
                import(bundled("Declined", false)).unwrap_err(),
                "BUNDLED_MODS_CONFIRMATION_REQUIRED"
            );
            assert_eq!(identities(), before);
            let confirmed = created(import(bundled("Confirmed", true)).unwrap());
            assert_eq!(
                fs::read(
                    instances
                        .join(confirmed.id)
                        .join("minecraft/mods/fixture.jar")
                )
                .unwrap(),
                b"synthetic bundled mod"
            );
        }
    });
}

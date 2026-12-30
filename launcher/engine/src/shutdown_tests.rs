use super::*;
use std::{thread, time::Instant};

pub(crate) fn paused(operation: &str) -> (tempfile::TempDir, Engine) {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().canonicalize().unwrap();
    let guest = home.join("SheepQA");
    fs::create_dir_all(
        guest
            .join("runtime")
            .join(format!(".hold-{operation}-{}", std::process::id())),
    )
    .unwrap();
    fs::write(guest.join(".guest-only"), []).unwrap();
    let (engine, _) = Engine::open(guest.join("sheep"), home).unwrap();
    (root, engine)
}

fn pending(root: &Path, prefix: &str) -> bool {
    fs::read_dir(root)
        .unwrap()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
}

fn quit_when(engine: &Engine, ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    let staged = ready();
    let workers = *engine.staging.workers.lock().unwrap();
    engine.shutdown();
    assert!(staged);
    assert_eq!(workers, 1);
    assert_eq!(*engine.staging.workers.lock().unwrap(), 0);
}

#[test]
fn shutdown_cleans_export_before_release() {
    let (_temp, engine) = paused("stage-instance-export");
    let source = engine.data.join("instances/Seed");
    fs::create_dir_all(source.join("minecraft/mods")).unwrap();
    fs::write(
        source.join("instance.cfg"),
        "name=Seed\nInstanceType=OneSix\n",
    )
    .unwrap();
    fs::write(
        source.join("mmc-pack.json"),
        br#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"}]}"#,
    )
    .unwrap();
    let original = source.join("minecraft/mods/test.jar");
    fs::write(&original, b"test").unwrap();
    let target = engine.data.join("export.zip");
    let request = ExportRequest {
        instance_id: "Seed".into(),
        path: target.clone(),
        format: ExportFormat::Instance,
        selection: None,
    };
    let worker = engine.clone();
    let task = thread::spawn(move || worker.instances_export(request));
    quit_when(&engine, || pending(&engine.data, ".sheep-export-"));
    assert!(!target.exists() && !pending(&engine.data, ".sheep-export-"));
    assert!(engine.lock_instance("Seed").is_ok());
    assert_eq!(task.join().unwrap().unwrap_err(), "Aborted");
    assert_eq!(fs::read(original).unwrap(), b"test");
}

#[test]
fn shutdown_finishes_local_skin_rename_and_index_together() {
    let (_temp, engine) = paused("stage-skin-rename");
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(64, 64)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let source = engine.data.join("test_slim.png");
    fs::write(&source, png.get_ref()).unwrap();
    let item = engine.skins_import(source).unwrap();
    let library = engine.data.join("skins");
    let rename = SkinRename {
        selection: SkinSelection {
            filename: item.filename,
            png: item.png,
        },
        name: "Renamed".into(),
    };
    let worker = engine.clone();
    let task = thread::spawn(move || worker.skins_rename(rename));
    quit_when(&engine, || {
        !library.join("test_slim.png").exists() && pending(&library, ".sheep-skin-")
    });
    assert!(!pending(&library, ".sheep-skin-"));
    assert_eq!(
        &fs::read(library.join("Renamed.png")).unwrap(),
        png.get_ref()
    );
    let (reopened, _) = Engine::open(engine.data.clone(), engine.home.clone()).unwrap();
    let page = reopened.skins_list(String::new()).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].model, SkinModel::Slim);
    assert_eq!(page.items[0], task.join().unwrap().unwrap());
}

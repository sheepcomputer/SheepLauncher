use super::Config;
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::Bool,
};
use objc2_foundation::{
    NSData, NSURL, NSURLBookmarkCreationOptions as Creation,
    NSURLBookmarkResolutionOptions as Resolution,
};
use std::{
    collections::BTreeMap,
    fmt::Write,
    path::{Component, Path},
    sync::Mutex,
};

const FOLDERS: [&str; 6] = [
    "TemplateDir",
    "IconsDir",
    "SkinsDir",
    "CentralModsDir",
    "JavaDir",
    "DownloadsDir",
];

struct Access(Retained<NSURL>);

impl Access {
    fn start(url: &Retained<NSURL>) -> Option<Self> {
        unsafe { url.startAccessingSecurityScopedResource() }.then(|| Self(url.clone()))
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        unsafe { self.0.stopAccessingSecurityScopedResource() };
    }
}

#[derive(Default)]
pub(crate) struct Bookmarks(Mutex<BTreeMap<&'static str, Access>>);

#[derive(Default)]
pub(crate) struct Changes(BTreeMap<&'static str, Option<Access>>);

fn external(data: &Path, home: &Path, key: &str, path: &Path) -> bool {
    if !path.is_absolute()
        || path.parent().is_none()
        || path.starts_with(data)
        || path.components().any(|part| part == Component::ParentDir)
        || (key == "DownloadsDir" && path == home.join("Downloads"))
    {
        return false;
    }
    if let Ok(resolved) = path.canonicalize() {
        return !resolved.starts_with(data)
            && (key != "DownloadsDir"
                || home.join("Downloads").canonicalize().ok().as_ref() != Some(&resolved));
    }
    path.ancestors()
        .skip(1)
        .find_map(|parent| parent.canonicalize().ok())
        .is_some_and(|resolved| !resolved.starts_with(data))
}

fn decode(raw: &str) -> Option<Vec<u8>> {
    let raw = raw.trim();
    if !raw.starts_with("@ByteArray(") && !raw.starts_with("\"@ByteArray(") {
        return None;
    }
    super::qsettings::payload(&super::decode(raw, true), "@ByteArray(")
}

fn encode(bytes: &[u8]) -> String {
    let mut value = String::from("@ByteArray(");
    for byte in bytes {
        write!(value, "\\x{byte:02x}").unwrap();
    }
    value.push(')');
    value
}

fn create(url: &NSURL) -> Option<Retained<NSData>> {
    [
        Creation::WithSecurityScope,
        Creation::WithoutImplicitSecurityScope,
    ]
    .into_iter()
    .find_map(|options| {
        url.bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            options, None, None,
        )
        .ok()
        .filter(|data| !data.is_empty())
    })
}

fn resolve(bytes: &NSData) -> Option<(Retained<NSURL>, bool)> {
    let options = Resolution::WithoutUI
        | Resolution::WithoutMounting
        | Resolution::WithoutImplicitStartAccessing;
    for scope in [Resolution::WithSecurityScope, Resolution::empty()] {
        let mut stale = Bool::NO;
        let url = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                bytes,
                options | scope,
                None,
                &mut stale,
            )
        };
        if let Ok(url) = url
            && url.isFileURL()
        {
            return Some((url, stale.as_bool()));
        }
    }
    None
}

impl Changes {
    pub(crate) fn prepare(
        &mut self,
        data: &Path,
        home: &Path,
        key: &str,
        value: &str,
        config: &mut Config,
    ) {
        let Some(key) = FOLDERS.into_iter().find(|folder| *folder == key) else {
            return;
        };
        let path = Path::new(value);
        let access = autoreleasepool(|_| {
            if !external(data, home, key, path) || !path.is_dir() {
                return None;
            }
            let url = NSURL::from_directory_path(path)?;
            let bytes = create(&url)?;
            let (resolved, _) = resolve(&bytes)?;
            if resolved.to_file_path()?.canonicalize().ok()? != path.canonicalize().ok()? {
                return None;
            }
            config.insert(format!("{key}Bookmark"), encode(&bytes.to_vec()));
            Access::start(&resolved)
        });
        self.0.insert(key, access);
    }
}

impl Bookmarks {
    pub(crate) fn apply(&self, changes: Changes) {
        let mut active = self.0.lock().unwrap();
        for (key, access) in changes.0 {
            if let Some(access) = access {
                active.insert(key, access);
            } else {
                active.remove(key);
            }
        }
    }

    pub(crate) fn add_missing(
        &self,
        data: &Path,
        home: &Path,
        original: &Config,
    ) -> Result<(), String> {
        let mut changes = Changes::default();
        let mut updated = None;
        for key in FOLDERS {
            if key != "DownloadsDir"
                && let Some(folder) = original.get(key)
                && Path::new(folder).is_absolute()
                && original.get(&format!("{key}Bookmark")).is_none_or(|raw| {
                    matches!(
                        raw.as_str(),
                        "" | "\"\"" | "@ByteArray()" | "\"@ByteArray()\""
                    )
                })
            {
                changes.prepare(
                    data,
                    home,
                    key,
                    folder,
                    updated.get_or_insert_with(|| original.clone()),
                );
            }
        }
        if let Some(settings) = updated
            && &settings != original
        {
            crate::settings::save_settings(&data.join("sheeplauncher.cfg"), original, &settings)?;
            self.apply(changes);
        }
        Ok(())
    }

    pub(crate) fn restore(&self, data: &Path, home: &Path, config: &mut Config, writable: bool) {
        let mut changes = Changes::default();
        for key in FOLDERS {
            let bookmark = format!("{key}Bookmark");
            let access = autoreleasepool(|_| {
                let old = config.get(key)?;
                let raw = config.get(&bookmark)?;
                if !external(data, home, key, Path::new(old)) {
                    return None;
                }
                let bytes = decode(raw)?;
                let (url, stale) = resolve(&NSData::with_bytes(&bytes))?;
                let path = url.to_file_path()?;
                if !external(data, home, key, &path) {
                    return None;
                }
                let access = Access::start(&url);
                if !path.is_dir() || (access.is_some() && !external(data, home, key, &path)) {
                    return None;
                }
                let moved = path != Path::new(old);
                if writable && (moved || stale) {
                    let new = path.components().collect::<std::path::PathBuf>();
                    let new = new.to_str()?.to_owned();
                    let bytes = create(&url)?;
                    if moved && key == "JavaDir" {
                        let old = old.clone();
                        crate::runtime::hashes::rename_folder(config, &old, &new).ok()?;
                    }
                    if moved {
                        config.insert(key.into(), new);
                    }
                    config.insert(bookmark, encode(&bytes.to_vec()));
                }
                access
            });
            changes.0.insert(key, access);
        }
        self.apply(changes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, write_config};
    use std::{fs, path::PathBuf};

    fn fixture() -> (tempfile::TempDir, Engine) {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        (temp, engine)
    }

    fn reopen(engine: Engine) -> Engine {
        let (data, home) = (engine.data.clone(), engine.home.clone());
        drop(engine);
        Engine::open(data, home).unwrap().0
    }

    #[test]
    fn binary_bookmarks_round_trip_without_losing_qt_escapes() {
        let bytes: Vec<u8> = (0..=255).collect();
        let encoded = encode(&bytes);
        assert!(decode(&encoded).unwrap() == bytes);
        let quoted = r#""@ByteArray(\0\xff\x9a\x62,;=\\\")""#;
        assert!(decode(quoted).unwrap() == [0, 255, 154, 98, b',', b';', b'=', b'\\', b'"']);
        assert!(decode("@@ByteArray(literal)").is_none());
        assert!(decode("@ByteArray(incomplete").is_none());
    }

    #[test]
    fn external_folder_bookmarks_follow_renames_and_preserve_java_hashes() {
        let (_temp, engine) = fixture();
        let old = engine.home.join("old folder");
        let new = engine.home.join("renamed folder");
        fs::create_dir(&old).unwrap();
        let old = old.to_str().unwrap();
        let changes = FOLDERS
            .into_iter()
            .map(|key| (key.into(), old.into()))
            .collect();
        engine.settings_update(changes).unwrap();
        let cfg = engine.data.join("sheeplauncher.cfg");
        let mut saved = engine.global().unwrap();
        let hashes = r#"{"runtime":"fixture"}"#;
        saved.insert("AutomaticJavaHashes".into(), hashes.into());
        saved.insert(
            "AutomaticJavaHashFolders".into(),
            serde_json::json!({"active":old,"other":{"java":"original"}}).to_string(),
        );
        write_config(&cfg, &saved).unwrap();
        fs::rename(old, &new).unwrap();
        let engine = reopen(engine);
        let moved = engine.global().unwrap();
        for key in FOLDERS {
            assert!(Path::new(&moved[key]) == new);
            let bookmark = format!("{key}Bookmark");
            assert!(moved[&bookmark] != saved[&bookmark]);
            let bytes = decode(&moved[&bookmark]).unwrap();
            let (url, _) = resolve(&NSData::with_bytes(&bytes)).unwrap();
            assert!(url.to_file_path().unwrap() == new);
        }
        let history: serde_json::Value =
            serde_json::from_str(&moved["AutomaticJavaHashFolders"]).unwrap();
        assert_eq!(history["active"], new.to_str().unwrap());
        assert_eq!(history["other"]["java"], "original");
        assert_eq!(moved["AutomaticJavaHashes"], hashes);
        let before = fs::read(&cfg).unwrap();
        let engine = reopen(engine);
        assert!(engine.global().unwrap() == moved);
        assert!(fs::read(&cfg).unwrap() == before);
    }

    #[test]
    fn optional_bookmark_updates_do_not_block_a_full_configuration() {
        let (_temp, engine) = fixture();
        let folder = engine.home.join("Template");
        fs::create_dir(&folder).unwrap();
        let file = engine.data.join("sheeplauncher.cfg");
        let mut settings = format!(
            "[General]\nConfigVersion=1.3\nTemplateDir={}\nPadding=",
            folder.display()
        );
        settings.extend(std::iter::repeat_n(
            'x',
            super::super::CONFIG_LIMIT - settings.len() - 1,
        ));
        settings.push('\n');
        fs::write(&file, &settings).unwrap();
        let engine = reopen(engine);
        assert!(fs::read(&file).unwrap() == settings.as_bytes());
        assert_eq!(engine.roots().unwrap(), [engine.data.join("instances")]);
    }

    #[test]
    fn upgrades_add_missing_bookmarks_only_to_writable_settings_for_existing_folders() {
        use std::os::unix::fs::PermissionsExt;
        let (_temp, engine) = fixture();
        let dir = engine.home.join("Wool");
        fs::create_dir(&dir).unwrap();
        let moved = engine.home.join("Moved");
        let cfg = engine.data.join("sheeplauncher.cfg");
        let path = dir.to_str().unwrap();
        let original = Config::from([
            ("TemplateDir".into(), path.into()),
            ("JavaDir".into(), path.into()),
            ("JavaDirBookmark".into(), "@ByteArray()".into()),
            ("CentralModsDir".into(), path.into()),
            ("CentralModsDirBookmark".into(), String::new()),
            ("DownloadsDir".into(), path.into()),
            ("SkinsDir".into(), moved.to_str().unwrap().into()),
            ("IconsDir".into(), "icons".into()),
        ]);
        write_config(&cfg, &original).unwrap();
        let saved = fs::read(&cfg).unwrap();
        fs::set_permissions(&cfg, fs::Permissions::from_mode(0o400)).unwrap();
        let engine = reopen(engine);
        assert!(fs::read(&cfg).unwrap() == saved);
        assert!(cfg.metadata().unwrap().permissions().readonly());
        fs::set_permissions(&cfg, fs::Permissions::from_mode(0o600)).unwrap();
        let engine = reopen(engine);
        let generated = engine.global().unwrap();
        for key in ["TemplateDir", "JavaDir", "CentralModsDir"] {
            let raw = generated.get(&format!("{key}Bookmark")).unwrap();
            assert!(!decode(raw).unwrap().is_empty());
        }
        for key in ["DownloadsDir", "SkinsDir", "IconsDir"] {
            assert!(!generated.contains_key(&format!("{key}Bookmark")));
        }
        fs::rename(&dir, &moved).unwrap();
        let engine = reopen(engine);
        let after = engine.global().unwrap();
        for key in ["TemplateDir", "JavaDir", "CentralModsDir"] {
            assert!(Path::new(&after[key]) == moved);
        }
        assert!(Path::new(&after["DownloadsDir"]) == dir);
        assert!(after.contains_key("SkinsDirBookmark"));
    }

    #[test]
    fn invalid_or_unavailable_bookmarks_keep_the_saved_path_and_bytes() {
        let (_temp, engine) = fixture();
        let folder = engine.home.join("folder");
        fs::create_dir(&folder).unwrap();
        let path = folder.to_str().unwrap();
        let cfg = engine.data.join("sheeplauncher.cfg");
        let mut saved = Config::from([
            ("IconsDir".into(), path.into()),
            (
                "IconsDirBookmark".into(),
                r#""@ByteArray(\0\xff,;=)""#.into(),
            ),
            ("SkinsDir".into(), path.into()),
            ("SkinsDirBookmark".into(), "@@ByteArray(literal)".into()),
            ("DownloadsDir".into(), path.into()),
        ]);
        let missing = engine.home.join("missing");
        fs::create_dir(&missing).unwrap();
        let url = NSURL::from_directory_path(&missing).unwrap();
        let bytes = create(&url).unwrap();
        saved.insert("TemplateDir".into(), missing.to_str().unwrap().into());
        saved.insert("TemplateDirBookmark".into(), encode(&bytes.to_vec()));
        fs::remove_dir(missing).unwrap();
        write_config(&cfg, &saved).unwrap();
        let before = fs::read(&cfg).unwrap();
        let engine = reopen(engine);
        assert!(fs::read(&cfg).unwrap() == before);
        assert!(engine.global().unwrap()["IconsDir"] == path);
        engine
            .settings_update(Config::from([("IconsDir".into(), path.into())]))
            .unwrap();
        assert!(fs::read(&cfg).unwrap() == before);
    }

    #[test]
    fn changed_paths_replace_bookmarks_only_for_existing_external_folders() {
        let (_temp, engine) = fixture();
        let folder = engine.home.join("folder");
        let alternate = engine.home.join("alternate");
        fs::create_dir(&folder).unwrap();
        fs::create_dir(&alternate).unwrap();
        let update = |path: &Path| {
            engine
                .settings_update(Config::from([(
                    "DownloadsDir".into(),
                    path.to_str().unwrap().into(),
                )]))
                .unwrap();
            engine.global().unwrap().remove("DownloadsDirBookmark")
        };
        let original = update(&folder).unwrap();
        let replacement = update(&alternate).unwrap();
        assert!(original != replacement);
        assert!(update(&alternate).unwrap() == replacement);
        let internal = engine.data.join("instances");
        let alias = engine.home.join("alias");
        std::os::unix::fs::symlink(&internal, &alias).unwrap();
        let default = engine.home.join("Downloads");
        fs::create_dir(&default).unwrap();
        let default_alias = engine.home.join("downloads-alias");
        std::os::unix::fs::symlink(&default, &default_alias).unwrap();
        let file = engine.home.join("file");
        fs::write(&file, "").unwrap();
        for path in [
            internal,
            alias,
            default,
            default_alias,
            file,
            engine.home.join("missing"),
            PathBuf::from("relative"),
        ] {
            assert!(update(&folder).is_some());
            assert!(update(&path).is_none());
        }
    }

    #[test]
    fn rejected_edits_and_moves_into_data_preserve_the_original_bookmark() {
        let (_temp, engine) = fixture();
        let external = engine.home.join("folder");
        let alternate = engine.home.join("alternate");
        fs::create_dir(&external).unwrap();
        fs::create_dir(&alternate).unwrap();
        engine
            .settings_update(Config::from([(
                "IconsDir".into(),
                external.to_str().unwrap().into(),
            )]))
            .unwrap();
        let cfg = engine.data.join("sheeplauncher.cfg");
        let before = fs::read(&cfg).unwrap();
        let changes = Config::from([
            ("IconsDir".into(), alternate.to_str().unwrap().into()),
            ("MaxMemAlloc".into(), "invalid".into()),
        ]);
        assert!(engine.settings_update(changes).is_err());
        assert!(fs::read(&cfg).unwrap() == before);
        fs::rename(&external, engine.data.join("internal")).unwrap();
        let engine = reopen(engine);
        assert!(Path::new(&engine.global().unwrap()["IconsDir"]) == external);
        assert!(fs::read(&cfg).unwrap() == before);
    }

    #[test]
    fn startup_ignores_internal_paths_and_instance_bookmarks() {
        let (_temp, engine) = fixture();
        let external = engine.home.join("folder");
        fs::create_dir(&external).unwrap();
        let url = NSURL::from_directory_path(&external).unwrap();
        let raw = encode(&create(&url).unwrap().to_vec());
        let internal = engine.data.join("icons");
        fs::create_dir(&internal).unwrap();
        let cfg = engine.data.join("sheeplauncher.cfg");
        let values = Config::from([
            ("IconsDir".into(), internal.to_str().unwrap().into()),
            ("IconsDirBookmark".into(), raw.clone()),
            ("SkinsDir".into(), "skins".into()),
            ("SkinsDirBookmark".into(), raw.clone()),
            ("InstanceDir".into(), "instances".into()),
            ("InstanceDirBookmark".into(), raw),
        ]);
        write_config(&cfg, &values).unwrap();
        let before = fs::read(&cfg).unwrap();
        let engine = reopen(engine);
        assert!(engine.roots().unwrap() == [engine.data.join("instances")]);
        assert!(fs::read(&cfg).unwrap() == before);
    }

    #[test]
    fn java_history_collision_keeps_both_records() {
        let (_temp, engine) = fixture();
        let old = engine.home.join("old");
        let new = engine.home.join("new");
        fs::create_dir(&old).unwrap();
        let old = old.to_str().unwrap();
        engine
            .settings_update(Config::from([("JavaDir".into(), old.into())]))
            .unwrap();
        let cfg = engine.data.join("sheeplauncher.cfg");
        let mut saved = engine.global().unwrap();
        saved.insert("AutomaticJavaHashes".into(), "active hashes".into());
        saved.insert(
            "AutomaticJavaHashFolders".into(),
            serde_json::json!({"active":old,"other":{(new.to_str().unwrap()):"other hashes"}})
                .to_string(),
        );
        write_config(&cfg, &saved).unwrap();
        let before = fs::read(&cfg).unwrap();
        fs::rename(old, &new).unwrap();
        let engine = reopen(engine);
        assert!(engine.global().unwrap()["JavaDir"] == old);
        assert!(fs::read(&cfg).unwrap() == before);
    }
}

use super::*;
use crate::library::rename_exclusive;
use crate::platform_fs::Snapshot;
use revision::Stamp;
use std::{
    fs::File,
    io::{self, Seek},
};
use tempfile::NamedTempFile;
use url::Url;
use uuid::Uuid;

pub(super) const MAX_JAR: u64 = 512 * 1024 * 1024;
const RESERVED: &str = "Choose an identifier that is not reserved for a built-in component.";
const DUPLICATE: &str =
    "The component identifier already exists or its patch directory is unavailable.";
const INVALID_PATCH: &str = "The component JSON is invalid or uses unsupported file paths or URLs.";

struct Addition {
    path: PathBuf,
    file: File,
    stamp: Stamp,
}

impl Addition {
    fn matches(&self, path: &Path) -> bool {
        matches!((self.file.snapshot(), path.linked_snapshot()), (Ok(added), Ok(current))
            if crate::library::identity(&added) == crate::library::identity(&current))
            && Stamp::read(path, MAX_JAR) == self.stamp
    }

    fn rollback(&self) {
        if !self.matches(&self.path) {
            return;
        }
        let backup = backup_path(&self.path);
        if rename_exclusive(&self.path, &backup).is_ok()
            && (!self.matches(&backup) || fs::remove_file(&backup).is_err())
        {
            restore(&backup, &self.path);
        }
    }
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(".sheep-component-{}", Uuid::new_v4().simple()))
}

fn restore(backup: &Path, destination: &Path) {
    if backup.parent().is_some_and(safe_dir) {
        let _ = rename_exclusive(backup, destination);
    }
}

pub(super) struct Changes {
    reviewed: revision::Files,
    added: Vec<Addition>,
    removed: Vec<(PathBuf, PathBuf)>,
}

impl Changes {
    pub(super) fn new(reviewed: revision::Files) -> Self {
        Self {
            reviewed,
            added: Vec::new(),
            removed: Vec::new(),
        }
    }

    pub(super) fn create(&mut self, path: &Path, mut input: impl Read) -> Result<(), String> {
        let parent = path.parent().ok_or(UNSUPPORTED)?;
        if !safe_dir(parent) {
            return Err(UNSUPPORTED.into());
        }
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut staged = NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        io::copy(&mut input, &mut staged).map_err(|e| e.to_string())?;
        let stamp = Stamp::read(staged.path(), MAX_JAR);
        if !matches!(stamp, Stamp::File(_)) {
            return Err(CHANGED.into());
        }
        let added = staged
            .persist_noclobber(path)
            .map_err(|e| e.error.to_string())?;
        self.added.push(Addition {
            path: path.to_path_buf(),
            file: added,
            stamp,
        });
        Ok(())
    }

    pub(super) fn remove(&mut self, path: &Path) -> Result<(), String> {
        if !self.reviewed.present(path)? {
            return Err(CHANGED.into());
        }
        let backup = backup_path(path);
        rename_exclusive(path, &backup)?;
        let unchanged = self.reviewed.matches_backup(path, &backup);
        self.removed.push((path.to_path_buf(), backup));
        if !unchanged {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    pub(super) fn remove_patch(
        &mut self,
        root: &Path,
        uid: &str,
        patch: &Path,
    ) -> Result<(), String> {
        if !self.reviewed.present(patch)? {
            return Ok(());
        }
        if let Some(token) = uid
            .strip_prefix("custom.jarmod.")
            .filter(|s| Uuid::parse_str(s).is_ok())
        {
            let filename = format!("{token}.jar");
            if let Ok(bytes) = contents(patch, MAX_PATCH)
                && let Ok(data) = serde_json::from_slice::<Value>(&bytes)
                && array(&data["jarMods"])
                    .iter()
                    .any(|v| v["MMC-filename"] == filename && v["MMC-hint"] == "local")
            {
                let file = root.join("jarmods").join(&filename);
                if self.reviewed.present(&file)? {
                    self.remove(&file)?;
                }
            }
        }
        self.remove(patch)
    }

    pub(super) fn check(&self) -> Reply<()> {
        for addition in &self.added {
            if !addition.matches(&addition.path) {
                return Err(CHANGED.into());
            }
        }
        for (path, backup) in &self.removed {
            if !self.reviewed.matches_backup(path, backup)
                || (!self.added.iter().any(|added| &added.path == path)
                    && !path
                        .linked_snapshot()
                        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound))
            {
                return Err(CHANGED.into());
            }
        }
        Ok(())
    }

    pub(super) fn commit(mut self) -> Option<String> {
        self.added.clear();
        let mut warning = None;
        for (dest, backup) in self.removed.drain(..) {
            if !self.reviewed.matches_backup(&dest, &backup) || fs::remove_file(&backup).is_err() {
                restore(&backup, &dest);
                warning = Some("The profile was saved, but a component file could not be removed safely. Check the instance folder.".into());
            }
        }
        warning
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        for addition in self.added.iter().rev() {
            addition.rollback();
        }
        for (dest, backup) in self.removed.drain(..).rev() {
            restore(&backup, &dest);
        }
    }
}

fn input(path: &Path, extension: &str, limit: u64) -> Option<File> {
    if !path.is_absolute() || !path.extension()?.to_str()?.eq_ignore_ascii_case(extension) {
        return None;
    }
    let file = read_file(path, limit).ok()?;
    (file.snapshot().ok()?.len() > 0).then_some(file)
}

fn relative(path: &str) -> bool {
    path.is_empty() || (!path.contains([':', '\\', '\0']) && path.split('/').all(safe_name))
}

fn references(doc: &Value, depth: u8) -> bool {
    if depth > 64 {
        return false;
    }
    match doc {
        Value::Object(map) => map.iter().all(|(key, value)| match key.as_str() {
            "path" | "MMC-filename" => value.as_str().is_some_and(relative),
            "url" | "MMC-absoluteUrl" | "MMC-absulute_url" => value.as_str().is_some_and(|s| {
                s.is_empty()
                    || Url::parse(s).is_ok_and(|u| {
                        u.scheme() == "https"
                            && u.has_host()
                            && u.username().is_empty()
                            && u.password().is_none()
                    })
            }),
            _ => references(value, depth + 1),
        }),
        Value::Array(items) => items.iter().all(|v| references(v, depth + 1)),
        _ => true,
    }
}

fn libraries(doc: &Value) -> bool {
    [
        "libraries",
        "+libraries",
        "jarMods",
        "+agents",
        "mavenFiles",
        "mods",
    ]
    .iter()
    .flat_map(|k| array(&doc[k]))
    .chain(doc.get("mainJar"))
    .all(|lib| {
        let coordinate = text(&lib["name"]);
        let parts = coordinate.split(':');
        (3..=4).contains(&parts.clone().count())
            && parts.into_iter().all(|p| safe_name(p) && !p.contains(".."))
    })
}

fn valid_jar(file: &mut File, agent: bool) -> bool {
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return false;
    };
    for index in 0..zip.len().min(4096) {
        let Ok(entry) = zip.by_index_data(index) else {
            return false;
        };
        if !entry.is_file() || entry.is_symlink() || entry.encrypted() {
            continue;
        }
        if !agent {
            return true;
        }
        if !entry
            .name()
            .is_ok_and(|name| name.eq_ignore_ascii_case("META-INF/MANIFEST.MF"))
        {
            continue;
        }
        if !(1..=65536).contains(&entry.size()) {
            return false;
        }
        let Ok(entry) = crate::zip_entry::by_index(&mut zip, index) else {
            return false;
        };
        let mut manifest = String::new();
        return entry.take(65537).read_to_string(&mut manifest).is_ok()
            && manifest.len() <= 65536
            && manifest.lines().any(|line| {
                line.split_once(':').is_some_and(|(key, value)| {
                    key.eq_ignore_ascii_case("Premain-Class") && !value.trim().is_empty()
                })
            });
    }
    false
}

impl Profile {
    fn add_patch(
        &mut self,
        doc: Value,
        bytes: Option<Vec<u8>>,
        changes: &mut Changes,
    ) -> Result<(), String> {
        let uid = text(&doc["uid"]);
        let normalized = uid.to_ascii_lowercase();
        if !uid_valid(uid)
            || normalized == MC
            || loader(&normalized).is_some()
            || self.catalogued(uid)
            || (normalized != uid && self.catalogued(&normalized))
        {
            return Err(RESERVED.into());
        }
        let file = patch_path(&self.root, uid).ok_or(DUPLICATE)?;
        if file.exists()
            || self
                .rows
                .iter()
                .any(|r| text(&r["uid"]).eq_ignore_ascii_case(uid))
        {
            return Err(DUPLICATE.into());
        }
        let bytes = match bytes {
            Some(v) => v,
            None => serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?,
        };
        changes.create(&file, bytes.as_slice())?;
        let mut row = json!({"uid":uid,"cachedName":text(&doc["name"]),"cachedVersion":text(&doc["version"])});
        for (key, cached) in [
            ("requires", "cachedRequires"),
            ("conflicts", "cachedConflicts"),
        ] {
            if !array(&doc[key]).is_empty() {
                row[cached] = doc[key].clone();
            }
        }
        self.rows.push(row);
        Ok(())
    }

    fn add_jar(
        &mut self,
        path: &Path,
        edit: &ComponentEdit,
        changes: &mut Changes,
    ) -> Result<(), String> {
        let agent = matches!(edit, ComponentEdit::AddAgent(_));
        let replace = matches!(edit, ComponentEdit::ReplaceJar(_));
        let invalid = if agent {
            "Choose a readable JAR with an agent Premain-Class manifest entry."
        } else {
            "Choose a readable local Java archive of at most 512 MiB."
        };
        let file = input(path, "jar", MAX_JAR).ok_or(invalid)?;
        let dir = self.root.join(if agent || replace {
            "libraries"
        } else {
            "jarmods"
        });
        if !safe_dir(&dir) || !safe_dir(&self.root.join("patches")) {
            return Err("The component or local library folder is unavailable.".into());
        }
        let mut staged = tempfile::tempfile_in(&self.root).map_err(|e| e.to_string())?;
        if io::copy(&mut file.take(MAX_JAR + 1), &mut staged).map_err(|_| invalid)? > MAX_JAR
            || !valid_jar(&mut staged, agent)
        {
            return Err(invalid.into());
        }
        staged.rewind().map_err(|_| invalid)?;
        let name = path.file_stem().and_then(|s| s.to_str()).ok_or(invalid)?;
        let token = Uuid::new_v4().to_string();
        let filename = if replace {
            "customjar-1.jar".into()
        } else {
            format!("{token}.jar")
        };
        let payload = dir.join(&filename);
        let mut doc = json!({"formatVersion":1});
        if replace {
            if self.row("customjar").is_some()
                || patch_path(&self.root, "customjar").is_none_or(|p| p.exists())
                || payload.is_symlink()
                || (payload.exists()
                    && (!payload.is_file()
                        || payload.canonicalize().ok() == path.canonicalize().ok()))
            {
                return Err(
                    "Remove the existing Minecraft JAR replacement before adding another.".into(),
                );
            }
            if changes.reviewed.present(&payload)? {
                changes.remove(&payload)?;
            }
            doc["uid"] = json!("customjar");
            doc["name"] = json!(format!("{name} (custom jar)"));
            doc["mainJar"] =
                json!({"name":"custom:customjar:1","MMC-displayname":name,"MMC-hint":"local"});
        } else {
            let (kind, label, key) = if agent {
                ("agent", "agent", "+agents")
            } else {
                ("jarmod", "jar mod", "jarMods")
            };
            doc["uid"] = json!(format!("custom.{kind}.{token}"));
            doc["name"] = json!(format!("{name} ({label})"));
            doc[key] = json!([{"name":format!("custom.{kind}s:{token}:1"),"MMC-filename":filename,"MMC-hint":"local","MMC-displayname":name}]);
        }
        changes.create(&payload, staged)?;
        self.add_patch(doc, None, changes)
    }

    pub(super) fn import(
        &mut self,
        edit: &ComponentEdit,
        changes: &mut Changes,
    ) -> Result<(), String> {
        match edit {
            ComponentEdit::AddEmpty { uid, name } => {
                let name = name.trim();
                if name.is_empty()
                    || name.encode_utf16().count() > 128
                    || name.chars().any(char::is_control)
                {
                    return Err("Enter a component name of at most 128 characters.".into());
                }
                self.add_patch(
                    json!({"formatVersion":1,"uid":uid,"name":name,"version":"1"}),
                    None,
                    changes,
                )
            }
            ComponentEdit::ImportJson(path) => {
                let file = input(path, "json", MAX_PATCH)
                    .ok_or("Choose a readable local component JSON file of at most 4 MiB.")?;
                let mut bytes = vec![];
                file.take(MAX_PATCH + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| INVALID_PATCH)?;
                let doc: Value = serde_json::from_slice(&bytes).map_err(|_| INVALID_PATCH)?;
                if bytes.len() as u64 > MAX_PATCH || !doc.is_object() || !references(&doc, 0) {
                    return Err(INVALID_PATCH.into());
                }
                if !libraries(&doc)
                    || problems(&doc)
                        .iter()
                        .any(|p| p.severity == ProblemSeverity::Error)
                {
                    return Err("Sheep could not validate this component.".into());
                }
                self.add_patch(doc, Some(bytes), changes)
            }
            ComponentEdit::AddJarMod(path)
            | ComponentEdit::ReplaceJar(path)
            | ComponentEdit::AddAgent(path) => self.add_jar(path, edit, changes),
            _ => Err(UNSUPPORTED.into()),
        }
    }
}

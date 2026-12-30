use crate::{Engine, Reply, safe_name, write_atomic};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};
use url::Url;

pub(crate) const MAX_METADATA: u64 = 32 * 1024 * 1024;
const OFFLINE_METADATA_ERROR: &str = "Minecraft component metadata is missing or invalid. Launch online first, then try offline again.";

pub(crate) mod files;
mod profile;
pub(crate) use profile::{MAX_COMPONENTS, Profile, reset_runtime_dependencies};

pub(crate) fn toggleable(row: &Value) -> bool {
    row["important"] != true && row["dependencyOnly"] != true
}

pub(crate) fn enabled(row: &Value) -> bool {
    !toggleable(row) || row["disabled"] != true
}

#[derive(Debug)]
pub struct CreationCatalog {
    pub versions: Vec<Release>,
    pub loaders: Vec<Loader>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loader {
    pub uid: String,
    pub name: String,
}

pub struct LoaderQuery {
    pub uid: String,
    pub minecraft: String,
    pub refresh: bool,
}

#[derive(Debug)]
pub struct ComponentCatalog {
    pub choices: Vec<Release>,
    pub recommended_for_minecraft: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub kind: String,
    pub release_time: String,
    pub recommended: bool,
}

impl Release {
    fn from_entry(row: &Value) -> Self {
        Self {
            version: text(&row["version"]).to_owned(),
            kind: text(&row["type"]).to_owned(),
            release_time: release_time(row),
            recommended: row["recommended"] == true,
        }
    }

    pub fn matches_filter(&self, query: &str) -> bool {
        matches_version_filter(&self.version, &self.kind, self.recommended, query)
    }
}

pub fn matches_version_filter(version: &str, kind: &str, recommended: bool, query: &str) -> bool {
    query.split_whitespace().all(|term| {
        version.to_lowercase().contains(term)
            || kind.to_lowercase().contains(term)
            || (recommended && "recommended".starts_with(term))
    })
}

pub(crate) const LOADERS: [(&str, &str); 5] = [
    ("net.neoforged", "NeoForge"),
    ("net.minecraftforge", "Forge"),
    ("com.mumfrey.liteloader", "LiteLoader"),
    ("net.fabricmc.fabric-loader", "Fabric"),
    ("org.quiltmc.quilt-loader", "Quilt"),
];

pub(crate) fn loaders() -> Value {
    Value::Array(
        LOADERS
            .iter()
            .map(|(uid, name)| json!({"uid":uid,"name":name}))
            .collect(),
    )
}

pub(crate) fn loader_supported(uid: &str, base: &str) -> bool {
    if !matches!(
        uid,
        "net.fabricmc.fabric-loader" | "org.quiltmc.quilt-loader"
    ) {
        return true;
    }
    !Profile::compare_versions(base, "1.14").is_lt()
}

pub(crate) fn supports_minecraft(version: &Value, base: &str) -> bool {
    requirements_support_minecraft(&version["requires"], base)
}

fn requirements_support_minecraft(requires: &Value, base: &str) -> bool {
    array(requires).iter().all(|entry| {
        entry["uid"] != "net.minecraft"
            || entry["equals"]
                .as_str()
                .is_none_or(|s| s.is_empty() || s == base)
    })
}

pub(crate) fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub(crate) fn uid_ok(uid: &str) -> bool {
    uid.len() <= 256
        && uid.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
}

pub(crate) fn valid_relationships(row: &Value, keys: [&str; 2]) -> bool {
    keys.iter().all(|key| {
        row.get(key).is_none_or(|list| {
            list.as_array().is_some_and(|items| {
                items.iter().all(|item| {
                    uid_ok(text(&item["uid"]))
                        && ["equals", "suggests"]
                            .iter()
                            .all(|field| item.get(field).is_none_or(Value::is_string))
                })
            })
        })
    })
}

// Local patches must pass the same checks in the editor and during launch.
pub(crate) fn valid_component_arrays(data: &Value) -> bool {
    let valid = |key: &str, member: fn(&Value) -> bool| {
        data.get(key).is_none_or(|value| {
            value
                .as_array()
                .is_some_and(|items| items.iter().all(member))
        })
    };
    ["+jvmArgs", "+traits", "+tweakers"]
        .iter()
        .all(|key| valid(key, Value::is_string))
        && [
            "libraries",
            "+libraries",
            "mavenFiles",
            "jarMods",
            "+jarMods",
            "mods",
            "+agents",
        ]
        .iter()
        .all(|key| valid(key, Value::is_object))
        && valid("compatibleJavaMajors", |item| {
            item.as_f64().is_some_and(|major| {
                major.fract() == 0.0 && (i32::MIN as f64..=i32::MAX as f64).contains(&major)
            })
        })
}

pub(crate) fn document(path: &Path) -> Reply<Value> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&data).map_err(|e| e.to_string())
}

fn validate_index(data: &Value, uid: &str) -> Result<(), String> {
    if !matches!(data["formatVersion"].as_u64(), Some(0 | 1))
        || (uid.is_empty() && !data["packages"].is_array())
        || (!uid.is_empty()
            && (data["uid"] != uid
                || !data["versions"].is_array()
                || array(&data["versions"])
                    .iter()
                    .any(|v| !v["version"].is_string() || !v["releaseTime"].is_string())))
    {
        return Err("Invalid metadata index.".into());
    }
    Ok(())
}

fn parse_index(bytes: &[u8], uid: &str) -> Reply<Value> {
    let data = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    validate_index(&data, uid)?;
    Ok(data)
}

fn lookup<'a>(list: &'a Value, version: &str) -> Option<&'a Value> {
    array(&list["versions"])
        .iter()
        .find(|v| v["version"] == version)
}

fn sorted(list: &Value) -> Vec<&Value> {
    let mut rows: Vec<_> = array(&list["versions"]).iter().collect();
    rows.sort_by_cached_key(|entry| {
        let date = text(&entry["releaseTime"]);
        let instant =
            time::OffsetDateTime::parse(date, &time::format_description::well_known::Rfc3339).ok();
        std::cmp::Reverse((instant, date))
    });
    rows
}

fn compatible_component<'a>(list: &'a Value, minecraft: &str) -> Option<&'a str> {
    sorted(list)
        .into_iter()
        .filter(|item| {
            supports_minecraft(item, minecraft)
                && array(&item["requires"])
                    .iter()
                    .any(|req| req["uid"] == "net.minecraft" && req["equals"] == minecraft)
        })
        .min_by_key(|item| {
            if item["recommended"] == true {
                0
            } else if item["type"] == "release" {
                1
            } else {
                2
            }
        })
        .map(|item| text(&item["version"]))
}

fn release_time(entry: &Value) -> String {
    use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
    let date = text(&entry["releaseTime"]);
    OffsetDateTime::parse(date, &Rfc3339)
        .ok()
        .and_then(|d| d.to_offset(UtcOffset::UTC).replace_nanosecond(0).ok())
        .and_then(|d| d.format(&Rfc3339).ok())
        .unwrap_or_else(|| date.to_owned())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IndexMode {
    Cached,
    Repair,
    Refresh,
}

impl IndexMode {
    fn normal(refresh: bool) -> Self {
        if refresh { Self::Refresh } else { Self::Cached }
    }
}

impl Engine {
    fn metadata_fetch(
        &self,
        relative: &str,
        hash: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, String> {
        let global = self.global()?;
        let url = global
            .get("MetaURLOverride")
            .filter(|s| !s.is_empty())
            .map(String::as_str)
            .unwrap_or("https://meta.prismlauncher.org/v1/");
        let base = Url::parse(url).map_err(|e| e.to_string())?;
        let url = base.join(relative).map_err(|e| e.to_string())?;
        files::bytes(&self.http()?, url.as_str(), hash, MAX_METADATA, &|| {
            self.stopping() || cancelled()
        })
        .inspect_err(|reason| self.record_launch_failure(url.as_str(), reason))
    }

    pub(crate) fn stale_metadata_list(&self, uid: &str) -> bool {
        self.data
            .join("meta")
            .join(uid)
            .join("index.json")
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| {
                SystemTime::now()
                    .duration_since(t)
                    .is_ok_and(|d| d >= Duration::from_secs(3600))
            })
    }

    pub(crate) fn metadata_list(&self, uid: &str, refresh: bool) -> Reply<Value> {
        self.metadata_list_cancellable(uid, refresh, &|| self.stopping())
    }

    pub(crate) fn metadata_list_cancellable(
        &self,
        uid: &str,
        refresh: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Reply<Value> {
        self.load_metadata_list(uid, IndexMode::normal(refresh), cancelled)
    }

    fn load_metadata_list(
        &self,
        uid: &str,
        mode: IndexMode,
        cancelled: &dyn Fn() -> bool,
    ) -> Reply<Value> {
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        if !uid_ok(uid) {
            return Err("Invalid component identifier.".into());
        }
        let root = self.data.join("meta");
        let relative = format!("{uid}/index.json");
        let path = files::child(&root, &relative)?;
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut parent_mode = mode;
        if mode != IndexMode::Refresh && path.is_file() {
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            let cached = parse_index(&bytes, uid);
            if cached.is_ok() || mode != IndexMode::Repair {
                return cached;
            }
            // The online loader catalog needs a fresh parent digest before
            // it can replace a damaged version list.
            parent_mode = IndexMode::Refresh;
        }
        self.download_metadata_list(uid, &path, parent_mode, cancelled)
    }

    fn linked_component_version(
        &self,
        uid: &str,
        minecraft: &str,
        offline: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Reply<String> {
        let root = self.data.join("meta");
        let path = files::child(&root, &format!("{uid}/index.json"))?;
        let missing = || format!("No compatible version of {uid} found for Minecraft {minecraft}.");
        if offline {
            let catalog = document(&path)?;
            validate_index(&catalog, uid)?;
            return compatible_component(&catalog, minecraft)
                .map(str::to_owned)
                .ok_or_else(missing);
        }
        let parent = document(&root.join("index.json")).unwrap_or_default();
        let package = array(&parent["packages"])
            .iter()
            .find(|pkg| pkg["uid"] == uid);
        let hash = package.map_or("", |pkg| text(&pkg["sha256"]));
        let mut refresh_parent = package.is_none();
        if path.is_file() {
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            if files::verified(&bytes, hash)
                && let Ok(catalog) = serde_json::from_slice::<Value>(&bytes)
                && validate_index(&catalog, uid).is_ok()
            {
                if let Some(version) = compatible_component(&catalog, minecraft)
                    && (!hash.is_empty() || !self.stale_metadata_list(uid))
                {
                    return Ok(version.to_owned());
                }
                refresh_parent |= !hash.is_empty();
            }
        }
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let catalog =
            self.download_metadata_list(uid, &path, IndexMode::normal(refresh_parent), cancelled)?;
        compatible_component(&catalog, minecraft)
            .map(str::to_owned)
            .ok_or_else(missing)
    }

    fn download_metadata_list(
        &self,
        uid: &str,
        path: &Path,
        mode: IndexMode,
        cancelled: &dyn Fn() -> bool,
    ) -> Reply<Value> {
        let index = self.data.join("meta/index.json");
        let fresh = index.metadata().and_then(|m| m.modified()).is_ok_and(|t| {
            SystemTime::now()
                .duration_since(t)
                .is_ok_and(|d| d < Duration::from_secs(3600))
        });
        let cached = match mode {
            IndexMode::Cached if fresh => Some(document(&index)?),
            IndexMode::Repair if fresh => {
                let bytes = fs::read(&index).map_err(|e| e.to_string())?;
                parse_index(&bytes, "").ok()
            }
            _ => None,
        };
        let packages = if let Some(packages) = cached {
            packages
        } else {
            let bytes = self.metadata_fetch("index.json", "", cancelled)?;
            let data = parse_index(&bytes, "")?;
            write_atomic(&index, &bytes)?;
            data
        };
        let package = array(&packages["packages"])
            .iter()
            .find(|p| p["uid"] == uid)
            .ok_or_else(|| format!("No version list in metadata index for {uid}"))?;
        let bytes = self.metadata_fetch(
            &format!("{uid}/index.json"),
            text(&package["sha256"]),
            cancelled,
        )?;
        let data = parse_index(&bytes, uid)?;
        write_atomic(path, &bytes)?;
        Ok(data)
    }

    pub(crate) fn metadata_version(&self, uid: &str, version: &str, offline: bool) -> Reply<Value> {
        self.metadata_version_cancellable(uid, version, offline, &|| self.stopping())
    }

    pub(crate) fn metadata_version_cancellable(
        &self,
        uid: &str,
        version: &str,
        offline: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Reply<Value> {
        self.load_version(
            uid,
            version,
            offline,
            false,
            cancelled,
            Self::metadata_fetch,
        )
    }

    pub(crate) fn refresh_metadata_version(&self, uid: &str, version: &str) -> Reply<Value> {
        self.load_version(
            uid,
            version,
            false,
            true,
            &|| self.stopping(),
            Self::metadata_fetch,
        )
    }

    fn load_version(
        &self,
        uid: &str,
        version: &str,
        offline: bool,
        refresh: bool,
        cancelled: &dyn Fn() -> bool,
        fetch: impl FnOnce(&Self, &str, &str, &dyn Fn() -> bool) -> Result<Vec<u8>, String>,
    ) -> Reply<Value> {
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        if !uid_ok(uid) || !safe_name(version) || version.len() > 256 {
            return Err("Invalid component version.".into());
        }
        let relative = format!("{uid}/{version}.json");
        let path = files::child(&self.data.join("meta"), &relative)?;
        let index = files::child(&self.data.join("meta"), &format!("{uid}/index.json"))?;
        let mut list = if index.is_file() {
            let bytes = fs::read(&index).map_err(|e| e.to_string())?;
            match serde_json::from_slice(&bytes) {
                Ok(list) => list,
                Err(_) if offline => return Err(OFFLINE_METADATA_ERROR.into()),
                Err(_) => self.metadata_list_cancellable(uid, true, cancelled)?,
            }
        } else {
            Value::Null
        };
        let mut item = lookup(&list, version);
        if !offline && !refresh && !path.is_file() && item.is_none() {
            list = self.metadata_list_cancellable(uid, index.is_file(), cancelled)?;
            item = lookup(&list, version);
        }
        let hash = item.map_or("", |v| text(&v["sha256"]));
        let validate = |bytes: &[u8]| -> Reply<Value> {
            let data: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
            if data["uid"] != uid
                || data["version"] != version
                || !matches!(data["formatVersion"].as_u64(), Some(0 | 1))
                || (refresh && !data["runtimes"].is_array())
            {
                return Err(format!("Invalid component metadata for {uid} {version}."));
            }
            Ok(data)
        };
        if !refresh
            && let Ok(bytes) = fs::read(&path)
            && files::verified(&bytes, hash)
            && let Ok(data) = validate(&bytes)
        {
            return Ok(data);
        }
        if offline {
            return Err(OFFLINE_METADATA_ERROR.into());
        }
        if item.is_none() {
            return Err(format!("Unknown component version {uid} {version}."));
        }
        let bytes = fetch(self, &relative, hash, cancelled)?;
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        let data = validate(&bytes)?;
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        write_atomic(&path, &bytes)?;
        Ok(data)
    }

    pub fn metadata_clear(&self, _: ()) -> Reply<()> {
        if self.busy() {
            return Err(
                "Finish active games, launches and installations before clearing metadata.".into(),
            );
        }
        const ERROR: &str = "Could not clear metadata. Close Sheep and check the meta folder and metacache file permissions.";
        let dir = self.data.join("meta");
        let cache = self.data.join("metacache");
        if dir.is_symlink()
            || (dir.exists() && !dir.is_dir())
            || cache.is_symlink()
            || (cache.exists() && !cache.is_file())
        {
            return Err(ERROR.into());
        }
        let mut index = if cache.is_file() {
            document(&cache).map_err(|_| ERROR)?
        } else {
            json!({"version":"1","entries":[]})
        };
        index
            .get_mut("entries")
            .and_then(Value::as_array_mut)
            .ok_or(ERROR)?
            .retain(|entry| entry["base"] != "meta");
        if dir.is_dir() {
            fs::remove_dir_all(&dir).map_err(|_| ERROR)?;
        }
        fs::create_dir_all(dir).map_err(|_| ERROR)?;
        write_atomic(&cache, index.to_string().as_bytes()).map_err(|_| ERROR)?;
        Ok(())
    }

    pub async fn versions(&self, refresh: bool) -> Result<CreationCatalog, String> {
        self.background(move |engine| engine.creation_catalog(refresh))
            .await
    }

    pub(crate) fn creation_catalog(&self, refresh: bool) -> Result<CreationCatalog, String> {
        let list = self.metadata_list("net.minecraft", refresh)?;
        let versions = sorted(&list)
            .into_iter()
            .filter(|row| !text(&row["version"]).is_empty() && !text(&row["type"]).is_empty())
            .map(Release::from_entry)
            .collect();
        let loaders = LOADERS
            .into_iter()
            .map(|(uid, name)| Loader {
                uid: uid.to_owned(),
                name: name.to_owned(),
            })
            .collect();
        Ok(CreationCatalog { versions, loaders })
    }

    pub(crate) fn component_catalog(
        &self,
        uid: &str,
        base: &str,
        refresh: bool,
    ) -> Reply<Vec<Release>> {
        if !loader_supported(uid, base) {
            return Ok(Vec::new());
        }
        let mode = if refresh {
            IndexMode::Refresh
        } else {
            IndexMode::Repair
        };
        let list = self.load_metadata_list(uid, mode, &|| self.stopping())?;
        Ok(sorted(&list)
            .into_iter()
            .filter(|row| !text(&row["version"]).is_empty() && supports_minecraft(row, base))
            .map(Release::from_entry)
            .collect())
    }

    pub fn versions_loader(&self, query: LoaderQuery) -> Reply<Vec<Release>> {
        if !LOADERS.iter().any(|(loader, _)| *loader == query.uid)
            || query.minecraft.is_empty()
            || lookup(
                &self.metadata_list("net.minecraft", false)?,
                &query.minecraft,
            )
            .is_none()
        {
            return Err("Choose a valid Minecraft version and mod loader.".into());
        }
        self.component_catalog(&query.uid, &query.minecraft, query.refresh)
    }

    pub(crate) fn validate_creation_version(
        &self,
        version: &str,
        loader: Option<(&str, &str)>,
    ) -> Result<(), String> {
        if version.is_empty()
            || lookup(&self.metadata_list("net.minecraft", false)?, version).is_none()
        {
            return Err("Choose a valid Minecraft version.".into());
        }
        if let Some((uid, selected)) = loader
            && (!LOADERS.iter().any(|(loader, _)| *loader == uid)
                || !loader_supported(uid, version)
                || !lookup(&self.metadata_list(uid, false)?, selected)
                    .is_some_and(|row| supports_minecraft(row, version)))
        {
            return Err("Choose a compatible mod loader version.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_minimum_uses_prism_version_order() {
        for uid in ["net.fabricmc.fabric-loader", "org.quiltmc.quilt-loader"] {
            for base in [
                "1.14",
                "1.14+build",
                "1.20-pre1",
                "1.20 Pre-Release 1",
                "24w14a",
                "1.20.1",
                "26.1-snapshot-2",
            ] {
                assert!(loader_supported(uid, base), "{uid} for {base}");
            }
            for base in ["", "1.13.2", "1.14-pre1", "1.14 Pre-Release 1"] {
                assert!(!loader_supported(uid, base), "{uid} for {base}");
            }
        }
        assert!(loader_supported("net.minecraftforge", "1.7.10"));
    }

    #[test]
    fn invalid_offline_metadata_gives_recovery_instructions_without_fetching() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let uid = "net.minecraft";
        let folder = engine.data.join("meta").join(uid);
        fs::create_dir_all(&folder).unwrap();
        let entry = folder.join("1.20.1.json");
        let lookup = || {
            engine.load_version(uid, "1.20.1", true, false, &|| false, |_, _, _, _| {
                panic!("Offline launch attempted a download")
            })
        };
        let advice = "Minecraft component metadata is missing or invalid. Launch online first, then try offline again.";
        assert_eq!(lookup().unwrap_err(), advice);
        assert!(!entry.exists());
        for invalid in [
            "{",
            r#"{"uid":"net.minecraft","version":"1.20.2","formatVersion":1}"#,
        ] {
            fs::write(&entry, invalid).unwrap();
            assert_eq!(lookup().unwrap_err(), advice);
            assert_eq!(fs::read_to_string(&entry).unwrap(), invalid);
        }
        let valid = json!({"uid": uid, "version": "1.20.1", "formatVersion": 1});
        fs::write(&entry, valid.to_string()).unwrap();
        assert_eq!(lookup().unwrap(), valid);
        fs::write(folder.join("index.json"), "{").unwrap();
        assert_eq!(lookup().unwrap_err(), advice);
        assert_eq!(fs::read_to_string(entry).unwrap(), valid.to_string());
        assert_eq!(
            engine
                .metadata_version_cancellable(uid, "1.20.1", true, &|| true)
                .unwrap_err(),
            "Aborted"
        );
    }

    #[test]
    fn explicit_refresh_fetches_only_selected_build_and_preserves_last_good_data() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let uid = "net.minecraft.java";
        let folder = engine.data.join("meta").join(uid);
        fs::create_dir_all(&folder).unwrap();
        let build = folder.join("java17.json");
        let index = folder.join("index.json");
        let good =
            json!({"formatVersion":1,"uid":uid,"version":"java17","runtimes":[]}).to_string();
        fs::write(&build, &good).unwrap();
        fs::write(&index, json!({"formatVersion":1,"uid":uid,"versions":[{"version":"java17","releaseTime":"2024-01-01T00:00:00Z"}]}).to_string()).unwrap();
        let fresh = format!("{good}\n");
        for result in [
            Ok(fresh.as_bytes().to_owned()),
            Ok(b"{}".to_vec()),
            Ok(
                json!({"formatVersion":1,"uid":uid,"version":"java17","runtimes":{}})
                    .to_string()
                    .into_bytes(),
            ),
            Err("Unavailable".to_owned()),
        ] {
            let expected = result.as_ref().is_ok_and(|bytes| bytes == fresh.as_bytes());
            let data =
                engine.load_version(uid, "java17", false, true, &|| false, |_, path, _, _| {
                    assert_eq!(path, "net.minecraft.java/java17.json");
                    result
                });
            assert_eq!(data.is_ok(), expected);
            assert_eq!(fs::read_to_string(&build).unwrap(), fresh);
        }
    }
}

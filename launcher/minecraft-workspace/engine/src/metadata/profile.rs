use super::{array, document, enabled, text, uid_ok};
use crate::{
    Engine, Reply,
    storage::documents::{Directory, Revision},
    versions::{OverrideRevisions, stored_version},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[cfg(test)]
mod latest_loader;

pub(crate) struct Profile {
    pub(crate) components: Vec<Value>,
    pub(crate) minecraft: Value,
    pub(crate) majors: Vec<u64>,
    pub(crate) java_name: String,
}

struct VersionSection<'a> {
    value: &'a str,
    numeric: bool,
    prerelease: bool,
}

fn sections(mut version: &str) -> impl Iterator<Item = VersionSection<'_>> {
    std::iter::from_fn(move || {
        let first = version.chars().next()?;
        if first == '+' {
            return None;
        }
        let numeric = first.is_ascii_digit();
        let separator = matches!(first, '-' | ' ');
        let prerelease = separator
            && version[1..]
                .chars()
                .next()
                .is_some_and(|c| !c.is_ascii_digit());
        let start = usize::from(separator);
        let end = version[start..]
            .char_indices()
            .find(|(_, c)| *c == '+' || c.is_ascii_digit() != numeric || (*c == '-' && !prerelease))
            .map_or(version.len(), |(index, _)| start + index);
        let (value, rest) = version.split_at(end);
        version = rest;
        Some(VersionSection {
            value: if numeric {
                value.trim_start_matches('0')
            } else {
                value
            },
            numeric,
            prerelease,
        })
    })
}

impl Profile {
    pub(crate) fn compare_versions(a: &str, b: &str) -> Ordering {
        let mut left = sections(a);
        let mut right = sections(b);
        loop {
            let order = match (left.next(), right.next()) {
                (None, None) => return Ordering::Equal,
                (Some(s), None) => {
                    return if s.prerelease {
                        Ordering::Less
                    } else {
                        Ordering::Greater
                    };
                }
                (None, Some(s)) => {
                    return if s.prerelease {
                        Ordering::Greater
                    } else {
                        Ordering::Less
                    };
                }
                (Some(a), Some(b)) if a.numeric && b.numeric => a
                    .value
                    .len()
                    .cmp(&b.value.len())
                    .then_with(|| a.value.cmp(b.value)),
                (Some(a), Some(b)) => a.value.encode_utf16().cmp(b.value.encode_utf16()),
            };
            if order != Ordering::Equal {
                return order;
            }
        }
    }
}

struct Requirement {
    first: usize,
    source: String,
    exact: String,
    suggestion: String,
}

impl Requirement {
    fn merge(&mut self, source: &str, requirement: &Value) -> Result<(), String> {
        let exact = text(&requirement["equals"]);
        if !exact.is_empty() {
            if !self.exact.is_empty() && self.exact != exact {
                return Err("Conflicting requirements detected during dependency checking!".into());
            }
            self.exact = exact.to_owned();
            self.source = source.to_owned();
        }
        let suggestion = text(&requirement["suggests"]);
        if !suggestion.is_empty()
            && (self.suggestion.is_empty()
                || Profile::compare_versions(&self.suggestion, suggestion).is_lt())
        {
            self.suggestion = suggestion.to_owned();
        }
        Ok(())
    }

    fn preferred(&self) -> &str {
        if self.exact.is_empty() {
            &self.suggestion
        } else {
            &self.exact
        }
    }
}

fn version(entry: &Value) -> &str {
    entry["version"]
        .as_str()
        .filter(|v| !v.is_empty())
        .or_else(|| entry["cachedVersion"].as_str())
        .unwrap_or_default()
}

fn valid_component(entry: &Value) -> bool {
    uid_ok(text(&entry["uid"]))
        && ["version", "cachedVersion", "cachedName"]
            .iter()
            .all(|k| entry.get(k).is_none_or(Value::is_string))
        && ["disabled", "dependencyOnly", "important"]
            .iter()
            .all(|k| entry.get(k).is_none_or(Value::is_boolean))
}

fn minecraft_component(manifest: &Value) -> Option<&Value> {
    array(&manifest["components"])
        .iter()
        .find(|v| v["uid"] == "net.minecraft" && enabled(v))
}

pub(crate) const MAX_COMPONENTS: usize = 256;
const MANIFEST: &str = "mmc-pack.json";
const CHANGED: &str =
    "The component profile changed while reloading. Reload Components to try again.";
const INVALID: &str = "Could not read the instance’s component profile.";

struct ProfileRevision {
    directory: Directory,
    file: Revision,
}

impl ProfileRevision {
    fn check(&self) -> Reply<()> {
        self.directory.check(MANIFEST, Some(&self.file))
    }

    fn save(&self, manifest: &Value, overrides: &OverrideRevisions<'_>) -> Reply<()> {
        let bytes = serde_json::to_vec_pretty(manifest).map_err(|e| e.to_string())?;
        let staged = self.directory.stage(bytes)?;
        staged.sync_all()?;
        if !overrides.current()? {
            return Err(CHANGED.into());
        }
        staged.publish(MANIFEST, Some(&self.file))?;
        Ok(())
    }
}

fn read_profile(path: &Path) -> Reply<Value> {
    profile_snapshot(path).map(|(_, value)| value)
}

fn profile_snapshot(path: &Path) -> Reply<(ProfileRevision, Value)> {
    let directory =
        Directory::open(path, CHANGED, INVALID).map_err(|e| format!("{INVALID} {e}"))?;
    let file = directory.read(MANIFEST)?.ok_or(INVALID)?;
    let value: Value = serde_json::from_slice(&file.bytes).map_err(|e| format!("{INVALID} {e}"))?;
    if array(&value["components"]).len() > MAX_COMPONENTS {
        return Err("Could not resolve the instance components.".into());
    }
    let mut ids = BTreeSet::new();
    if value["formatVersion"] != 1
        || !value["components"].is_array()
        || !array(&value["components"])
            .iter()
            .all(|v| valid_component(v) && ids.insert(text(&v["uid"])))
    {
        return Err("Could not reload the instance’s component profile.".into());
    }
    Ok((ProfileRevision { directory, file }, value))
}

fn requirement_version(req: &Value) -> &str {
    req["equals"]
        .as_str()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| text(&req["suggests"]))
}

pub(crate) fn reset_runtime_dependencies(
    engine: &Engine,
    path: &Path,
    rows: &mut [Value],
    minecraft: &str,
    offline: bool,
    cancelled: &dyn Fn() -> bool,
) -> Reply<bool> {
    let mut replacing_dependency = false;
    let previous = rows.iter().find(|row| row["uid"] == "net.minecraft");
    let requirements = previous
        .and_then(|row| row.get("cachedRequires").cloned())
        .or_else(|| {
            let row = previous?;
            let old_version = row["cachedVersion"]
                .as_str()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| version(row));
            let old = engine
                .metadata_version("net.minecraft", old_version, true)
                .ok()?;
            Some(old["requires"].clone())
        })
        .unwrap_or_default();
    for row in rows {
        if cancelled() || engine.stopping() {
            return Err("Aborted".into());
        }
        let uid = text(&row["uid"]);
        if uid == "net.minecraft" {
            continue;
        }
        if engine
            .linked_path(path, &format!("patches/{uid}.json"))?
            .is_file()
        {
            let patch = engine.component_data(path, row, offline, cancelled)?;
            if !super::supports_minecraft(&patch, minecraft) {
                return Err(format!(
                    "The {uid} override is incompatible with Minecraft {minecraft}."
                ));
            }
            continue;
        }
        let automatic = array(&requirements).iter().any(|requirement| {
            requirement["uid"] == uid
                && (requirement_version(requirement).is_empty()
                    || requirement_version(requirement) == version(row))
        });
        if row["dependencyOnly"] == true
            && (automatic
                || matches!(
                    uid,
                    "org.lwjgl" | "org.lwjgl3" | "net.fabricmc.intermediary" | "org.quiltmc.hashed"
                ))
        {
            replacing_dependency |= !version(row).is_empty();
            let data = row.as_object_mut().unwrap();
            data.remove("version");
            data.retain(|key, _| !key.starts_with("cached"));
            continue;
        }
        if row["dependencyOnly"] == true && version(row).is_empty() {
            continue;
        }
        if super::requirements_support_minecraft(&row["cachedRequires"], minecraft)
            && super::supports_minecraft(
                &engine.component_data(path, row, offline, cancelled)?,
                minecraft,
            )
        {
            continue;
        }
        let replacement = engine.linked_component_version(uid, minecraft, offline, cancelled)?;
        replacing_dependency = true;
        let data = row.as_object_mut().unwrap();
        data.retain(|key, _| !key.starts_with("cached"));
        data.insert("version".into(), json!(replacement));
        let selected = engine.component_data(path, row, offline, cancelled)?;
        if !super::supports_minecraft(&selected, minecraft) {
            return Err(format!(
                "{} {replacement} is incompatible with Minecraft {minecraft}.",
                text(&selected["uid"])
            ));
        }
    }
    Ok(replacing_dependency)
}

impl Engine {
    #[cfg(test)]
    pub(crate) fn update_latest_minecraft(
        &self,
        path: &Path,
        release_only: bool,
    ) -> Result<bool, String> {
        self.update_latest_minecraft_cancellable(
            path,
            release_only,
            &|| self.stopping(),
            std::convert::identity,
        )
    }

    pub(crate) fn update_latest_minecraft_cancellable(
        &self,
        path: &Path,
        release_only: bool,
        cancelled: &dyn Fn() -> bool,
        map_resolution_error: impl FnOnce(String) -> String,
    ) -> Result<bool, String> {
        let (revision, mut manifest) = profile_snapshot(path)?;
        let entries = manifest["components"].as_array_mut().unwrap();
        let Some(index) = entries
            .iter()
            .position(|v| enabled(v) && v["uid"] == "net.minecraft")
        else {
            return Ok(false);
        };
        let mut overrides = OverrideRevisions::capture(self, path, entries, cancelled)?;
        if overrides.has_override("net.minecraft") {
            return Ok(false);
        }
        let list = self
            .metadata_list_cancellable(
                "net.minecraft",
                self.stale_metadata_list("net.minecraft"),
                cancelled,
            )
            .or_else(|_| self.metadata_list_cancellable("net.minecraft", false, cancelled))?;
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        if !revision.directory.current_directory() {
            return Err("The instance folder changed while resolving components.".into());
        }
        let Some(latest) = super::sorted(&list)
            .into_iter()
            .find(|row| !release_only || row["type"] == "release")
        else {
            revision.check()?;
            return Ok(false);
        };
        if latest["version"] == version(&entries[index]) {
            revision.check()?;
            return Ok(false);
        }
        let minecraft = text(&latest["version"]);
        let replacing_dependency =
            reset_runtime_dependencies(self, path, entries, minecraft, false, cancelled)?;
        let row = entries[index].as_object_mut().unwrap();
        row.retain(|k, _| !k.starts_with("cached"));
        row.insert("version".into(), latest["version"].clone());
        if replacing_dependency {
            revision.check()?;
            if !overrides.current()? {
                return Err(CHANGED.into());
            }
            self.resolve_components(path, entries, minecraft, false, cancelled, &mut overrides)
                .map_err(map_resolution_error)?;
        }
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        if !revision.directory.current_directory() {
            return Err("The instance folder changed while resolving components.".into());
        }
        revision.save(&manifest, &overrides)?;
        self.changed();
        Ok(true)
    }

    pub(crate) fn minecraft_version(&self, path: &Path) -> Result<String, String> {
        minecraft_component(&read_profile(path)?)
            .map(version)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| "The instance has no Minecraft version.".into())
    }

    fn component_data(
        &self,
        path: &Path,
        entry: &Value,
        offline: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Reply<Value> {
        let uid = text(&entry["uid"]);
        let patch = self.linked_path(path, &format!("patches/{uid}.json"))?;
        let mut data = if patch.is_file() {
            crate::versions::read_launch_override(&patch)
                .map_err(|e| format!("Cannot read the {uid} override. {e}"))?
        } else {
            self.metadata_version_cancellable(uid, version(entry), offline, cancelled)?
        };
        if data["uid"] != uid
            || [
                "tweakers",
                "-libraries",
                "-tweakers",
                "-minecraftArguments",
                "+minecraftArguments",
            ]
            .iter()
            .any(|key| data.get(key).is_some())
            || !data.is_object()
            || !super::valid_relationships(&data, ["requires", "conflicts"])
            || [
                "libraries",
                "+libraries",
                "+jvmArgs",
                "+traits",
                "mavenFiles",
                "jarMods",
                "+jarMods",
                "mods",
                "+agents",
                "+tweakers",
                "compatibleJavaMajors",
            ]
            .iter()
            .any(|k| data.get(k).is_some_and(|v| !v.is_array()))
        {
            return Err(format!("Invalid component metadata for {uid}."));
        }
        if let Some(mc) = data["mcVersion"].as_str().filter(|s| !s.is_empty())
            && !array(&data["requires"])
                .iter()
                .any(|v| v["uid"] == "net.minecraft")
        {
            let req = json!({"uid":"net.minecraft","equals":mc});
            if data.get("requires").is_none() {
                data["requires"] = json!([]);
            }
            data["requires"].as_array_mut().unwrap().push(req);
        }
        Ok(data)
    }

    pub(crate) fn resolve_profile(&self, path: &Path, offline: bool) -> Reply<Value> {
        self.profile_data(path, offline, &|| self.stopping())
            .map(|(manifest, _)| manifest)
    }

    #[cfg(test)]
    pub(crate) fn profile(&self, path: &Path, offline: bool) -> Result<Profile, String> {
        self.profile_cancellable(path, offline, &|| self.stopping())
    }

    pub(crate) fn profile_cancellable(
        &self,
        path: &Path,
        offline: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Profile, String> {
        let (_, components) = self.profile_data(path, offline, cancelled)?;
        let minecraft = components
            .iter()
            .find(|v| v["uid"] == "net.minecraft")
            .cloned()
            .ok_or("The instance has no Minecraft version.")?;
        let majors = components
            .iter()
            .flat_map(|v| array(&v["compatibleJavaMajors"]))
            .filter_map(Value::as_u64)
            .collect();
        let java_name = components
            .iter()
            .rev()
            .map(|v| text(&v["compatibleJavaName"]))
            .find(|v| !v.is_empty())
            .unwrap_or_default()
            .to_owned();
        Ok(Profile {
            components,
            minecraft,
            majors,
            java_name,
        })
    }

    fn choose_dependency(
        &self,
        dep: &str,
        requirement: &Requirement,
        minecraft: &str,
        offline: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        let selected = requirement.preferred();
        if !selected.is_empty() {
            return Ok(selected.to_owned());
        }
        if let Some(default) = match dep {
            "org.lwjgl" => Some("2.9.1"),
            "org.lwjgl3" => Some("3.1.2"),
            "net.fabricmc.intermediary" | "org.quiltmc.hashed" if !minecraft.is_empty() => {
                Some(minecraft)
            }
            _ => None,
        } {
            return Ok(default.to_owned());
        }
        let catalog = if offline {
            document(&path_for_list(self, dep))?
        } else {
            self.metadata_list_cancellable(dep, false, cancelled)?
        };
        let versions = array(&catalog["versions"]);
        let item = versions
            .iter()
            .find(|v| v["recommended"] == true)
            .or_else(|| versions.first())
            .ok_or_else(|| format!("No compatible version of {dep} found."))?;
        Ok(text(&item["version"]).to_owned())
    }

    fn profile_data(
        &self,
        path: &Path,
        offline: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Value, Vec<Value>), String> {
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        let (revision, mut manifest) = profile_snapshot(path)?;
        let original = manifest.clone();
        let entries = manifest["components"].as_array_mut().unwrap();
        let mut overrides = OverrideRevisions::capture(self, path, entries, cancelled)?;
        let minecraft = entries
            .iter()
            .find(|v| v["uid"] == "net.minecraft" && enabled(v))
            .map(version)
            .unwrap_or_default()
            .to_owned();
        if entries.iter().any(|entry| {
            entry["uid"] == "net.minecraft"
                && entry["cachedVersion"]
                    .as_str()
                    .is_some_and(|old| !old.is_empty() && old != minecraft)
        }) {
            reset_runtime_dependencies(self, path, entries, &minecraft, offline, cancelled)?;
        }
        let components = self.resolve_components(
            path,
            entries,
            &minecraft,
            offline,
            cancelled,
            &mut overrides,
        )?;
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        if !revision.directory.current_directory() {
            return Err("The instance folder changed while resolving components.".into());
        }
        if manifest != original {
            revision.save(&manifest, &overrides)?;
        } else {
            revision.check()?;
            if !overrides.current()? {
                return Err(CHANGED.into());
            }
        }
        Ok((manifest, components))
    }

    // Resolve the candidate graph before publishing any change that would
    // discard a working dependency version.
    pub(crate) fn resolve_components(
        &self,
        path: &Path,
        entries: &mut Vec<Value>,
        minecraft: &str,
        offline: bool,
        cancelled: &dyn Fn() -> bool,
        overrides: &mut OverrideRevisions<'_>,
    ) -> Reply<Vec<Value>> {
        let mut seen = BTreeSet::new();
        let (mut loaded, required) = loop {
            let mut loaded = BTreeMap::new();
            let mut required = BTreeMap::<String, Requirement>::new();
            if cancelled() || self.stopping() {
                return Err("Aborted".into());
            }
            let versions = entries
                .iter()
                .map(|entry| (text(&entry["uid"]), version(entry)))
                .collect::<Vec<_>>();
            let signature =
                Sha256::digest(serde_json::to_vec(&versions).map_err(|e| e.to_string())?);
            if entries.len() > MAX_COMPONENTS || seen.len() >= 4096 || !seen.insert(signature) {
                return Err("Could not resolve the instance components.".into());
            }
            overrides.observe(entries)?;
            for (index, entry) in entries.iter_mut().enumerate() {
                if cancelled() || self.stopping() {
                    return Err("Aborted".into());
                }
                let uid = text(&entry["uid"]).to_owned();
                if entry["dependencyOnly"] == true
                    && version(entry).is_empty()
                    && !self
                        .linked_path(path, &format!("patches/{uid}.json"))?
                        .is_file()
                {
                    continue;
                }
                let data = self.component_data(path, entry, offline, cancelled)?;
                for (source, target) in [
                    ("name", "cachedName"),
                    ("version", "cachedVersion"),
                    ("requires", "cachedRequires"),
                    ("conflicts", "cachedConflicts"),
                    ("volatile", "cachedVolatile"),
                ] {
                    if let Some(v) = data.get(source).filter(|v| {
                        !v.is_null() && **v != false && !v.as_array().is_some_and(Vec::is_empty)
                    }) {
                        entry[target] = v.clone();
                    } else {
                        entry.as_object_mut().unwrap().remove(target);
                    }
                }
                for requirement in array(&data["requires"]) {
                    let dep = text(&requirement["uid"]);
                    if !uid_ok(dep) {
                        return Err(format!("Invalid dependency for {uid}."));
                    }
                    required
                        .entry(dep.to_owned())
                        .or_insert_with(|| Requirement {
                            first: index,
                            source: uid.clone(),
                            exact: String::new(),
                            suggestion: String::new(),
                        })
                        .merge(&uid, requirement)?;
                }
                loaded.insert(uid, data);
            }
            let mut changes = Vec::new();
            for (dep, requirement) in &required {
                if cancelled() || self.stopping() {
                    return Err("Aborted".into());
                }
                let pos = entries.iter().position(|v| v["uid"] == dep.as_str());
                if let Some(pos) = pos {
                    let current = version(&entries[pos]);
                    if (requirement.exact.is_empty() && loaded.contains_key(dep))
                        || (!current.is_empty() && current == requirement.exact)
                    {
                        continue;
                    }
                    if entries[pos]["dependencyOnly"] != true
                        || self
                            .linked_path(path, &format!("patches/{dep}.json"))?
                            .is_file()
                    {
                        return Err(format!(
                            "{} requires {dep} {}.",
                            requirement.source, requirement.exact
                        ));
                    }
                }
                let selected =
                    self.choose_dependency(dep, requirement, minecraft, offline, cancelled)?;
                changes.push((pos, requirement.first, dep, selected));
            }
            if changes.is_empty() {
                break (loaded, required);
            }
            for (pos, _, _, selected) in &changes {
                if let Some(index) = pos {
                    entries[*index]["version"] = json!(selected);
                }
            }
            changes.sort_by_key(|(_, first, _, _)| *first);
            for (pos, first, dep, selected) in changes.into_iter().rev() {
                if pos.is_none() {
                    entries.insert(
                        first,
                        json!({"uid":dep,"version":selected,"dependencyOnly":true}),
                    );
                }
            }
        };
        let lwjgl = ["org.lwjgl", "org.lwjgl3"]
            .into_iter()
            .find(|uid| required.contains_key(*uid));
        entries.retain(|entry| {
            if entry["dependencyOnly"] == true
                && matches!(text(&entry["uid"]), "org.lwjgl" | "org.lwjgl3")
                && lwjgl.is_some_and(|current| entry["uid"] != current)
                && !required.contains_key(text(&entry["uid"]))
                && !path
                    .join(format!("patches/{}.json", text(&entry["uid"])))
                    .is_file()
            {
                return false;
            }
            if entry["dependencyOnly"] == true && !loaded.contains_key(text(&entry["uid"])) {
                return false;
            }
            entry["dependencyOnly"] != true
                || entry["cachedVolatile"] != true
                || required.contains_key(text(&entry["uid"]))
        });
        let mut components = Vec::new();
        for entry in entries.iter().filter(|v| enabled(v)) {
            let uid = text(&entry["uid"]);
            components.push(loaded.remove(uid).ok_or("Failed to resolve component.")?);
        }
        Ok(components)
    }

    pub fn instances_versions_catalog(
        &self,
        (uid, refresh): (String, bool),
    ) -> Reply<super::ComponentCatalog> {
        let id = self.editor_id()?;
        let path = self.instance(id)?;
        let uid = uid.as_str();
        let manifest = read_profile(&path)?;
        let mc = minecraft_component(&manifest)
            .filter(|mc| !stored_version(mc).is_empty())
            .ok_or("The instance has no Minecraft version.")?;
        let base = stored_version(mc);
        let rows = array(&manifest["components"]);
        let installed = rows.iter().any(|v| v["uid"] == uid);
        if (!installed
            && uid != "net.minecraft"
            && !super::LOADERS.iter().any(|(loader, _)| *loader == uid))
            || !super::loader_supported(uid, base)
        {
            return Err(
                "This component has no version catalog for the current Minecraft version.".into(),
            );
        }
        let mut result = super::ComponentCatalog {
            choices: self.component_catalog(uid, base, refresh)?,
            recommended_for_minecraft: None,
        };
        if matches!(uid, "org.lwjgl" | "org.lwjgl3") {
            let metadata;
            let requirements = if let Some(cached) = mc.get("cachedRequires") {
                array(cached)
            } else {
                metadata = self
                    .component_data(&path, mc, true, &|| self.stopping())
                    .unwrap_or(Value::Null);
                array(&metadata["requires"])
            };
            if let Some(req) = requirements.iter().find(|req| req["uid"] == uid) {
                let suggested = requirement_version(req);
                if result.choices.iter().any(|v| v.version == suggested) {
                    result.recommended_for_minecraft = Some(suggested.to_owned());
                }
            }
        }
        if self.instance(id)? != path || read_profile(&path)? != manifest {
            return Err("The instance changed while loading versions.".into());
        }
        Ok(result)
    }
}

fn path_for_list(engine: &Engine, uid: &str) -> std::path::PathBuf {
    engine.data.join("meta").join(uid).join("index.json")
}

#[test]
fn cached_profile_rejects_changes_even_when_no_write_is_needed() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let path = engine.data.join("instances/Fixture");
    let meta = engine.data.join("meta/net.minecraft");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::create_dir_all(&meta).unwrap();
    let file = path.join("mmc-pack.json");
    let mc = json!({"uid":"net.minecraft","version":"1.21.1"});
    std::fs::write(
        meta.join("1.21.1.json"),
        json!({"formatVersion":1,"uid":"net.minecraft","version":"1.21.1"}).to_string(),
    )
    .unwrap();
    std::fs::write(
        &file,
        json!({"formatVersion":1,"components":[mc]}).to_string(),
    )
    .unwrap();
    let cached = engine.resolve_profile(&path, true).unwrap();
    assert_eq!(engine.resolve_profile(&path, true).unwrap(), cached);
    let edit = br#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1"}]}"#;
    let calls = std::cell::Cell::new(0);
    let result = engine.profile_cancellable(&path, true, &|| {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            std::fs::write(&file, edit).unwrap();
        }
        false
    });
    assert!(matches!(result, Err(message) if message.contains("changed while reloading")));
    assert_eq!(std::fs::read(&file).unwrap(), edit);
}

#[test]
fn reload_respects_an_identical_profile_replacement() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().canonicalize().unwrap();
    let file = path.join("mmc-pack.json");
    let bytes = br#"{"formatVersion":1,"components":[]}"#;
    std::fs::write(&file, bytes).unwrap();
    let (engine, _) = Engine::open(path.join("data"), path.clone()).unwrap();
    let overrides = OverrideRevisions::capture(&engine, &path, &[], &|| false).unwrap();
    let (original, mut manifest) = profile_snapshot(&path).unwrap();
    manifest["components"] = json!([{"uid":"net.minecraft","version":"1.21.1"}]);
    let replacement = path.join("replacement.json");
    std::fs::write(&replacement, bytes).unwrap();
    let identity = crate::library::identity(&replacement.metadata().unwrap());
    std::fs::rename(&replacement, &file).unwrap();
    assert!(original.check().is_err());
    assert!(original.save(&manifest, &overrides).is_err());
    assert_eq!(
        crate::library::identity(&file.metadata().unwrap()),
        identity
    );
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert!(std::fs::read_dir(path).unwrap().all(|item| {
        !item
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".sheep-document-")
    }));
}

#[test]
fn resolving_never_overwrites_an_external_prelaunch_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("mmc-pack.json");
    let old = br#"{"formatVersion":1,"components":[]}"#;
    let user = br#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"}]}"#;
    std::fs::write(&file, old).unwrap();
    let (engine, _) = Engine::open(tmp.path().join("data"), tmp.path().into()).unwrap();
    let overrides = OverrideRevisions::capture(&engine, tmp.path(), &[], &|| false).unwrap();
    let (original, mut manifest) = profile_snapshot(tmp.path()).unwrap();
    std::fs::write(&file, user).unwrap();
    manifest["components"] = json!([{"uid":"net.minecraft","version":"1.20.1"}]);
    assert!(
        original
            .save(&manifest, &overrides)
            .unwrap_err()
            .contains("changed while reloading")
    );
    assert_eq!(std::fs::read(&file).unwrap(), user);
    let (updated, _) = profile_snapshot(tmp.path()).unwrap();
    updated.save(&manifest, &overrides).unwrap();
    assert_eq!(document(&file).unwrap(), manifest);
}

#[test]
fn automatic_dependencies_follow_new_minecraft_and_keep_explicit_patches() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let path = engine.data.join("instances/Fixture");
    std::fs::create_dir_all(path.join("patches")).unwrap();
    let file = path.join("mmc-pack.json");
    let mc = json!({"formatVersion":1,"uid":"net.minecraft","version":"1.21.1","requires":[{"uid":"org.lwjgl3","suggests":"3.3.3"}]});
    let loader = json!({"formatVersion":1,"uid":"net.fabricmc.fabric-loader","version":"1","requires":[{"uid":"net.fabricmc.intermediary"}]});
    for metadata in [
        mc,
        loader,
        json!({"formatVersion":1,"uid":"org.lwjgl3","version":"3.3.3"}),
        json!({"formatVersion":1,"uid":"org.lwjgl3","version":"3.2.0"}),
        json!({"formatVersion":1,"uid":"net.fabricmc.intermediary","version":"1.21.1"}),
        json!({"formatVersion":1,"uid":"net.fabricmc.intermediary","version":"1.19.4"}),
    ] {
        let folder = engine.data.join("meta").join(text(&metadata["uid"]));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join(format!("{}.json", text(&metadata["version"]))),
            metadata.to_string(),
        )
        .unwrap();
    }
    let profile = json!({"formatVersion":1,"components":[{"uid":"org.lwjgl3","version":"3.2.0","dependencyOnly":true},{"uid":"net.minecraft","version":"1.21.1","cachedVersion":"1.19.4","important":true},{"uid":"net.fabricmc.intermediary","version":"1.19.4","dependencyOnly":true},{"uid":"net.fabricmc.fabric-loader","version":"1"}]});
    std::fs::write(&file, profile.to_string()).unwrap();
    let updated = engine.resolve_profile(&path, true).unwrap();
    assert_eq!(updated["components"][0]["version"], "3.3.3");
    assert_eq!(updated["components"][2]["version"], "1.21.1");
    assert_eq!(engine.resolve_profile(&path, true).unwrap(), updated);
    let mut manual = updated;
    manual["components"][0]["version"] = json!("3.2.0");
    std::fs::write(&file, manual.to_string()).unwrap();
    let same_mc = engine.resolve_profile(&path, true).unwrap();
    assert_eq!(same_mc["components"][0]["version"], "3.2.0");
    std::fs::write(&file, profile.to_string()).unwrap();
    std::fs::write(
        path.join("patches/org.lwjgl3.json"),
        json!({"formatVersion":1,"uid":"org.lwjgl3","version":"3.2.0"}).to_string(),
    )
    .unwrap();
    let updated = engine.resolve_profile(&path, true).unwrap();
    assert_eq!(updated["components"][0]["version"], "3.2.0");
    assert_eq!(updated["components"][2]["version"], "1.21.1");
}

#[test]
fn dependency_versions_compare_numeric_sections_and_prereleases() {
    for (older, newer) in [
        ("1.9", "1.10"),
        ("1.10-pre2", "1.10-pre10"),
        ("1.10-rc1", "1.10"),
        ("1.10 Pre-Release 1", "1.10"),
        ("1.0.2", "1.0.2.1"),
        ("9.99999999999999999999", "9.100000000000000000000"),
    ] {
        assert_eq!(Profile::compare_versions(older, newer), Ordering::Less);
        assert_eq!(Profile::compare_versions(newer, older), Ordering::Greater);
    }
    assert_eq!(
        Profile::compare_versions("1.010+build.99", "1.10+build.1"),
        Ordering::Equal
    );
}

#[test]
fn requirements_are_merged_before_loading_and_conflicts_leave_the_profile_untouched() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let path = engine.data.join("instances/Fixture");
    std::fs::create_dir_all(path.join("patches")).unwrap();
    let file = path.join("mmc-pack.json");
    let original = json!({"formatVersion":1,"components":[
        {"uid":"net.minecraft","version":"1.21.1","important":true},
        {"uid":"qa.first","version":"1"},
        {"uid":"qa.second","version":"1"}
    ]});
    std::fs::write(&file, original.to_string()).unwrap();
    let patch = |uid: &str, requires: Value| {
        std::fs::write(
            path.join(format!("patches/{uid}.json")),
            json!({"uid":uid,"version":"1","requires":requires}).to_string(),
        )
        .unwrap();
    };
    patch(
        "net.minecraft",
        json!([{"uid":"qa.shared","suggests":"1.9"}]),
    );
    patch(
        "qa.first",
        json!([{"uid":"qa.shared","suggests":"1.10"},{"uid":"qa.exact","suggests":"9"}]),
    );
    patch(
        "qa.second",
        json!([{"uid":"qa.shared","suggests":"1.10-rc1"},{"uid":"qa.exact","equals":"2"}]),
    );
    for (uid, version) in [("qa.shared", "1.10"), ("qa.exact", "2")] {
        let folder = engine.data.join("meta").join(uid);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join(format!("{version}.json")),
            json!({"formatVersion":1,"uid":uid,"version":version}).to_string(),
        )
        .unwrap();
    }
    let resolved = engine.resolve_profile(&path, true).unwrap();
    let components = array(&resolved["components"]);
    assert_eq!(components[0]["uid"], "qa.shared");
    assert_eq!(components[0]["version"], "1.10");
    assert_eq!(components[1]["uid"], "net.minecraft");
    assert_eq!(components[2]["uid"], "qa.exact");
    assert_eq!(components[2]["version"], "2");
    assert_eq!(engine.resolve_profile(&path, true).unwrap(), resolved);

    let saved = std::fs::read(&file).unwrap();
    patch("qa.first", json!([{"uid":"qa.exact","equals":"3"}]));
    assert_eq!(
        engine.resolve_profile(&path, true).unwrap_err(),
        "Conflicting requirements detected during dependency checking!"
    );
    assert_eq!(std::fs::read(&file).unwrap(), saved);
    assert_eq!(
        engine.profile_data(&path, true, &|| true).unwrap_err(),
        "Aborted"
    );
    assert_eq!(std::fs::read(&file).unwrap(), saved);
}

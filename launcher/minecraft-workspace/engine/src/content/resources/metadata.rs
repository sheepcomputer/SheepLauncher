use super::{Resource, enabled_name, pack_format::PackFormat};
use crate::content::ResourceDetails;
use crate::content::{names, read_bounded, read_file, regular, revision, valid_name};
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use std::{
    io::Read,
    path::{Path, PathBuf},
};
use zip::ZipArchive;

pub(crate) fn sort_game_versions(versions: &mut Vec<String>) {
    versions.retain(|version| !version.is_empty());
    versions.sort_by(|left, right| {
        crate::metadata::Profile::compare_versions(left, right)
            .then_with(|| left.encode_utf16().cmp(right.encode_utf16()))
    });
    versions.dedup();
}

pub(crate) struct Index {
    pub hash: String,
    pub hash_format: String,
    pub path: PathBuf,
    pub revision: String,
    pub filename: String,
    pub project: String,
    pub file_id: String,
    pub curseforge: bool,
    pub locked: bool,
    pub name: String,
    pub version: String,
    pub minecraft: Vec<String>,
    pub loaders: Vec<String>,
    pub side: String,
    pub release: String,
    pub required: Vec<String>,
}

fn read_index(path: PathBuf) -> Option<Index> {
    let meta = path.symlink_metadata().ok()?;
    if !regular(&meta) {
        return None;
    }
    let raw = read_bounded(&path, 1024 * 1024).ok()?;
    let data = std::str::from_utf8(&raw)
        .ok()?
        .parse::<toml::Table>()
        .ok()?;
    if revision(&path.symlink_metadata().ok()?) != revision(&meta) {
        return None;
    }
    let string = |key: &str| {
        data.get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let list = |key: &str| {
        data.get(key)
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(toml::Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    let filename = string("filename");
    if !valid_name(&filename) || !data.get("download")?.is_table() {
        return None;
    }
    let updates = data.get("update")?;
    let (curseforge, project, file_id) = if let Some(entry) = updates.get("modrinth") {
        (
            false,
            entry.get("mod-id")?.as_str()?.to_owned(),
            entry
                .get("version")
                .and_then(toml::Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        )
    } else {
        let entry = updates.get("curseforge")?;
        (
            true,
            entry.get("project-id")?.as_integer()?.to_string(),
            entry
                .get("file-id")
                .and_then(toml::Value::as_integer)
                .map(|id| id.to_string())
                .unwrap_or_default(),
        )
    };
    if project.is_empty() {
        return None;
    }
    let download = data.get("download")?;
    let field = |key: &str| {
        download
            .get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let mut minecraft = list("x-prismlauncher-mc-versions");
    sort_game_versions(&mut minecraft);
    Some(Index {
        hash: field("hash"),
        hash_format: field("hash-format"),
        path,
        revision: revision(&meta),
        filename,
        project,
        file_id,
        curseforge,
        locked: data
            .get("x-prismlauncher-lock-update")
            .and_then(toml::Value::as_bool)
            .unwrap_or_default(),
        name: string("name"),
        version: string("x-prismlauncher-version-number"),
        minecraft,
        loaders: list("x-prismlauncher-loaders"),
        side: string("side"),
        release: string("x-prismlauncher-release-type"),
        required: data
            .get("x-prismlauncher-dependencies")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter(|entry| {
                entry
                    .get("type")
                    .and_then(toml::Value::as_str)
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("required"))
            })
            .filter_map(|entry| entry.get("addonId")?.as_str().map(str::to_owned))
            .collect(),
    })
}

pub(crate) fn indexes(location: &Path, section: &str, strict: bool) -> Result<Vec<Index>, String> {
    let mut entries = Vec::new();
    let mut folders = vec![location.join(".index")];
    if section == "shaderpacks" {
        folders.push(location.to_owned());
    }
    for folder in folders {
        if folder.is_symlink() || (folder.exists() && !folder.is_dir()) {
            if strict {
                return Err(if section == "resourcepacks" {
                    "Could not open the resource pack metadata folder."
                } else {
                    "Could not open the update metadata folder."
                }
                .into());
            }
            continue;
        }
        for name in names(&folder)? {
            if valid_name(&name)
                && name.ends_with(".pw.toml")
                && let Some(entry) = read_index(folder.join(name))
            {
                entries.push(entry);
            }
        }
    }
    Ok(entries)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

pub(super) fn without_controls(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}

pub(super) fn display(input: &str, max: usize) -> String {
    let value = without_controls(input);
    if value.encode_utf16().count() <= max {
        return value;
    }
    let mut remaining = max - 1;
    let mut result = String::new();
    for c in value.chars() {
        if remaining < c.len_utf16() {
            break;
        }
        remaining -= c.len_utf16();
        result.push(c);
    }
    result.push('…');
    result
}

fn description(value: &Value, depth: usize) -> String {
    if depth > 32 {
        return String::new();
    }
    if let Some(s) = value.as_str() {
        return display(s, 2048);
    }
    let mut result = String::new();
    if let Some(array) = value.as_array() {
        for item in array {
            if result.encode_utf16().count() > 2048 {
                break;
            }
            result.push_str(&description(item, depth + 1));
        }
    } else if value.is_object() {
        result = description(&value["text"], depth + 1);
        result.push_str(&description(&value["extra"], depth + 1));
    } else if value.is_number() || value.is_boolean() {
        result = value.to_string();
    }
    result
}

fn image(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_height = Some(1024);
    limits.max_image_width = Some(1024);
    limits.max_alloc = Some(8 * 1024 * 1024);
    reader.limits(limits);
    let icon = reader
        .decode()
        .ok()?
        .resize(32, 32, image::imageops::FilterType::Lanczos3);
    crate::icons::encode(&icon, image::ImageFormat::Png).ok()
}

fn read_archive(path: &Path, name: &str) -> Option<Vec<u8>> {
    let limit = if name.ends_with(".png") {
        512 * 1024
    } else {
        1024 * 1024
    };
    if path.is_dir() {
        let relative = Path::new(name);
        let parent = crate::content::folder(path, relative.parent()?, false).ok()?;
        return read_bounded(&parent.join(relative.file_name()?), limit).ok();
    }
    let mut archive = ZipArchive::new(read_file(path, 512 * 1024 * 1024).ok()?).ok()?;
    let entry = crate::zip_entry::by_name(&mut archive, name).ok()?;
    if !entry.is_file() || entry.is_symlink() || entry.size() > limit as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    entry.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

fn manifest_version(bytes: &[u8]) -> String {
    let manifest = String::from_utf8_lossy(bytes);
    let version = manifest
        .lines()
        .find_map(|line| {
            let (field, value) = line.split_once(':')?;
            field
                .eq_ignore_ascii_case("Implementation-Version")
                .then_some(value.trim())
        })
        .unwrap_or_default();
    if version.is_empty() || version.contains("task ':jar' property 'archiveVersion'") {
        "NONE".into()
    } else {
        version.to_owned()
    }
}

fn legacy_dependencies(info: &Value) -> impl Iterator<Item = String> + '_ {
    info.get("requiredMods")
        .or_else(|| info.get("dependencies"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|dependency| {
            let id = dependency.split_once(':').map_or(dependency, |(_, id)| id);
            let id = id.split('@').next()?.trim();
            let id = id.strip_prefix("mod_").unwrap_or(id);
            (!matches!(id, "" | "MinecraftForge" | "Forge")).then(|| id.to_owned())
        })
}

fn forge_properties(resource: &mut Resource, bytes: &[u8]) {
    resource.mod_id = "Forge".into();
    resource.name = "Minecraft Forge".into();
    resource.loaders = "forge".into();
    resource.homepage = "http://www.minecraftforge.net/forum/".into();
    let Ok(properties) = std::str::from_utf8(bytes) else {
        return;
    };
    let mut values = ["0"; 4];
    for line in properties.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let index = match key.trim() {
            "forge.major.number" => 0,
            "forge.minor.number" => 1,
            "forge.revision.number" => 2,
            "forge.build.number" => 3,
            _ => continue,
        };
        let value = value.trim();
        if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
            values[index] = value;
        }
    }
    resource.version = values.join(".");
}

pub(crate) fn nil_descriptor(name: &str) -> Option<&str> {
    let id = name.strip_suffix(".nilmod.css")?;
    (id.split('/').all(valid_name) && id.rsplit('/').next() != Some("nilloader")).then_some(id)
}

fn nil_metadata(resource: &mut Resource, id: &str, bytes: &[u8]) {
    use regex::Regex;
    use std::sync::LazyLock;
    static BODY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@nilmod\s*\{([^}]*)\}").unwrap());
    static FIELD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?:^|;)\s*(name|description|version|authors)\s*:\s*(?:"([^"]*)"|'([^']*)'|([^;\s]+))"#).unwrap()
    });
    resource.mod_id = id.to_owned();
    resource.version = "?".into();
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    for body in BODY.captures_iter(text) {
        for field in FIELD.captures_iter(&body[1]) {
            let value = (2..=4).find_map(|n| field.get(n)).unwrap().as_str();
            match &field[1] {
                "name" => resource.name = value.to_owned(),
                "description" => resource.description = value.to_owned(),
                "version" => resource.version = value.to_owned(),
                "authors" => resource.authors = vec![value.to_owned()],
                _ => {}
            }
        }
    }
}

fn forge_homepage(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() || raw.contains("://") {
        return raw.to_owned();
    }
    let host = raw.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.contains(['@', '\\']) || raw.chars().any(char::is_control) {
        return String::new();
    }
    let candidate = format!("http://{raw}");
    if url::Url::parse(&candidate)
        .is_ok_and(|url| url.has_host() && url.username().is_empty() && url.password().is_none())
    {
        candidate
    } else {
        String::new()
    }
}

fn json_mod(resource: &mut Resource, kind: &str, bytes: &[u8]) -> Option<String> {
    let data = serde_json::from_slice::<Value>(bytes).ok()?;
    let data = if kind == "forge" {
        data.get("modlist")
            .or_else(|| data.get("modList"))
            .unwrap_or(&data)
    } else {
        &data
    };
    let data = if data.is_array() { &data[0] } else { data };
    if !data.is_object() || (kind == "quilt" && data["schema_version"] != 1) {
        return None;
    }
    let info = if kind == "quilt" {
        &data["quilt_loader"]
    } else {
        data
    };
    let metadata = if kind == "quilt" {
        &info["metadata"]
    } else {
        info
    };
    resource.mod_id = text(&info["id"]);
    if resource.mod_id.is_empty() {
        resource.mod_id = text(&info["modid"]);
    }
    if kind == "forge"
        && let Some(id) = resource.mod_id.strip_prefix("mod_")
    {
        resource.mod_id = id.to_owned();
    }
    resource.name = text(&metadata["name"]);
    if kind == "liteloader" && resource.mod_id.is_empty() {
        resource.mod_id.clone_from(&resource.name);
    }
    if resource.mod_id.trim().is_empty() {
        return None;
    }
    // A missing or placeholder Forge name falls back to the index or
    // filename. Fabric and Quilt use the mod ID as their default name.
    if kind == "forge" && resource.name == "Example Mod" {
        resource.name.clear();
    } else if kind != "forge" && resource.name.is_empty() {
        resource.name = resource.mod_id.clone();
    }
    resource.version = text(&info["version"]);
    if kind == "liteloader" && resource.version.is_empty() {
        resource.version = text(&info["revision"]);
    }
    resource.description = text(&metadata["description"]);
    resource.license = text(&metadata["license"]);
    resource.homepage = text(&metadata["contact"]["homepage"]);
    if resource.homepage.is_empty() {
        resource.homepage = text(&metadata["url"]);
    }
    if kind == "forge" {
        resource.homepage = forge_homepage(&resource.homepage);
    }
    let authors = if kind == "forge"
        && metadata["authorList"]
            .as_array()
            .is_some_and(|list| !list.is_empty())
    {
        &metadata["authorList"]
    } else {
        &metadata["authors"]
    };
    resource.authors = authors
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| {
            v.as_str()
                .unwrap_or_else(|| v["name"].as_str().unwrap_or_default())
                .to_owned()
        })
        .collect();
    if let Some(contributors) = metadata["contributors"].as_object() {
        resource.authors = contributors.keys().cloned().collect();
    }
    if kind == "liteloader"
        && resource.authors.is_empty()
        && let Some(author) = metadata["author"]
            .as_str()
            .filter(|author| !author.is_empty())
    {
        resource.authors.push(author.to_owned());
    }
    if kind == "forge" {
        resource.requires.extend(legacy_dependencies(info));
    }
    let depends = if kind == "quilt" {
        data.get("depends").unwrap_or(&info["depends"])
    } else {
        &info["depends"]
    };
    if let Some(values) = depends.as_object() {
        resource.requires.extend(
            values
                .keys()
                .filter(|key| {
                    !matches!(key.as_str(), "minecraft" | "java" | "fabricloader")
                        && !key.starts_with("fabric-")
                })
                .cloned(),
        );
    } else if let Some(values) = depends.as_array() {
        resource.requires.extend(
            values
                .iter()
                .filter(|value| value["optional"] != true)
                .filter_map(|v| v.as_str().or_else(|| v["id"].as_str()))
                .filter(|id| *id != "minecraft" && !id.starts_with("quilt_"))
                .map(str::to_owned),
        );
    }
    resource.loaders = kind.to_owned();
    resource.side = text(&info["environment"]);
    let mut icon = metadata["icon"]
        .as_str()
        .or_else(|| {
            let icons = metadata["icon"].as_object()?;
            icons
                .iter()
                .filter_map(|(key, path)| {
                    let width = key.split('x').next()?.parse::<u32>().ok()?;
                    (width > 0).then_some((width, path.as_str()?))
                })
                .max_by_key(|(width, _)| *width)
                .map(|(_, path)| path)
                .or_else(|| icons.values().find_map(Value::as_str))
        })
        .unwrap_or_default()
        .to_owned();
    if kind == "forge" && icon.is_empty() {
        icon = text(&metadata["logoFile"]);
    }
    Some(icon)
}

fn toml_mod(resource: &mut Resource, kind: &str, bytes: &[u8]) -> Option<String> {
    let data = std::str::from_utf8(bytes)
        .ok()?
        .parse::<toml::Table>()
        .ok()?;
    let first = data.get("mods")?.as_array()?.first()?;
    let field = |key: &str| {
        first
            .get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let optional = |key: &str| {
        data.get(key)
            .and_then(toml::Value::as_str)
            .map_or_else(|| field(key), str::to_owned)
    };
    resource.mod_id = field("modId");
    if resource.mod_id.trim().is_empty() {
        return None;
    }
    resource.name = field("displayName");
    resource.version = field("version");
    resource.description = field("description");
    resource.homepage = forge_homepage(&optional("displayURL"));
    let icon = optional("logoFile");
    resource.license = optional("license");
    let authors = optional("authors");
    if !authors.is_empty() {
        resource.authors = authors.split(',').map(|s| s.trim().to_owned()).collect();
    }
    if let Some(deps) = data.get("dependencies").and_then(|value| {
        value.as_array().or_else(|| {
            let table = value.as_table()?;
            table
                .get(&resource.mod_id)
                .or_else(|| table.values().next())?
                .as_array()
        })
    }) {
        resource.requires.extend(
            deps.iter()
                .filter(|v| {
                    v.get("mandatory").and_then(toml::Value::as_bool) == Some(true)
                        || v.get("type").and_then(toml::Value::as_str) == Some("required")
                })
                .filter_map(|v| v.get("modId")?.as_str())
                .filter(|v| !matches!(*v, "" | "minecraft" | "forge" | "neoforge"))
                .map(str::to_owned),
        );
    }
    resource.loaders = kind.to_owned();
    Some(icon)
}

fn mod_info(resource: &mut Resource, path: &Path) -> Option<()> {
    let file = read_file(path, 512 * 1024 * 1024).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;
    if archive.len() > 100_000 {
        return None;
    }
    let descriptors = archive
        .file_names()
        .flatten()
        .filter(|name| {
            matches!(
                name.as_ref(),
                "fabric.mod.json"
                    | "quilt.mod.json"
                    | "mcmod.info"
                    | "litemod.json"
                    | "META-INF/mods.toml"
                    | "META-INF/neoforge.mods.toml"
                    | "forgeversion.properties"
                    | "META-INF/nil/mappings.json"
            ) || name.eq_ignore_ascii_case("META-INF/MANIFEST.MF")
                || nil_descriptor(name).is_some()
        })
        .map(|name| name.into_owned())
        .collect::<Vec<_>>();
    let marker = archive
        .index_for_name("META-INF/nil/mappings.json")
        .and_then(|index| archive.by_index_data(index).ok())
        .is_some_and(|entry| entry.is_file() && !entry.is_symlink() && entry.size() <= 1024 * 1024);
    let mut get = |name: &str| -> Option<Vec<u8>> {
        let entry = crate::zip_entry::by_name(&mut archive, name).ok()?;
        if !entry.is_file() || entry.is_symlink() || entry.size() > 1024 * 1024 {
            return None;
        }
        let mut data = Vec::new();
        entry.take(1024 * 1024 + 1).read_to_end(&mut data).ok()?;
        (data.len() <= 1024 * 1024).then_some(data)
    };
    let mut manifest = None;
    let mut nil = None;
    let mut mappings = false;
    let mut parsed: Option<(Resource, String)> = None;
    for name in descriptors {
        if name.eq_ignore_ascii_case("META-INF/MANIFEST.MF") {
            manifest = get(&name).map(|bytes| manifest_version(&bytes));
            if let Some((pending, _)) = &mut parsed
                && let Some(version) = manifest.take()
            {
                pending.version = version;
                break;
            }
            continue;
        }
        if name == "META-INF/nil/mappings.json" {
            mappings = marker;
        } else if marker && nil_descriptor(&name).is_some() {
            nil = Some(name);
        } else {
            let Some(bytes) = get(&name) else { continue };
            let mut candidate = Resource::default();
            let icon = match name.as_str() {
                "fabric.mod.json" => json_mod(&mut candidate, "fabric", &bytes),
                "quilt.mod.json" => json_mod(&mut candidate, "quilt", &bytes),
                "mcmod.info" => json_mod(&mut candidate, "forge", &bytes),
                "litemod.json" => json_mod(&mut candidate, "liteloader", &bytes),
                "META-INF/mods.toml" => toml_mod(&mut candidate, "forge", &bytes),
                "META-INF/neoforge.mods.toml" => toml_mod(&mut candidate, "neoforge", &bytes),
                "forgeversion.properties" => {
                    forge_properties(&mut candidate, &bytes);
                    Some(String::new())
                }
                _ => None,
            };
            let Some(icon) = icon else { continue };
            let pending = matches!(
                name.as_str(),
                "META-INF/mods.toml" | "META-INF/neoforge.mods.toml"
            ) && candidate.version == "${file.jarVersion}";
            let waiting = pending && manifest.is_none();
            if pending && let Some(version) = manifest.take() {
                candidate.version = version;
            }
            parsed = Some((candidate, icon));
            if !waiting {
                break;
            }
        }
        if mappings
            && let Some(path) = &nil
            && let Some(id) = nil_descriptor(path)
            && let Some(bytes) = get(path)
        {
            let mut candidate = Resource::default();
            nil_metadata(&mut candidate, id, &bytes);
            parsed = Some((candidate, String::new()));
            break;
        }
    }
    let (mut details, icon) = parsed?;
    if !icon.is_empty() && !icon.starts_with('/') && !icon.contains("..") {
        details.icon = get(&icon).and_then(|bytes| image(&bytes));
    }
    *resource = Resource {
        id: std::mem::take(&mut resource.id),
        revision: std::mem::take(&mut resource.revision),
        metadata_revision: std::mem::take(&mut resource.metadata_revision),
        identity: resource.identity,
        ..details
    };
    Some(())
}

pub(super) fn inspect(
    resource: &mut Resource,
    section: &str,
    location: &Path,
    index: Option<&Index>,
    version: &str,
) {
    let path = location.join(&resource.id);
    if !resource.directory && crate::content::MODS.contains(&section) {
        mod_info(resource, &path);
    } else if section == "texturepacks" {
        resource.description = read_archive(&path, "pack.txt")
            .map(|v| String::from_utf8_lossy(&v).into_owned())
            .unwrap_or_default();
    } else if matches!(section, "resourcepacks" | "datapacks")
        && let Some(raw) = read_archive(&path, "pack.mcmeta")
        && let Ok(data) = serde_json::from_slice::<Value>(&raw)
    {
        resource.description = description(&data["pack"]["description"], 0);
        resource.format = PackFormat::parse(&data["pack"]);
    }
    if matches!(section, "resourcepacks" | "datapacks" | "texturepacks") {
        resource.icon = read_archive(&path, "pack.png")
            .filter(|v| v.starts_with(b"\x89PNG\r\n\x1a\n"))
            .and_then(|v| image(&v));
    }
    if let Some(index) = index {
        if resource.name.is_empty() {
            resource.name = index.name.clone();
        }
        if resource.version.is_empty() {
            resource.version = index.version.clone();
        }
        resource.provider = if index.curseforge {
            "CurseForge"
        } else {
            "Modrinth"
        }
        .into();
        resource.locked = index.locked;
        resource.supported = index.minecraft.join(", ");
        resource.loaders = index.loaders.join(", ");
        resource.side = index.side.clone();
        resource.release = index.release.clone();
        if !index.curseforge
            && index
                .project
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            let kind = match section {
                "resourcepacks" | "texturepacks" => "resourcepack",
                "shaderpacks" => "shader",
                "datapacks" => "datapack",
                _ => "mod",
            };
            resource.homepage = format!("https://modrinth.com/{kind}/{}", index.project);
        }
        if !version.is_empty()
            && !index.minecraft.is_empty()
            && !index.minecraft.iter().any(|v| v == version)
        {
            resource.issue = display(
                &format!(
                    "Minecraft {version} · Not marked as compatible with the instance's game version."
                ),
                2048,
            );
        }
    }
    if resource.homepage.encode_utf16().count() > 8192 {
        resource.homepage.clear();
    }
}

pub(super) fn limit_display(resource: &mut Resource) {
    if resource.name.is_empty() {
        resource.name = enabled_name(&resource.id).to_owned();
    }
    resource.name = display(&resource.name, 256);
    resource.description = display(&resource.description, 2048);
    resource.version = display(&resource.version, 256);
    resource.license = display(&resource.license, 256);
    resource.issue = display(&resource.issue, 2048);
}

pub(super) fn details(resource: &Resource) -> ResourceDetails {
    let value = |text: &str| (!text.trim().is_empty()).then(|| text.to_owned());
    ResourceDetails {
        authors: value(&resource.authors.join(", ")),
        description: value(&resource.description),
        license: value(&resource.license),
        version: value(&resource.version),
        provider: value(&resource.provider),
        homepage: value(&resource.homepage),
        pack_format: resource.format.and_then(PackFormat::numeric),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn mod_file(entries: &[(&str, &[u8])]) -> Resource {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("fixture.jar.disabled");
        let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, bytes) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        let mut item = Resource {
            id: "fixture.jar.disabled".into(),
            ..Default::default()
        };
        inspect(&mut item, "mods", root.path(), None, "");
        limit_display(&mut item);
        item
    }

    #[test]
    fn multi_size_fabric_and_quilt_icons_use_the_largest_numeric_dimension() {
        let solid = |width, color| {
            let icon = image::RgbImage::from_pixel(width, width, image::Rgb(color));
            crate::icons::encode(&icon.into(), image::ImageFormat::Png).unwrap()
        };
        let small = solid(16, [255, 0, 0]);
        let large = solid(128, [0, 255, 0]);
        for (descriptor, data) in [
            (
                "fabric.mod.json",
                json!({"id":"fixture","icon":{"16":"small.png","128":"large.png"}}),
            ),
            (
                "quilt.mod.json",
                json!({"schema_version":1,"quilt_loader":{"id":"fixture","metadata":{
                    "icon":{"16x16":"small.png","128x128":"large.png","other":"small.png"}
                }}}),
            ),
        ] {
            let item = mod_file(&[
                (descriptor, data.to_string().as_bytes()),
                ("small.png", &small),
                ("large.png", &large),
            ]);
            let icon = image::load_from_memory(&item.icon.unwrap())
                .unwrap()
                .to_rgb8();
            assert_eq!(icon.get_pixel(0, 0).0, [0, 255, 0]);
        }
    }

    #[test]
    fn forge_dependencies_require_explicit_positive_flags() {
        let manifest = br#"
authors = "Fixture Author"
license = "MIT"
displayURL = "https://example.invalid"
[[mods]]
modId = "sample"
displayName = "Sample"
version = "1.0"
[[dependencies.sample]]
modId = "base"
mandatory = true
[[dependencies.sample]]
modId = "core"
type = "required"
mandatory = false
[[dependencies.sample]]
modId = "forbidden"
type = "incompatible"
[[dependencies.sample]]
modId = "discouraged"
type = "discouraged"
[[dependencies.sample]]
modId = "optional"
type = "optional"
[[dependencies.sample]]
modId = "unmarked"
[[dependencies.sample]]
modId = "false"
mandatory = false
[[dependencies.sample]]
modId = "bad"
mandatory = "true"
[[dependencies.sample]]
modId = "minecraft"
mandatory = true
[[dependencies.sample]]
modId = "neoforge"
type = "required"
[[dependencies.other]]
modId = "unrelated"
mandatory = true
"#;
        for (path, loader) in [
            ("META-INF/neoforge.mods.toml", "neoforge"),
            ("META-INF/mods.toml", "forge"),
        ] {
            let item = mod_file(&[(path, manifest)]);
            assert_eq!(item.requires, ["base", "core"]);
            assert_eq!(item.loaders, loader);
            assert_eq!(item.authors, ["Fixture Author"]);
            assert_eq!(item.license, "MIT");
            assert_eq!(item.homepage, "https://example.invalid");
        }
    }

    #[test]
    fn dependency_prompts_only_include_required_mods() {
        let mut child = mod_file(&[(
            "META-INF/neoforge.mods.toml",
            br#"[[mods]]
modId = "child"
[[dependencies.child]]
modId = "core"
type = "required"
[[dependencies.child]]
modId = "forbidden"
type = "incompatible"
[[dependencies.child]]
modId = "discouraged"
type = "discouraged"
"#,
        )]);
        child.id = "child.jar.disabled".into();
        let required = child.requires.clone();
        let mut mods = vec![child];
        for id in ["core", "forbidden", "discouraged"] {
            mods.push(Resource {
                id: format!("{id}.jar.disabled"),
                mod_id: id.to_owned(),
                ..Default::default()
            });
        }
        super::super::resolve_dependencies(&mut mods, &Default::default());
        let enabled = super::super::related(&[&mods[0]], &mods, true);
        assert_eq!(enabled.len(), 1);
        assert_eq!(enabled[0].id, "core.jar.disabled");
        for item in &mut mods {
            item.id = enabled_name(&item.id).to_owned();
        }
        mods[0].requires = required;
        super::super::resolve_dependencies(&mut mods, &Default::default());
        let disabled = super::super::related(&[&mods[1]], &mods, false);
        assert_eq!(disabled.len(), 1);
        assert_eq!(disabled[0].id, "child.jar");
        for item in &mods[2..] {
            assert!(super::super::related(&[item], &mods, false).is_empty());
        }
    }

    #[test]
    fn jar_version_comes_from_a_case_insensitive_manifest_attribute() {
        let mods = br#"[[mods]]
modId = "sample"
version = "${file.jarVersion}"
"#;
        let manifest = b"Manifest-Version: 1.0\r\niMpLeMeNtAtIoN-VeRsIoN: 2.4.1\r\n";
        for entries in [
            [
                ("META-INF/MANIFEST.MF", manifest.as_slice()),
                ("META-INF/mods.toml", mods.as_slice()),
            ],
            [
                ("META-INF/neoforge.mods.toml", mods.as_slice()),
                ("meta-inf/manifest.mf", manifest.as_slice()),
            ],
        ] {
            let item = mod_file(&entries);
            assert_eq!(details(&item).version.as_deref(), Some("2.4.1"));
        }
        let explicit = br#"[[mods]]
modId = "sample"
version = "defined"
"#;
        let item = mod_file(&[
            ("META-INF/mods.toml", explicit),
            ("META-INF/MANIFEST.MF", manifest),
        ]);
        assert_eq!(item.version, "defined");
        for invalid in [
            b"Manifest-Version: 1.0".as_slice(),
            b"Implementation-Version: task ':jar' property 'archiveVersion'".as_slice(),
        ] {
            let item = mod_file(&[
                ("META-INF/mods.toml", mods),
                ("META-INF/MANIFEST.MF", invalid),
            ]);
            assert_eq!(item.version, "NONE");
        }
        let oversized = vec![b'x'; 1024 * 1024 + 1];
        let item = mod_file(&[
            ("META-INF/mods.toml", mods),
            ("META-INF/MANIFEST.MF", &oversized),
        ]);
        assert_eq!(item.version, "${file.jarVersion}");
    }

    #[test]
    fn provisional_forge_descriptors_yield_to_the_next_loader_until_manifest() {
        let forge = (
            "META-INF/mods.toml",
            br#"[[mods]]
modId = "forge"
version = "${file.jarVersion}"
[[dependencies.forge]]
modId = "base"
mandatory = true
"#
            .as_slice(),
        );
        let fabric = (
            "fabric.mod.json",
            br#"{"id":"fabric","version":"2"}"#.as_slice(),
        );
        let manifest = (
            "META-INF/MANIFEST.MF",
            b"Implementation-Version: 1.0".as_slice(),
        );
        let item = mod_file(&[forge, fabric, manifest]);
        assert_eq!(item.mod_id, "fabric");
        assert_eq!(item.version, "2");
        assert!(item.requires.is_empty());
        for entries in [[forge, manifest, fabric], [manifest, forge, fabric]] {
            let item = mod_file(&entries);
            assert_eq!(item.mod_id, "forge");
            assert_eq!(item.version, "1.0");
            assert_eq!(item.requires, ["base"]);
        }
        let item = mod_file(&[forge]);
        assert_eq!(item.version, "${file.jarVersion}");
        assert_eq!(item.requires, ["base"]);
    }

    #[test]
    fn legacy_forge_lists_use_first_mod_and_normalize_dependency_ids() {
        let list = json!([
            {"modid":"mod_sample","name":"Fixture","description":"Sample mod","version":"3.2",
             "authorList":["Author"],"requiredMods":["required-after:mod_base@[1,2)","Forge","mod_MinecraftForge"],"dependencies":["ignored"]},
            {"modid":"other","name":"Other"}
        ]);
        for data in [
            list.clone(),
            json!({"modListVersion":2,"modList":list}),
            json!({"modinfoversion":"2","modlist":list}),
        ] {
            let item = mod_file(&[("mcmod.info", data.to_string().as_bytes())]);
            assert_eq!(item.mod_id, "sample");
            assert_eq!(item.name, "Fixture");
            assert_eq!(item.version, "3.2");
            assert_eq!(item.authors, ["Author"]);
            assert_eq!(item.requires, ["base"]);
        }
        let item = mod_file(&[(
            "mcmod.info",
            br#"{"modList":[{"modid":"child","dependencies":["mod_base@1.0"]}]}"#,
        )]);
        assert_eq!(item.requires, ["base"]);
    }

    #[test]
    fn secondary_descriptors_and_malformed_metadata_are_safe() {
        let item = mod_file(&[
            ("mcmod.info", br#"{"modList":[]}"#),
            (
                "META-INF/mods.toml",
                br#"[[mods]]
modId = "valid"
displayName = "Valid"
"#,
            ),
        ]);
        assert_eq!(item.mod_id, "valid");
        let quilt = mod_file(&[("quilt.mod.json",br#"{"schema_version":1,"quilt_loader":{"id":"quiltmod","version":"1","metadata":{"name":"Quilt mod"}},"depends":["base",{"id":"optional","optional":true},"minecraft","quilt_loader"]}"#)]);
        assert_eq!(quilt.requires, ["base"]);
        let lite = mod_file(&[(
            "litemod.json",
            br#"{"name":"Legacy","revision":"4","author":"Test"}"#,
        )]);
        assert_eq!(lite.mod_id, "Legacy");
        assert_eq!(lite.version, "4");
        assert_eq!(lite.authors, ["Test"]);
        let invalid = mod_file(&[("mcmod.info", b"bad"), ("META-INF/mods.toml", b"invalid")]);
        assert_eq!(invalid.name, "fixture.jar");
        assert!(invalid.requires.is_empty());
        assert!(invalid.version.is_empty());
    }

    #[test]
    fn forge_properties_and_nil_descriptors_are_bounded() {
        let forge = mod_file(&[(
            "forgeversion.properties",
            b"forge.major.number=8\r\nforge.minor.number=9\r\nforge.build.number=27\r\n",
        )]);
        assert_eq!(forge.mod_id, "Forge");
        assert_eq!(forge.name, "Minecraft Forge");
        assert_eq!(forge.version, "8.9.0.27");
        let marker = ("META-INF/nil/mappings.json", b"{}".as_slice());
        let css = (
            "sample.nilmod.css",
            br#"@nilmod {
            name: "Example Nil";
            version: 1.2;
            description: 'Sample description';
            authors: "Fixture author";
        }"#
            .as_slice(),
        );
        let bundled = (
            "nilloader.nilmod.css",
            b"@nilmod { name: Loader; }".as_slice(),
        );
        let nil = mod_file(&[css, marker, bundled]);
        assert_eq!(nil.mod_id, "sample");
        assert_eq!(nil.name, "Example Nil");
        assert_eq!(nil.version, "1.2");
        assert_eq!(nil.description, "Sample description");
        assert_eq!(nil.authors, ["Fixture author"]);
        let missing = mod_file(&[marker, bundled]);
        assert!(missing.mod_id.is_empty());
        let missing = mod_file(&[css]);
        assert!(missing.mod_id.is_empty());
        let large = vec![b'x'; 1024 * 1024 + 1];
        for name in ["forgeversion.properties", "sample.nilmod.css"] {
            let item = mod_file(&[marker, (name, &large)]);
            assert!(item.mod_id.is_empty());
        }
    }
}

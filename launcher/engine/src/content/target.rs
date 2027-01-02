use super::{digest, flag, picker_path, read_file, regular, revision, safe_game, valid_name};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{Engine, Reply};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};
use zip::ZipArchive;

const UNKNOWN: &str = "This file is not a supported Minecraft resource.";
const MAX_DESCRIPTOR: u64 = 1024 * 1024;

fn descriptor_bytes(entry: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    entry
        .take(MAX_DESCRIPTOR + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNKNOWN)?;
    if bytes.len() as u64 > MAX_DESCRIPTOR {
        return Err(UNKNOWN.into());
    }
    Ok(bytes)
}

fn forge_needs_manifest(bytes: &[u8]) -> Option<bool> {
    let data = std::str::from_utf8(bytes)
        .ok()?
        .parse::<toml::Table>()
        .ok()?;
    let item = data.get("mods")?.as_array()?.first()?;
    let id = item.get("modId")?.as_str()?;
    (!id.trim().is_empty())
        .then(|| item.get("version").and_then(toml::Value::as_str) == Some("${file.jarVersion}"))
}

fn json_loader(name: &str, bytes: &[u8]) -> Option<&'static str> {
    let data: Value = serde_json::from_slice(bytes).ok()?;
    let (loader, id) = match name {
        "fabric.mod.json" => ("fabric", data["id"].as_str()?),
        "quilt.mod.json" if data["schema_version"] == 1 => {
            ("quilt", data["quilt_loader"]["id"].as_str()?)
        }
        "mcmod.info" => {
            let list = data
                .get("modlist")
                .or_else(|| data.get("modList"))
                .unwrap_or(&data);
            let id = list.as_array()?.first()?.get("modid")?.as_str()?;
            ("forge", id.strip_prefix("mod_").unwrap_or(id))
        }
        "litemod.json" => ("liteloader", data["name"].as_str()?),
        _ => return None,
    };
    (!id.trim().is_empty()).then_some(loader)
}

fn identify(file: File, lite: bool) -> Result<(&'static str, &'static str, &'static str), String> {
    let mut zip = ZipArchive::new(file).map_err(|_| UNKNOWN)?;
    if zip.len() > 100_000 {
        return Err("The pack contains too many entries or links.".into());
    }
    let mut loader = None;
    let mut pending_forge = None;
    let mut manifest = false;
    let mut nil_mappings = false;
    let mut nil_descriptor = false;
    let mut data = false;
    let mut assets = false;
    let mut shaders = false;
    let mut legacy = false;
    let mut pack = false;
    let mut world = false;
    for index in 0..zip.len() {
        let entry = zip.by_index_data(index).map_err(|_| UNKNOWN)?;
        if entry.is_symlink() {
            return Err("The pack contains too many entries or links.".into());
        }
        if loader.is_some() {
            continue;
        }
        let filename = entry.name().map_err(|_| UNKNOWN)?.into_owned();
        let name = filename.trim_start_matches("./");
        data |= name.starts_with("data/");
        assets |= name.starts_with("assets/");
        shaders |= name.rsplit_once('/').is_some_and(|(folders, _)| {
            folders
                .split('/')
                .any(|part| part.eq_ignore_ascii_case("shaders"))
        });
        if !entry.is_file() {
            continue;
        }
        legacy |= name == "pack.txt";
        world |=
            name == "level.dat" || (name.ends_with("/level.dat") && name.matches('/').count() == 1);
        if entry.size() > MAX_DESCRIPTOR {
            continue;
        }
        let mut descriptor =
            || descriptor_bytes(crate::zip_entry::by_index(&mut zip, index).map_err(|_| UNKNOWN)?);
        match name {
            "litemod.json" if lite => loader = json_loader("litemod.json", &descriptor()?),
            _ if lite => continue,
            "fabric.mod.json" | "quilt.mod.json" | "mcmod.info" => {
                loader = json_loader(name, &descriptor()?);
            }
            "META-INF/mods.toml" | "META-INF/neoforge.mods.toml" => {
                let kind = if name == "META-INF/mods.toml" {
                    "forge"
                } else {
                    "neoforge"
                };
                if let Some(pending) = forge_needs_manifest(&descriptor()?) {
                    if pending && !manifest {
                        pending_forge = Some(kind);
                    } else {
                        loader = Some(kind);
                    }
                }
            }
            "META-INF/MANIFEST.MF" => {
                manifest = true;
                loader = pending_forge;
            }
            "forgeversion.properties" => loader = Some("forge"),
            "pack.mcmeta" => {
                pack = serde_json::from_slice::<Value>(&descriptor()?).is_ok_and(|m| {
                    super::resources::pack_format::PackFormat::parse(&m["pack"]).is_some()
                });
            }
            _ => {
                nil_mappings |= name == "META-INF/nil/mappings.json";
                nil_descriptor |= super::resources::metadata::nil_descriptor(name).is_some();
                if nil_mappings && nil_descriptor {
                    loader = Some("");
                }
            }
        }
    }
    if let Some(loader) = loader.or(pending_forge) {
        Ok(("mods", "mod", loader))
    } else if lite {
        Err(UNKNOWN.into())
    } else if pack && data && !assets {
        Ok(("datapacks", "data pack", ""))
    } else if pack {
        Ok(("resourcepacks", "resource pack", ""))
    } else if legacy {
        Ok(("texturepacks", "texture pack", ""))
    } else if world {
        Ok(("worlds", "world save", ""))
    } else if shaders {
        Ok(("shaderpacks", "shader pack", ""))
    } else {
        Err(UNKNOWN.into())
    }
}

struct ResourceSource {
    path: String,
    revision: String,
    section: &'static str,
}

pub struct ResourceTargets {
    pub name: String,
    pub instances: Vec<TargetInstance>,
}

#[derive(Clone)]
pub struct TargetInstance {
    pub id: String,
    pub name: String,
    pub game_version: String,
    pub compatible: bool,
    pub available: bool,
    identity: String,
    source: Arc<ResourceSource>,
}

impl Engine {
    fn resource_identity(
        &self,
        id: &str,
        instance: &Path,
        section: &str,
    ) -> Result<String, String> {
        if self.running(id)
            || !matches!(
                section,
                "mods" | "worlds" | "resourcepacks" | "texturepacks" | "datapacks" | "shaderpacks"
            )
            || (section == "datapacks"
                && !flag(
                    &self.effective_settings(instance)?,
                    "GlobalDataPacksEnabled",
                ))
        {
            return Ok(String::new());
        }
        let root = instance.linked_snapshot().map_err(|e| e.to_string())?;
        let config = instance
            .join("instance.cfg")
            .linked_snapshot()
            .map_err(|e| e.to_string())?;
        if !regular(&config) {
            return Ok(String::new());
        }
        let game = safe_game(instance)?;
        let dest = self.content_path(instance, section, None, false)?;
        let mut identity = json!([
            instance,
            root.dev().to_string(),
            root.ino().to_string(),
            revision(&config),
            section,
            dest
        ]);
        let parts = identity.as_array_mut().unwrap();
        for path in [game, dest] {
            if let Ok(meta) = path.linked_snapshot() {
                if !meta.is_dir() {
                    return Ok(String::new());
                }
                parts.push(json!(meta.dev().to_string()));
                parts.push(json!(meta.ino().to_string()));
            } else {
                parts.push(json!(false));
            }
        }
        Ok(digest(identity.to_string().as_bytes()))
    }

    pub fn instances_resource_target(&self, input: PathBuf) -> Reply<ResourceTargets> {
        let path = picker_path(input.to_str().unwrap_or_default())
            .map_err(|_| "Choose a supported local resource file.")?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|n| valid_name(n))
            .ok_or("Choose a supported local resource file.")?;
        let error = "The resource must be a readable local file up to 512 MiB.";
        let file = read_file(&path, 512 * 1024 * 1024).map_err(|_| error)?;
        let before = file.snapshot().map_err(|_| error)?;
        if !regular(&before) || before.len() == 0 {
            return Err(error.into());
        }
        let suffix = name.rsplit_once('.').map_or("", |(_, suffix)| suffix);
        if !matches!(
            suffix.to_ascii_lowercase().as_str(),
            "jar" | "zip" | "litemod"
        ) {
            return Err("Choose a local JAR, ZIP or LiteMod file.".into());
        }
        let (section, _, loader) = identify(file, suffix.eq_ignore_ascii_case("litemod"))?;
        let source = revision(&before);
        if path.linked_snapshot().ok().as_ref().map(revision).as_ref() != Some(&source) {
            return Err("The resource changed. Open the file again before importing it.".into());
        }
        let source = Arc::new(ResourceSource {
            path: path.to_str().ok_or(error)?.to_owned(),
            revision: source,
            section,
        });
        let mut choices = Vec::new();
        for (id, path) in self.instance_folders()? {
            let profile = self.local_profile(&path);
            let identity = self
                .resource_identity(&id, &path, section)
                .unwrap_or_default();
            let compatible = match section {
                "mods" if loader.is_empty() => !profile.loaders.is_empty(),
                "mods" => profile.loaders.contains(&loader),
                "resourcepacks" => self.pack_support(&path)?.0,
                "texturepacks" => self.pack_support(&path)?.1,
                _ => true,
            };
            let config = crate::read_config(&path.join("instance.cfg"))?;
            choices.push(TargetInstance {
                id,
                name: config
                    .get("name")
                    .cloned()
                    .unwrap_or_else(|| "Unnamed Instance".into()),
                game_version: profile.version,
                compatible,
                available: !identity.is_empty(),
                identity,
                source: source.clone(),
            });
        }
        Ok(ResourceTargets {
            name: name.to_owned(),
            instances: choices,
        })
    }

    pub fn install_resource(&self, target: TargetInstance) -> Reply<()> {
        let _guard = self.library_mutation()?;
        let instance = self.locked_instance(&target.id)?;
        let source = target.source;
        if target.identity.is_empty()
            || self
                .resource_identity(&target.id, &instance.path, source.section)
                .unwrap_or_default()
                != target.identity
        {
            return Err(
                "The destination changed. Open the resource again and choose an instance.".into(),
            );
        }
        if picker_path(&source.path)
            .ok()
            .and_then(|path| path.linked_snapshot().ok())
            .is_none_or(|meta| !regular(&meta) || source.revision != revision(&meta))
        {
            return Err("The resource changed. Open the file again before importing it.".into());
        }
        let destination = self.content_path(&instance.path, source.section, None, true)?;
        super::files::add_paths(
            self,
            &destination,
            source.section,
            &[&source.path],
            Some(&source.revision),
        )?;
        self.changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn archive(entries: &[(&str, &[u8])]) -> ZipWriter<File> {
        let mut zip = ZipWriter::new(tempfile::tempfile().unwrap());
        for &(name, bytes) in entries {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip
    }

    fn target(
        entries: &[(&str, &[u8])],
    ) -> Result<(&'static str, &'static str, &'static str), String> {
        identify(archive(entries).finish().unwrap(), false)
    }

    #[test]
    fn forge_and_nil_markers_preserve_existing_loader_detection() {
        let marker = ("META-INF/nil/mappings.json", b"{}".as_slice());
        let css = ("sample.nilmod.css", b"@nilmod {}".as_slice());
        assert_eq!(
            target(&[("forgeversion.properties", b"forge.major.number=8")]).unwrap(),
            ("mods", "mod", "forge")
        );
        assert_eq!(target(&[marker, css]).unwrap(), ("mods", "mod", ""));
        assert_eq!(target(&[css, marker]).unwrap(), ("mods", "mod", ""));
        assert!(target(&[marker, ("nilloader.nilmod.css", b"fixture")]).is_err());
        assert!(target(&[marker]).is_err());
        assert!(target(&[css]).is_err());
        let neo = (
            "META-INF/neoforge.mods.toml",
            b"[[mods]]\nmodId='sample'".as_slice(),
        );
        assert_eq!(
            target(&[neo, marker, css]).unwrap(),
            ("mods", "mod", "neoforge")
        );
        assert_eq!(target(&[marker, css, neo]).unwrap(), ("mods", "mod", ""));
        assert_eq!(
            target(&[marker, css, ("META-INF/neoforge.mods.toml", b"fixture")]).unwrap(),
            ("mods", "mod", "")
        );
    }

    #[test]
    fn chooser_uses_first_valid_descriptor_and_still_checks_later_links() {
        let fabric = ("fabric.mod.json", br#"{"id":"sample"}"#.as_slice());
        let forge = ("META-INF/mods.toml", b"[[mods]]\nmodId='sample'".as_slice());
        let pack = ("pack.mcmeta", br#"{"pack":{"pack_format":15}}"#.as_slice());
        assert_eq!(
            target(&[pack, fabric, forge]).unwrap(),
            ("mods", "mod", "fabric")
        );
        assert_eq!(
            target(&[forge, fabric, pack]).unwrap(),
            ("mods", "mod", "forge")
        );
        let mut zip = archive(&[fabric]);
        zip.add_symlink("link", "fabric.mod.json", SimpleFileOptions::default())
            .unwrap();
        assert!(identify(zip.finish().unwrap(), false).is_err());
    }

    #[test]
    fn placeholder_forge_version_keeps_scanning_until_the_manifest() {
        let forge = (
            "META-INF/mods.toml",
            br#"[[mods]]
modId="sample"
version="${file.jarVersion}""#
                .as_slice(),
        );
        let manifest = (
            "META-INF/MANIFEST.MF",
            b"Implementation-Version: 1.0".as_slice(),
        );
        let fabric = ("fabric.mod.json", br#"{"id":"sample"}"#.as_slice());
        for entries in [
            vec![forge],
            vec![forge, manifest, fabric],
            vec![manifest, forge, fabric],
        ] {
            assert_eq!(target(&entries).unwrap(), ("mods", "mod", "forge"));
        }
        assert_eq!(
            target(&[forge, fabric, manifest]).unwrap(),
            ("mods", "mod", "fabric")
        );
    }

    #[test]
    fn chooser_requires_a_loader_specific_id_and_limits_descriptor_size() {
        let quilt = br#"{"schema_version":1,"quilt_loader":{"id":"sample","version":"1"}}"#;
        assert_eq!(
            target(&[("quilt.mod.json", quilt)]).unwrap(),
            ("mods", "mod", "quilt")
        );
        for data in [
            br#"[{"modid":"sample"}]"#.as_slice(),
            br#"{"modList":[{"modid":"sample"}]}"#,
            br#"{"modlist":[{"modid":"mod_sample"}]}"#,
        ] {
            assert_eq!(
                target(&[("mcmod.info", data)]).unwrap(),
                ("mods", "mod", "forge")
            );
        }
        for invalid in [
            ("fabric.mod.json", br#"{"id":""}"#.as_slice()),
            ("quilt.mod.json", br#"{"quilt_loader":{"id":"sample"}}"#),
            ("META-INF/mods.toml", b"[[mods]]\nversion='1'"),
            ("META-INF/neoforge.mods.toml", b"bad"),
            ("mcmod.info", br#"{"modlist":[]}"#),
        ] {
            assert!(target(&[invalid]).is_err());
            assert_eq!(
                target(&[
                    invalid,
                    ("forgeversion.properties", b"forge.major.number=8")
                ])
                .unwrap(),
                ("mods", "mod", "forge")
            );
        }
        let mut large = b"[[mods]]\nmodId='sample'\n".to_vec();
        large.resize(MAX_DESCRIPTOR as usize + 1, b' ');
        assert!(target(&[("META-INF/mods.toml", &large)]).is_err());
    }

    #[test]
    fn only_litemod_files_use_litemod_metadata() {
        let lite = ("litemod.json", br#"{"name":"sample"}"#.as_slice());
        let fabric = ("fabric.mod.json", br#"{"id":"sample"}"#.as_slice());
        assert!(target(&[lite]).is_err());
        assert!(identify(archive(&[fabric]).finish().unwrap(), true).is_err());
        assert!(identify(archive(&[("litemod.json", b"{}")]).finish().unwrap(), true).is_err());
        assert_eq!(
            identify(archive(&[fabric, lite]).finish().unwrap(), true).unwrap(),
            ("mods", "mod", "liteloader")
        );
    }

    #[test]
    fn chooser_requires_a_pack_format_or_complete_range() {
        for invalid in [
            br#"{"pack":{"description":"Missing format"}}"#.as_slice(),
            br#"{"pack":{"pack_format":0}}"#,
            br#"{"pack":{"pack_format":-1}}"#,
            br#"{"pack":{"min_format":[15,0]}}"#,
            br#"{"pack":{"min_format":16,"max_format":15}}"#,
            br#"{"pack":{"min_format":15,"max_format":[16,-1]}}"#,
        ] {
            assert!(target(&[("pack.mcmeta", invalid)]).is_err());
        }
        let range = (
            "pack.mcmeta",
            br#"{"pack":{"min_format":[15,0],"max_format":16}}"#.as_slice(),
        );
        assert_eq!(
            target(&[range]).unwrap(),
            ("resourcepacks", "resource pack", "")
        );
        assert_eq!(
            target(&[range, ("data/fixture", b"")]).unwrap(),
            ("datapacks", "data pack", "")
        );
    }

    #[test]
    fn shader_archives_allow_wrappers_and_case_variants() {
        for name in [
            "shaders/example.vsh",
            "Project-main/shaders/example.vsh",
            "Project-main/Shaders/example.vsh",
        ] {
            assert_eq!(
                target(&[(name, b"fixture")]).unwrap(),
                ("shaderpacks", "shader pack", "")
            );
        }
        assert!(target(&[("Project-main/not-shaders/example.vsh", b"fixture")]).is_err());
    }
}

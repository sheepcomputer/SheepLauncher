use super::{MAX_METADATA, Operation, import::Archive, profile};
use crate::packs::install_jar_mod;
use serde_json::{Value, json};
use std::path::Path;

fn forge_version(bytes: &[u8]) -> Result<String, String> {
    const ERROR: &str = "Invalid \"forgeversion.properties\"!";
    let properties = crate::storage::parse_config(std::str::from_utf8(bytes).map_err(|_| ERROR)?)
        .map_err(|_| ERROR)?;
    [
        "forge.major.number",
        "forge.minor.number",
        "forge.revision.number",
        "forge.build.number",
    ]
    .into_iter()
    .map(|field| {
        properties
            .get(field)
            .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
            .map(String::as_str)
            .ok_or_else(|| ERROR.to_owned())
    })
    .collect::<Result<Vec<_>, _>>()
    .map(|parts| parts.join("."))
}

fn legacy_profile(
    staging: &Path,
    jar: &Path,
    minecraft: &str,
    properties: Option<&[u8]>,
    op: &Operation,
) -> Result<(), String> {
    let mut components = vec![json!({"uid":"net.minecraft","version":minecraft})];
    if let Some(bytes) = properties {
        components.push(json!({"uid":"net.minecraftforge","version":forge_version(bytes)?}));
    }
    let mut profile = profile::portable(&json!({"formatVersion":1,"components":components}))?;
    let components = profile["components"]
        .as_array_mut()
        .ok_or("Invalid Technic pack profile.")?;
    install_jar_mod(staging, jar, components, &|| op.check().is_err())?;
    op.check()?;
    crate::write_atomic(
        &staging.join("mmc-pack.json"),
        &serde_json::to_vec_pretty(&profile).unwrap(),
    )
}

pub(super) fn profile(
    staging: &Path,
    minecraft_version: Option<&str>,
    op: &Operation,
) -> Result<(), String> {
    let bin = staging.join("minecraft/bin");
    let jar = bin.join("modpack.jar");
    let mut fallback = String::new();
    let mut forge = None;
    let version = if jar.is_file() {
        let error = "Could not read the Technic modpack JAR.";
        let mut nested = Archive::downloaded(&jar, op).map_err(|_| error)?;
        let version = nested.metadata("version.json", MAX_METADATA)?;
        if version.is_none() {
            forge = nested.metadata("forgeversion.properties", MAX_METADATA)?;
        } else if let Some(bytes) = nested.metadata("fmlversion.properties", MAX_METADATA)? {
            let settings =
                crate::storage::parse_config(std::str::from_utf8(&bytes).map_err(|_| error)?)?;
            fallback = settings
                .get("fmlbuild.mcversion")
                .cloned()
                .unwrap_or_default();
        }
        version
    } else if bin.join("version.json").is_file() {
        Some(
            std::fs::read(bin.join("version.json"))
                .map_err(|_| "Unable to open \"version.json\"")?,
        )
    } else {
        None
    };
    let Some(bytes) = version else {
        let mc = minecraft_version.filter(|s| profile::valid_version(s))
            .ok_or("Could not find \"version.json\" inside \"bin/modpack.jar\", but Minecraft version is unknown")?;
        if jar.is_file() {
            return legacy_profile(staging, &jar, mc, forge.as_deref(), op);
        }
        return profile::save(staging, vec![json!({"uid":"net.minecraft","version":mc})]);
    };
    let data: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Could not understand \"version.json\".")?;
    let minecraft = data["inheritsFrom"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&fallback);
    if minecraft.is_empty() {
        return Err("Could not understand \"version.json\":\ninheritsFrom is missing".into());
    }
    let mut components = vec![json!({"uid":"net.minecraft","version":minecraft})];
    for item in data["libraries"].as_array().into_iter().flatten() {
        let name = item["name"].as_str().unwrap_or_default();
        let mut fields = name.split(':');
        let (Some(group), Some(module), Some(version)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (uid, version) = match (group, module) {
            ("net.neoforged.fancymodloader", _) => {
                let Some(version) = data["arguments"]["game"].as_array().and_then(|args| {
                    args.windows(2).find_map(|arg| {
                        matches!(
                            arg[0].as_str(),
                            Some("--fml.neoForgeVersion" | "--fml.forgeVersion")
                        )
                        .then(|| arg[1].as_str())
                        .flatten()
                    })
                }) else {
                    break;
                };
                ("net.neoforged", version)
            }
            ("net.minecraftforge", "forge" | "fmlloader") => {
                let Some((game, version)) = version.split_once('-') else {
                    continue;
                };
                let version = if game == "1.7.10" {
                    version.split('-').next().unwrap()
                } else {
                    version
                };
                ("net.minecraftforge", version)
            }
            ("net.minecraftforge", "minecraftforge") => ("net.minecraftforge", version),
            ("net.fabricmc", "fabric-loader") => ("net.fabricmc.fabric-loader", version),
            ("org.quiltmc", "quilt-loader") => ("org.quiltmc.quilt-loader", version),
            _ => continue,
        };
        let component = json!({"uid":uid,"version":version});
        if let Some(previous) = components.iter_mut().find(|item| item["uid"] == uid) {
            *previous = component;
        } else {
            components.push(component);
        }
        if matches!(group, "net.neoforged.fancymodloader")
            || (group == "net.minecraftforge" && module != "minecraftforge")
        {
            break;
        }
    }
    profile::save(staging, components)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn legacy_jar(properties: Option<&[u8]>) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("minecraft/bin");
        fs::create_dir_all(&bin).unwrap();
        let mut zip = ZipWriter::new(fs::File::create(bin.join("modpack.jar")).unwrap());
        zip.start_file("fixture.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"fixture").unwrap();
        if let Some(bytes) = properties {
            zip.start_file("forgeversion.properties", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        root
    }

    #[test]
    fn legacy_technic_installs_jar_payload_and_optional_forge_metadata() {
        let properties = b"forge.major.number=7\nforge.minor.number=8\nforge.revision.number=1\nforge.build.number=738\n";
        for forge in [None, Some(properties.as_slice())] {
            let root = legacy_jar(forge);
            let path = root.path();
            profile(path, Some("1.5.2"), &Operation::default()).unwrap();
            let manifest = crate::metadata::document(&path.join("mmc-pack.json")).unwrap();
            let components = manifest["components"].as_array().unwrap();
            assert_eq!(components[0]["version"], "1.5.2");
            assert_eq!(components.len(), if forge.is_some() { 3 } else { 2 });
            if forge.is_some() {
                assert_eq!(components[1]["uid"], "net.minecraftforge");
                assert_eq!(components[1]["version"], "7.8.1.738");
            }
            let id = components.last().unwrap()["uid"].as_str().unwrap();
            assert!(id.starts_with("custom.jarmod."));
            let patch = crate::metadata::document(&path.join("patches").join(format!("{id}.json")))
                .unwrap();
            assert_eq!(patch["uid"], id);
            assert_eq!(patch["jarMods"][0]["MMC-hint"], "local");
            let name = patch["jarMods"][0]["MMC-filename"].as_str().unwrap();
            assert_eq!(
                fs::read(path.join("jarmods").join(name)).unwrap(),
                fs::read(path.join("minecraft/bin/modpack.jar")).unwrap()
            );
        }
    }

    #[test]
    fn invalid_legacy_technic_metadata_does_not_publish_a_vanilla_profile() {
        let root = legacy_jar(Some(b"forge.major.number=7"));
        assert!(
            profile(root.path(), Some("1.5.2"), &Operation::default())
                .unwrap_err()
                .contains("forgeversion.properties")
        );
        assert!(!root.path().join("mmc-pack.json").exists());
        assert!(!root.path().join("jarmods").exists());
        let root = legacy_jar(None);
        assert!(profile(root.path(), None, &Operation::default()).is_err());
        assert!(!root.path().join("mmc-pack.json").exists());
    }

    #[test]
    fn forge_suffixes_and_multiple_loader_entries_follow_the_technic_profile() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("minecraft/bin");
        fs::create_dir_all(&bin).unwrap();
        let read = |game: &str, names: &[&str]| {
            let libraries = names
                .iter()
                .map(|name| json!({"name":name}))
                .collect::<Vec<_>>();
            fs::write(
                bin.join("version.json"),
                json!({"inheritsFrom":game,"libraries":libraries}).to_string(),
            )
            .unwrap();
            profile(root.path(), None, &Operation::default()).unwrap();
            crate::metadata::document(&root.path().join("mmc-pack.json")).unwrap()
        };
        let old = read(
            "1.7.10",
            &["net.minecraftforge:forge:1.7.10-10.13.4.1614-1.7.10"],
        );
        assert_eq!(old["components"][1]["version"], "10.13.4.1614");
        let newer = read(
            "1.12.2",
            &["net.minecraftforge:fmlloader:1.12.2-14.23.5.2860-custom"],
        );
        assert_eq!(newer["components"][1]["version"], "14.23.5.2860-custom");
        let combined = read(
            "1.20.1",
            &[
                "net.fabricmc:fabric-loader:0.15.1",
                "net.fabricmc:fabric-loader:0.16.0",
                "org.quiltmc:quilt-loader:0.25.0",
            ],
        );
        assert_eq!(combined["components"][1]["version"], "0.16.0");
        assert_eq!(combined["components"][2]["version"], "0.25.0");
    }
}

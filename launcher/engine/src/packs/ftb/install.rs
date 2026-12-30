use super::super::{MAX_FILE, PackRequest, https, install_jar_mod, save_managed, valid_version};
use super::*;
use crate::{
    metadata::files,
    retry::pack::{self, Failure},
    write_atomic,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{fs, path::PathBuf};

struct Download<'a> {
    url: &'a str,
    kind: PackRequest,
    hash: &'a str,
    path: PathBuf,
}

fn downloads<'a>(manifest: &'a Value, root: &Path) -> Result<Vec<Download<'a>>, String> {
    let entries = manifest["files"]
        .as_array()
        .ok_or("Could not understand pack manifest.")?;
    if entries.len() > 32768 {
        return Err("The FTB pack contains too many files.".into());
    }
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries {
        if entry["serveronly"] == true {
            continue;
        }
        let name = entry["name"]
            .as_str()
            .ok_or("Could not understand pack manifest.")?;
        let url = text(&entry["url"]);
        if url.is_empty() {
            if entry["curseforge"]["file"]
                .as_u64()
                .is_some_and(|value| value > 0)
            {
                return Err(format!(
                    "This FTB pack needs CurseForge to download '{name}'. CurseForge is unavailable in Sheep Launcher."
                ));
            }
            return Err(format!(
                "Invalid manifest: There's no information available to download the file '{name}'!"
            ));
        }
        if !crate::safe_name(name) || name.len() > 255 {
            return Err("Blocked path traversal in FTB manifest.".into());
        }
        let path = entry["path"]
            .as_str()
            .ok_or("Could not understand pack manifest.")?;
        if path.starts_with('/') || path.contains(['\\', ':', '\0']) {
            return Err("Blocked path traversal in FTB manifest.".into());
        }
        let folder = path
            .strip_prefix("./")
            .unwrap_or(path)
            .trim_end_matches('/');
        let relative = if matches!(folder, "" | ".") {
            name.to_owned()
        } else {
            format!("{folder}/{name}")
        };
        let target = files::child(root, &relative)
            .map_err(|_| format!("Blocked path traversal in {relative}"))?;
        if !seen.insert(relative.to_lowercase()) {
            return Err(format!("FTB manifest contains duplicate file {name}."));
        }
        https(url).map_err(|_| format!("Invalid download URL for {name}."))?;
        let hash = entry["sha1"]
            .as_str()
            .filter(|hash| {
                hash.is_empty() || hash.len() == 40 && hash.bytes().all(|c| c.is_ascii_hexdigit())
            })
            .ok_or_else(|| format!("Invalid SHA-1 checksum for {name}."))?;
        files.push(Download {
            url,
            kind: if entry["size"].as_u64() == Some(0) && hash.len() == 40 {
                PackRequest::EmptyFtbFile
            } else {
                PackRequest::File
            },
            hash,
            path: target,
        });
    }
    Ok(files)
}

fn components(manifest: &Value) -> Result<(Vec<Value>, Vec<String>), String> {
    let targets = manifest["targets"]
        .as_array()
        .ok_or("Could not understand pack manifest.")?;
    let version = targets
        .iter()
        .find(|t| t["type"] == "game" && t["name"] == "minecraft")
        .map(|v| text(&v["version"]))
        .filter(|version| valid_version(version))
        .ok_or("FTB did not provide a supported Minecraft version.")?;
    let mut result = vec![json!({"uid":"net.minecraft","version":version,"important":true})];
    let mut warnings = Vec::new();
    let mut seen = HashSet::new();
    for target in targets.iter().filter(|t| t["type"] == "modloader") {
        let name = text(&target["name"]);
        let Some(&(_, display, uid)) = crate::library::LOADERS
            .iter()
            .find(|(id, _, _)| *id == name)
        else {
            warnings.push(format!("Unknown loader: {name}"));
            continue;
        };
        if uid.is_empty() {
            warnings.push(format!("Cannot install unsupported loader: {display}"));
            continue;
        }
        let version = text(&target["version"]);
        if !seen.insert(uid) || !valid_version(version) {
            return Err("Invalid FTB mod loader version.".into());
        }
        result.push(json!({"uid":uid,"version":version}));
    }
    Ok((result, warnings))
}

fn jar_mods(
    root: &Path,
    components: &mut Vec<Value>,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    let source = root.join("minecraft/jarmods");
    if !source.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        let file = entry.map_err(|e| e.to_string())?.path();
        if file.is_file() {
            install_jar_mod(root, &file, components, cancel)?;
        }
    }
    Ok(())
}

impl Engine {
    pub(super) fn install_ftb_manifest(
        &self,
        pack: &Value,
        manifest: &Value,
        root: &Path,
    ) -> Reply<Option<String>> {
        let (mut components, warnings) = components(manifest)?;
        let game = root.join("minecraft");
        let files = downloads(manifest, &game)?;
        let name = manifest["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .ok_or("Could not understand pack manifest.")?;
        fs::create_dir_all(&game).map_err(|e| e.to_string())?;
        let remaining = AtomicU64::new(MAX_FILE);
        pack::download(
            self,
            files,
            true,
            &|| self.stopping(),
            |download, cancel| {
                let folder = download.path.parent().unwrap();
                fs::create_dir_all(folder).map_err(|e| Failure::Terminal(e.to_string()))?;
                let file = self
                    .download_pack_file(
                        download.kind,
                        download.url,
                        download.hash,
                        remaining.load(Ordering::Relaxed),
                        Some(folder),
                        cancel,
                    )
                    .map_err(|error| {
                        if error == "The pack server returned HTTP 404."
                            || error == "The download exceeds the file size limit."
                        {
                            Failure::Terminal(error)
                        } else {
                            Failure::Retry(error)
                        }
                    })?;
                let size = file
                    .as_file()
                    .metadata()
                    .map_err(|e| Failure::Terminal(e.to_string()))?
                    .len();
                if cancel() {
                    return Err(Failure::Terminal("Aborted".into()));
                }
                file.persist_noclobber(&download.path)
                    .map_err(|e| Failure::Terminal(e.error.to_string()))?;
                remaining.fetch_sub(size, Ordering::Relaxed);
                Ok(())
            },
        )?;
        jar_mods(root, &mut components, &|| self.stopping())?;
        write_atomic(
            &root.join("mmc-pack.json"),
            json!({"formatVersion":1,"components":components})
                .to_string()
                .as_bytes(),
        )?;
        save_managed(
            root,
            "ftb",
            &pack["id"].to_string(),
            text(&pack["name"]),
            &manifest["id"].to_string(),
            name,
        )?;
        let warning = (!warnings.is_empty()).then(|| warnings.join("\n"));
        self.prepare_created_instance(root, warning, || false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ftb_accepts_an_explicitly_empty_checksum_but_rejects_invalid_metadata() {
        let root = tempfile::tempdir().unwrap();
        let mut data = json!({"files":[{"name":"options.txt","path":".","url":"https://example.invalid/options"}]});
        assert!(downloads(&data, root.path()).is_err());
        for invalid in [json!(false), json!("bad"), json!("z".repeat(40))] {
            data["files"][0]["sha1"] = invalid;
            assert!(downloads(&data, root.path()).is_err());
        }
        for checksum in [String::new(), "A".repeat(40)] {
            data["files"][0]["sha1"] = json!(checksum);
            assert_eq!(downloads(&data, root.path()).unwrap()[0].hash, checksum);
        }
    }

    #[test]
    fn empty_ftb_file_needs_a_declared_size_and_verified_sha1() {
        use crate::packs::{PackRequest, stage_download};
        use sha1::{Digest, Sha1};

        let root = tempfile::tempdir().unwrap();
        let hash = hex::encode(Sha1::digest([]));
        let mut data = json!({"files":[{"name":".gitkeep","path":"./mods","size":0,
            "url":"https://example.invalid/file","sha1":hash.to_ascii_uppercase()}]});
        let stage = |data: &Value, body: &[u8], cancelled: bool| {
            let file = downloads(data, root.path())?.pop().unwrap();
            stage_download(file.kind, body, file.hash, 32, Some(root.path()), &|| {
                cancelled
            })
        };
        let output = stage(&data, b"", false).unwrap();
        let destination = downloads(&data, root.path()).unwrap().pop().unwrap().path;
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        output.persist_noclobber(&destination).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"");
        assert!(stage(&data, b"unexpected", false).is_err());
        assert!(stage(&data, b"", true).is_err());
        for kind in [
            PackRequest::File,
            PackRequest::Logo,
            PackRequest::Api,
            PackRequest::TechnicManifest,
            PackRequest::TechnicArchive,
        ] {
            assert!(stage_download(kind, &b""[..], &hash, 32, None, &|| false).is_err());
        }
        for size in [json!(1), json!(-1), json!("0"), Value::Null] {
            data["files"][0]["size"] = size;
            assert!(stage(&data, b"", false).is_err());
        }
        data["files"][0].as_object_mut().unwrap().remove("size");
        assert!(stage(&data, b"", false).is_err());
        data["files"][0]["size"] = json!(0);
        for checksum in [
            json!(""),
            json!("a".repeat(40)),
            json!("invalid"),
            Value::Null,
        ] {
            data["files"][0]["sha1"] = checksum;
            assert!(stage(&data, b"", false).is_err());
        }
        data["files"][0].as_object_mut().unwrap().remove("sha1");
        assert!(stage(&data, b"", false).is_err());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }

    #[test]
    fn files_are_verified_and_restricted_to_the_game() {
        let root = tempfile::tempdir().unwrap();
        let mut data = json!({"files":[
            {"serveronly":true,"name":"server.jar"},
            {"name":"client.jar","path":"./mods","url":"https://example.invalid/test","sha1":"a".repeat(40)}
        ]});
        assert_eq!(
            downloads(&data, root.path()).unwrap()[0].path,
            root.path().join("mods/client.jar")
        );
        let mut duplicate = data["files"][1].clone();
        duplicate["name"] = json!("CLIENT.jar");
        data["files"].as_array_mut().unwrap().push(duplicate);
        assert!(downloads(&data, root.path()).is_err());
        data["files"].as_array_mut().unwrap().pop();
        for path in ["../mods", "/", "/mods", "C:/mods", "\\\\mods"] {
            data["files"][1]["path"] = json!(path);
            assert!(downloads(&data, root.path()).is_err());
        }
        data["files"][1]["path"] = json!("mods");
        data["files"][1]["url"] = json!("");
        data["files"][1]["curseforge"] = json!({"file":123});
        assert!(
            downloads(&data, root.path())
                .err()
                .unwrap()
                .contains("CurseForge is unavailable")
        );
    }

    #[test]
    fn game_and_loader_targets_are_recorded() {
        let manifest = json!({"targets":[{"type":"game","name":"minecraft","version":"1.20.1"},{"type":"modloader","name":"fabric","version":"0.16.0"}]});
        let (entries, warnings) = components(&manifest).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(entries[0]["version"], "1.20.1");
        assert_eq!(entries[1]["uid"], "net.fabricmc.fabric-loader");
    }

    #[test]
    fn unknown_and_unsupported_ftb_targets_warn_without_losing_known_loaders() {
        let mut manifest = json!({"targets":[
            {"type":"game","name":"minecraft","version":"1.20.1"},
            {"type":"modloader","name":"Forge","version":"1"},
            {"type":"modloader","name":"legacy-fabric","version":"2"},
            {"type":"modloader","name":"forge","version":"47.1.0"}
        ]});
        let (entries, warnings) = components(&manifest).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1]["uid"], "net.minecraftforge");
        assert_eq!(
            warnings,
            [
                "Unknown loader: Forge",
                "Cannot install unsupported loader: Legacy Fabric"
            ]
        );
        manifest["targets"][3]["version"] = json!("../bad");
        assert!(components(&manifest).is_err());
    }

    #[test]
    fn ftb_jar_mods_preserve_the_original_and_publish_a_local_patch() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let folder = root.join("minecraft/jarmods");
        fs::create_dir_all(&folder).unwrap();
        let source = folder.join("fixture.jar");
        fs::write(&source, b"fixture").unwrap();
        let mut components = Vec::new();
        assert!(jar_mods(root, &mut components, &|| true).is_err());
        assert!(components.is_empty());
        assert!(!root.join("patches").exists());
        jar_mods(root, &mut components, &|| false).unwrap();
        let uid = components[0]["uid"].as_str().unwrap();
        let patch =
            crate::metadata::document(&root.join("patches").join(format!("{uid}.json"))).unwrap();
        let file = patch["jarMods"][0]["MMC-filename"].as_str().unwrap();
        assert_eq!(
            fs::read(root.join("jarmods").join(file)).unwrap(),
            b"fixture"
        );
        assert_eq!(fs::read(source).unwrap(), b"fixture");
    }
}

use super::{CDN, Pack, optional, *};
use crate::platform_fs::{MetadataExt, Snapshot};

const BAD_MANIFEST: &str = "Could not understand pack manifest.";
const BAD_FILE: &str = "Invalid ATLauncher mod file.";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    Config,
    Archive,
    Member,
    Mod,
}

fn phase(row: &Value) -> Phase {
    match text(&row["type"]) {
        "extract" | "texturepackextract" | "resourcepackextract" => Phase::Archive,
        "decomp" => Phase::Member,
        _ => Phase::Mod,
    }
}

#[derive(Default)]
struct BundledFiles(HashMap<PathBuf, BundledFile>);

struct BundledFile {
    phase: Phase,
    metadata: crate::platform_fs::Metadata,
    #[cfg(windows)]
    contents: [u8; 32],
}

#[cfg(windows)]
fn bundled_hash(path: &Path, len: u64, engine: &Engine) -> Result<[u8; 32], String> {
    let file = crate::library::read_file(path, len).map_err(|_| BAD_FILE)?;
    Ok(hash_contents::<Sha256>(file, &|| engine.stopping())?.into())
}

impl BundledFiles {
    fn extract(
        &mut self,
        engine: &Engine,
        file: &Path,
        folder: &Path,
        source: &str,
        phase: Phase,
    ) -> Result<(), String> {
        let paths = engine.extract_atl(file, folder, source, phase == Phase::Member, |path| {
            if self.can_replace(engine, path, phase)? {
                fs::remove_file(path).map_err(|_| BAD_FILE)?;
            }
            Ok(())
        })?;
        for path in paths {
            let meta = path.linked_snapshot().map_err(|_| BAD_FILE)?;
            if !meta.is_file() {
                return Err(BAD_FILE.into());
            }
            let entry = BundledFile {
                phase,
                #[cfg(windows)]
                contents: bundled_hash(&path, meta.len(), engine)?,
                metadata: meta,
            };
            self.0.insert(path, entry);
        }
        Ok(())
    }

    fn can_replace(&self, _engine: &Engine, target: &Path, phase: Phase) -> Result<bool, String> {
        let Some(entry) = self.0.get(target) else {
            return Ok(false);
        };
        let current = target.linked_snapshot().map_err(|_| BAD_FILE)?;
        let original = &entry.metadata;
        if entry.phase >= phase
            || !current.is_file()
            || crate::library::identity(&current) != crate::library::identity(original)
            || current.len() != original.len()
            || current.mtime() != original.mtime()
            || current.mtime_nsec() != original.mtime_nsec()
            || current.ctime() != original.ctime()
            || current.ctime_nsec() != original.ctime_nsec()
        {
            return Err(BAD_FILE.into());
        }
        #[cfg(windows)]
        if bundled_hash(target, current.len(), _engine)? != entry.contents {
            return Err(BAD_FILE.into());
        }
        Ok(true)
    }

    fn publish(
        &mut self,
        engine: &Engine,
        file: NamedTempFile,
        folder: &Path,
        name: &str,
    ) -> Result<(), String> {
        let target = files::child(folder, name)?;
        if self.can_replace(engine, &target, Phase::Mod)? {
            self.0.remove(&target);
            file.persist(target).map_err(|_| BAD_FILE)?;
        } else {
            file.persist_noclobber(target).map_err(|_| BAD_FILE)?;
        }
        Ok(())
    }
}

fn manifest_valid(data: &Value, version: &str) -> bool {
    if data["version"] != version || !valid_version(text(&data["minecraft"])) {
        return false;
    }
    for key in ["mods", "libraries"] {
        if data.get(key).is_some_and(|v| !v.is_array()) {
            return false;
        }
        for row in array(&data[key]) {
            if !["url", "file", "download"]
                .iter()
                .all(|k| row[*k].is_string())
            {
                return false;
            }
            if key == "mods"
                && (!["name", "version", "type"]
                    .iter()
                    .all(|k| row[*k].is_string())
                    || row.get("depends").is_some_and(|v| {
                        !v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
                    }))
            {
                return false;
            }
        }
    }
    true
}

fn url(row: &Value) -> Result<Url, String> {
    let raw = text(&row["url"]);
    match text(&row["download"]) {
        "server" => {
            let url = https(&format!("{CDN}{}", raw.trim_start_matches('/')))?;
            if !url.path().starts_with("/containers/atl/") {
                return Err(BAD_FILE.into());
            }
            Ok(url)
        }
        "direct" => https(raw),
        _ => Err("Unknown or unsupported ATLauncher download type.".into()),
    }
}

fn target(kind: &str, minecraft: &str) -> Result<Option<String>, String> {
    let path = match kind {
        "root" | "mcpc" | "millenaire" => return Ok(None),
        "forge" | "jar" => "jarmods",
        "mods" => "mods",
        "flan" => "Flan",
        "dependency" | "depandency" => return Ok(Some(format!("mods/{minecraft}"))),
        "ic2lib" => "mods/ic2",
        "denlib" => "mods/denlib",
        "coremods" => "coremods",
        "plugins" => "plugins",
        "texturepack" => "texturepacks",
        "resourcepack" => "resourcepacks",
        "shaderpack" => "shaderpacks",
        "texturepackextract" => "texturepacks/extracted",
        "resourcepackextract" => "resourcepacks/extracted",
        _ => return Err(format!("Unknown mod type: {kind}")),
    };
    Ok(Some(path.into()))
}

fn library_name(row: &Value, identity: &str) -> String {
    let server = text(&row["server"]);
    let parts = server.split('/').collect::<Vec<_>>();
    if parts.len() >= 4 {
        let group = parts[..parts.len() - 3].join(".");
        let artifact = parts[parts.len() - 3];
        let version = parts[parts.len() - 2];
        if crate::metadata::uid_ok(&group) && safe_name(artifact) && safe_name(version) {
            return format!("{group}:{artifact}:{version}");
        }
    }
    let filename = text(&row["file"]);
    if let Some((base, version)) = filename
        .strip_suffix(".jar")
        .and_then(|s| s.rsplit_once('-'))
    {
        match base {
            "guava" => return format!("com.google.guava:guava:{version}"),
            "commons-lang3" => return format!("org.apache.commons:commons-lang3:{version}"),
            _ => {}
        }
    }
    format!("org.multimc.atlauncher:{identity}:1")
}

fn liteloader(hash: &str) -> Option<&'static str> {
    Some(match hash {
        "61179803bcd5fb7790789b790908663d" => "1.12-SNAPSHOT",
        "1420785ecbfed5aff4a586c5c9dd97eb" => "1.12.2-SNAPSHOT",
        "073f68e2fcb518b91fd0d99462441714" => "1.6.2_03",
        "10a15b52fc59b1bfb9c05b56de1097d6" => "1.6.2_02",
        "b52f90f08303edd3d4c374e268a5acf1" => "1.6.2_04",
        "ea747e24e03e24b7cad5bc8a246e0319" => "1.6.2_01",
        "55785ccc82c07ff0ba038fe24be63ea2" => "1.7.10_01",
        "63ada46e033d0cb6782bada09ad5ca4e" => "1.7.10_04",
        "7983e4b28217c9ae8569074388409c86" => "1.7.10_03",
        "c09882458d74fe0697c7681b8993097e" => "1.7.10_02",
        "db7235aefd407ac1fde09a7baba50839" => "1.7.10_00",
        "6e9028816027f53957bd8fcdfabae064" => "1.8",
        "5e732dc446f9fe2abe5f9decaec40cde" => "1.10-SNAPSHOT",
        "3a98b5ed95810bf164e71c1a53be568d" => "1.11.2-SNAPSHOT",
        "ba8e6285966d7d988a96496f48cbddaa" => "1.8.9-SNAPSHOT",
        "8524af3ac3325a82444cc75ae6e9112f" => "1.11-SNAPSHOT",
        "53639d52340479ccf206a04f5e16606f" => "1.5.2_01",
        "1fcdcf66ce0a0806b7ad8686afdce3f7" => "1.6.4_00",
        "531c116f71ae2b11033f9a11a0f8e668" => "1.6.4_01",
        "4009eeb99c9068f608d3483a6439af88" => "1.7.2_03",
        "66f343354b8417abce1a10d557d2c6e9" => "1.7.2_04",
        "ab554c21f28fbc4ae9b098bcb5f4cceb" => "1.7.2_05",
        "e1d76a05a3723920e2f80a5e66c45f16" => "1.7.2_02",
        "00318cb0c787934d523f63cdfe8ddde4" => "1.9-SNAPSHOT",
        "986fd1ee9525cb0dcab7609401cef754" => "1.9.4-SNAPSHOT",
        "571ad5e6edd5ff40259570c9be588bb5" => "1.9.4",
        "1cdd72f7232e45551f16cc8ffd27ccf3" => "1.10.2-SNAPSHOT",
        "8a7c21f32d77ee08b393dd3921ced8eb" => "1.10.2",
        "b9bef8abc8dc309069aeba6fbbe58980" => "1.12.1-SNAPSHOT",
        _ => return None,
    })
}

impl Engine {
    fn atl_loader(&self, data: &Value) -> Result<Option<(&'static str, String)>, String> {
        let loader = &data["loader"];
        let kind = text(&loader["type"]);
        let uid = match kind.to_ascii_lowercase().as_str() {
            "" => return Ok(None),
            "forge" => "net.minecraftforge",
            "neoforge" => "net.neoforged",
            "fabric" => "net.fabricmc.fabric-loader",
            _ => return Err(format!("Unknown loader: {kind}")),
        };
        let metadata = &loader["metadata"];
        let version = if metadata["recommended"] == true
            || metadata["latest"] == true
            || loader["choose"] == true
        {
            let choices = self.component_catalog(uid, text(&data["minecraft"]), false)?;
            let recommended = choices.iter().find(|row| row.recommended);
            let selected = if metadata["recommended"] == true {
                recommended
            } else if metadata["latest"] == true {
                choices.first()
            } else {
                recommended.or_else(|| choices.first())
            };
            selected
                .ok_or("Failed to find a compatible loader version.")?
                .version
                .clone()
        } else {
            text(
                &metadata[if kind.eq_ignore_ascii_case("fabric") {
                    "loader"
                } else {
                    "version"
                }],
            )
            .to_owned()
        };
        if !valid_version(&version) {
            return Err("No loader version set for modpack!".into());
        }
        Ok(Some((uid, version)))
    }

    fn atl_files(
        &self,
        game: &Path,
        manifest: &Value,
        selected: &HashSet<String>,
        loader: &mut Option<(&'static str, String)>,
        mut bundled: BundledFiles,
        download: impl Fn(&Url, &str, Option<&Path>) -> Result<NamedTempFile, String>,
    ) -> Result<Vec<Value>, String> {
        let minecraft = text(&manifest["minecraft"]);
        let mut mods = array(&manifest["mods"])
            .iter()
            .filter(|row| {
                row["client"] == true
                    && (row["optional"] != true || selected.contains(text(&row["name"])))
            })
            .collect::<Vec<_>>();
        let blocked = mods
            .iter()
            .filter(|row| row["download"] == "browser")
            .map(|row| text(&row["file"]))
            .collect::<Vec<_>>();
        if !blocked.is_empty() {
            return Err(format!(
                "ATLauncher requires these files to be downloaded manually: {}",
                blocked.join(", ")
            ));
        }
        mods.sort_by_key(|row| phase(row));
        let mut jars = Vec::new();
        for row in mods {
            let name = text(&row["file"]);
            if !safe_name(name) || name.len() > 255 {
                return Err(BAD_FILE.into());
            }
            let mut kind = text(&row["type"]);
            if kind == "jar" && row["name"] == "Minecraft Forge" {
                kind = "forge";
            }
            if kind == "forge" && valid_version(text(&row["version"])) {
                let version = text(&row["version"]);
                if self
                    .metadata_list("net.minecraftforge", false)
                    .is_ok_and(|index| {
                        array(&index["versions"])
                            .iter()
                            .any(|v| v["version"] == version)
                    })
                {
                    *loader = Some(("net.minecraftforge", version.into()));
                    continue;
                }
            }
            let phase = phase(row);
            let extract = phase != Phase::Mod;
            let location = match kind {
                "extract" => text(&row["extractTo"]),
                "decomp" => text(&row["decompType"]),
                _ => kind,
            };
            let folder = match target(location, minecraft)? {
                Some(path) => files::child(game, &path)?,
                None if extract && location == "root" => game.to_path_buf(),
                None => continue,
            };
            let url = url(row)?;
            let hash = text(&row["md5"]);
            if !hash.is_empty()
                && (hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err(BAD_FILE.into());
            }
            fs::create_dir_all(&folder).map_err(|_| BAD_FILE)?;
            let file = download(&url, hash, (!extract).then_some(folder.as_path()))?;
            if extract {
                let member = match kind {
                    "decomp" => text(&row["decompFile"]).to_owned(),
                    "extract" => text(&row["extractFolder"]).replace("%s%", "/"),
                    _ => String::new(),
                };
                if phase == Phase::Member && member.is_empty() {
                    return Err(BAD_FILE.into());
                }
                bundled.extract(self, file.path(), &folder, &member, phase)?;
            } else {
                bundled.publish(self, file, &folder, name)?;
                if matches!(kind, "forge" | "jar") {
                    jars.push(json!({"name":name}));
                }
            }
        }
        Ok(jars)
    }

    pub(super) fn install_atl_manifest(
        &self,
        install: &CatalogInstall,
        root: &Path,
        pack: &Pack<'_>,
        base: &Url,
        manifest: &Value,
    ) -> Reply<Option<String>> {
        let version = install.version_id;
        if !manifest_valid(manifest, version) {
            return Err(BAD_MANIFEST.into());
        }
        let game = root.join("minecraft");
        fs::create_dir_all(&game).map_err(|_| BAD_FILE)?;
        let mut bundled = BundledFiles::default();
        if manifest["noConfigs"] != true {
            let url = base.join("Configs.zip").unwrap();
            let file =
                self.pack_file(url.as_str(), text(&manifest["configs"]["sha1"]), MAX_FILE)?;
            bundled.extract(self, file.path(), &game, "", Phase::Config)?;
        }
        let interactive = install.interactive;
        let items = optional::prompt(manifest, interactive)?;
        let chosen = if interactive && !items.is_empty() {
            match self.decide(PackPromptKind::Atlauncher, items, &|| false)? {
                Answer::Selected(names) => names.into_iter().collect(),
                _ => return Err(CANCELLED.into()),
            }
        } else {
            items
                .into_iter()
                .filter(|item| item.selected)
                .map(|item| item.name)
                .collect()
        };
        let mut loader = self.atl_loader(manifest)?;
        let jars = self.atl_files(
            &game,
            manifest,
            &chosen,
            &mut loader,
            bundled,
            |url, hash, folder| {
                #[cfg(feature = "qa-fixtures")]
                if let Some(fixture) = fixture::for_request(self, install.project_id)? {
                    return fixture.download(url, hash, folder);
                }
                self.pack_file_in(url.as_str(), hash, MAX_FILE, folder, &|| self.stopping())
            },
        )?;
        write_profile(
            root,
            text(&manifest["minecraft"]),
            loader.as_ref().map(|(uid, v)| (*uid, v.as_str())),
        )?;
        self.atl_patch(root, manifest, pack.name, version, jars)?;
        save_managed(root, "atlauncher", &pack.safe, pack.name, version, version)?;
        let message = text(&manifest["messages"]["install"]);
        let warning = (!message.is_empty()).then(|| message.to_owned());
        self.prepare_created_instance(root, warning, || false)
    }

    fn atl_patch(
        &self,
        root: &Path,
        manifest: &Value,
        name: &str,
        version: &str,
        jars: Vec<Value>,
    ) -> Result<(), String> {
        let mut libraries = Vec::new();
        let mut lite_loader = None;
        for row in array(&manifest["libraries"]) {
            let filename = text(&row["file"]);
            if !safe_name(filename) {
                return Err(BAD_FILE.into());
            }
            let url = url(row)?;
            let checksum = text(&row["md5"]);
            if !checksum.is_empty()
                && (checksum.len() != 32 || !checksum.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err(BAD_FILE.into());
            }
            let identity = if checksum.is_empty() {
                hex::encode(Sha256::digest(url.as_str().as_bytes()))
            } else {
                checksum.to_lowercase()
            };
            if let Some(version) = liteloader(&identity) {
                lite_loader = Some(version);
                continue;
            }
            let local = root.join("libraries");
            fs::create_dir_all(&local).map_err(|_| BAD_FILE)?;
            let file =
                self.pack_file_in(url.as_str(), checksum, MAX_FILE, Some(&local), &|| {
                    self.stopping()
                })?;
            let destination = files::child(&local, filename)?;
            file.persist_noclobber(destination).map_err(|_| BAD_FILE)?;
            libraries.push(json!({"name":library_name(row,&identity),"MMC-hint":"local","MMC-filename":filename}));
        }
        let included = |item: &Value| {
            let depends = text(&item["depends"]);
            depends.is_empty()
                || array(&manifest["mods"])
                    .iter()
                    .any(|mod_| mod_["name"] == depends)
        };
        let main = &manifest["mainClass"];
        let main_class = if included(main) {
            text(&main["mainClass"])
        } else {
            ""
        };
        let extra = &manifest["extraArguments"];
        let mut tweakers = Vec::new();
        if included(extra) {
            let mut tokens = text(&extra["arguments"]).split_whitespace();
            while let Some(arg) = tokens.next() {
                if let Some(tweak) = arg
                    .strip_prefix("--tweakClass=")
                    .or_else(|| (arg == "--tweakClass").then(|| tokens.next()).flatten())
                {
                    tweakers.push(tweak);
                }
            }
        }
        let path = root.join("mmc-pack.json");
        let mut profile = crate::metadata::document(&path)?;
        let components = profile["components"].as_array_mut().ok_or(BAD_MANIFEST)?;
        if let Some(version) = lite_loader {
            components.push(json!({"uid":"com.mumfrey.liteloader","version":version}));
        }
        let mut patch = json!({});
        if !jars.is_empty() {
            let folder = root.join("jarmods");
            fs::create_dir_all(&folder).map_err(|_| BAD_FILE)?;
            for jar in &jars {
                let file = text(&jar["name"]);
                fs::rename(root.join("minecraft/jarmods").join(file), folder.join(file))
                    .map_err(|_| BAD_FILE)?;
            }
            let _ = fs::remove_dir(root.join("minecraft/jarmods"));
            patch["+jarMods"] = json!(jars);
        }
        if !main_class.is_empty() {
            patch["mainClass"] = json!(main_class);
        }
        if !tweakers.is_empty() {
            patch["+tweakers"] = json!(tweakers);
        }
        add_patches(root, components, name, version, libraries, patch)?;
        write_atomic(&path, &serde_json::to_vec_pretty(&profile).unwrap())
    }
}

fn add_patches(
    root: &Path,
    components: &mut Vec<Value>,
    name: &str,
    version: &str,
    libraries: Vec<Value>,
    launch: Value,
) -> Result<(), String> {
    let component = |label: String, mut patch: Value| -> Result<Value, String> {
        let uid = format!("org.multimc.atlauncher.{}", uuid::Uuid::new_v4());
        patch["uid"] = json!(uid);
        patch["name"] = json!(label);
        patch["version"] = json!(version);
        patch["formatVersion"] = json!(1);
        fs::create_dir_all(root.join("patches")).map_err(|_| BAD_FILE)?;
        write_atomic(
            &root.join("patches").join(format!("{uid}.json")),
            &serde_json::to_vec_pretty(&patch).unwrap(),
        )?;
        Ok(json!({"uid":uid,"version":version,"custom":true}))
    };
    if !libraries.is_empty() {
        let entry = component(
            format!("{name} {version} (libraries)"),
            json!({"+libraries":libraries}),
        )?;
        components.insert(0, entry);
    }
    if launch.as_object().is_some_and(|fields| !fields.is_empty()) {
        components.push(component(format!("{name} {version}"), launch)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform_fs::symlink;
    use std::io::Cursor;

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, contents) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(contents).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn extraction_order_preserves_selected_downloads_and_single_members() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let config = root.join("Configs.zip");
        fs::write(&config, archive(&[("mods/addon.jar", b"config")])).unwrap();
        let bundle = archive(&[
            ("files/addon.jar", b"archive"),
            ("files/feature.jar", b"archive"),
            ("files/keep.jar", b"keep"),
            ("outside.jar", b"ignored"),
        ]);
        let member = archive(&[
            ("addon.jar", b"member"),
            ("feature.jar", b"member"),
            ("ignored.jar", b"ignored"),
        ]);
        let selected = b"selected";
        let hash = hex::encode(md5::Md5::digest(selected));
        let mut rows = vec![
            json!({"type":"extract","file":"bundle.zip","extractTo":"mods","extractFolder":"%s%files",
                "client":true,"download":"direct","url":"https://example.invalid/bundle"}),
            json!({"type":"decomp","file":"members.zip","decompType":"mods","decompFile":"addon.jar",
                "client":true,"download":"direct","url":"https://example.invalid/member"}),
            json!({"type":"decomp","file":"members.zip","decompType":"mods","decompFile":"feature.jar",
                "client":true,"download":"direct","url":"https://example.invalid/member"}),
            json!({"type":"mods","name":"Addon","file":"addon.jar","optional":true,"client":true,
                "download":"direct","url":"https://example.invalid/selected","md5":hash}),
        ];
        for order in ["forward", "reverse"] {
            let game = root.join(order);
            let mods = game.join("mods");
            let mut bundled = BundledFiles::default();
            bundled
                .extract(&engine, &config, &game, "", Phase::Config)
                .unwrap();
            engine
                .atl_files(
                    &game,
                    &json!({"minecraft":"1.20.1","mods":rows}),
                    &HashSet::from(["Addon".to_owned()]),
                    &mut None,
                    bundled,
                    |url, checksum, folder| {
                        let bytes: &[u8] = match url.path() {
                            "/bundle" => &bundle,
                            "/member" => &member,
                            "/selected" => selected,
                            _ => unreachable!(),
                        };
                        stage_download(
                            PackRequest::File,
                            bytes,
                            checksum,
                            MAX_FILE,
                            folder,
                            &|| false,
                        )
                    },
                )
                .unwrap();
            assert_eq!(
                hex::encode(md5::Md5::digest(fs::read(mods.join("addon.jar")).unwrap())),
                hash
            );
            assert_eq!(fs::read(mods.join("feature.jar")).unwrap(), b"member");
            assert_eq!(fs::read(mods.join("keep.jar")).unwrap(), b"keep");
            assert_eq!(fs::read_dir(&mods).unwrap().count(), 3);
            rows.reverse();
        }
    }

    #[test]
    fn extracted_files_cannot_replace_unrelated_stale_or_same_phase_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let game = root.join("game");
        let zip = root.join("bundle.zip");
        fs::write(&zip, archive(&[("addon.jar", b"archive")])).unwrap();
        let mut bundled = BundledFiles::default();
        bundled
            .extract(&engine, &zip, &game, "", Phase::Archive)
            .unwrap();
        assert!(
            bundled
                .extract(&engine, &zip, &game, "", Phase::Archive)
                .is_err()
        );
        let target = game.join("addon.jar");
        let modified = fs::metadata(&target).unwrap().modified().unwrap();
        fs::write(&target, b"changed").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&target)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
        assert!(
            bundled
                .extract(&engine, &zip, &game, "addon.jar", Phase::Member)
                .is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"changed");
        assert!(
            BundledFiles::default()
                .extract(&engine, &zip, &game, "", Phase::Archive)
                .is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"changed");
        fs::remove_file(&target).unwrap();
        symlink(&root, &target).unwrap();
        assert!(
            bundled
                .extract(&engine, &zip, &game, "addon.jar", Phase::Member)
                .is_err()
        );
        assert!(target.is_symlink());
    }

    #[test]
    fn failed_or_cancelled_extractions_leave_no_published_instance() {
        for cancel in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().canonicalize().unwrap();
            let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
            let manifest = json!({"minecraft":"1.20.1","mods":[
                {"type":"extract","file":"bundle.zip","extractTo":"mods","client":true,
                    "download":"direct","url":"https://example.invalid/bundle"},
                {"type":"decomp","file":"members.zip","decompType":"mods","decompFile":"missing.jar",
                    "client":true,"download":"direct","url":"https://example.invalid/member"}
            ]});
            let shutdown = std::cell::OnceCell::new();
            let result = engine.stage_instance(
                &CreationSettings {
                    name: "Fixture".into(),
                    ..Default::default()
                },
                None,
                |staged| {
                    let game = staged.join("minecraft");
                    engine.atl_files(
                        &game,
                        &manifest,
                        &HashSet::new(),
                        &mut None,
                        BundledFiles::default(),
                        |url, hash, folder| {
                            if url.path() == "/member" {
                                assert_eq!(
                                    fs::read(game.join("mods/addon.jar")).unwrap(),
                                    b"archive"
                                );
                                if cancel {
                                    let closing = engine.clone();
                                    let worker = shutdown.get_or_init(|| {
                                        std::thread::spawn(move || closing.shutdown())
                                    });
                                    let start = std::time::Instant::now();
                                    while !engine.stopping() {
                                        assert!(
                                            start.elapsed() < std::time::Duration::from_secs(5)
                                        );
                                        std::thread::yield_now();
                                    }
                                    assert!(!worker.is_finished());
                                }
                            }
                            let data = archive(&[("addon.jar", b"archive")]);
                            stage_download(
                                PackRequest::File,
                                data.as_slice(),
                                hash,
                                MAX_FILE,
                                folder,
                                &|| false,
                            )
                        },
                    )?;
                    Ok(None)
                },
            );
            if let Some(worker) = shutdown.into_inner() {
                worker.join().unwrap();
            }
            let error = result.unwrap_err();
            if cancel {
                assert_eq!(error, CANCELLED);
            } else {
                assert!(error.contains("requested path"));
            }
            let instances = engine.roots().unwrap().remove(0);
            assert!(!instances.join("Fixture").exists());
            assert_eq!(fs::read_dir(instances.join(".tmp")).unwrap().count(), 0);
        }
    }

    #[test]
    fn selected_mod_replaces_only_an_unchanged_bundled_copy_once() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let game = root.join("staging/minecraft");
        let mods = game.join("mods");
        fs::create_dir_all(&game).unwrap();
        let config = root.join("Configs.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&config).unwrap());
        for name in [
            "mods/addon.jar",
            "mods/edited.jar",
            "mods/link.jar",
            "config/keep.txt",
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"original").unwrap();
        }
        zip.finish().unwrap();
        let mut bundled = BundledFiles::default();
        bundled
            .extract(&engine, &config, &game, "", Phase::Config)
            .unwrap();
        let selected = || {
            let mut file = NamedTempFile::new_in(&mods).unwrap();
            file.write_all(b"selected").unwrap();
            file
        };
        bundled
            .publish(&engine, selected(), &mods, "addon.jar")
            .unwrap();
        assert!(
            bundled
                .publish(&engine, selected(), &mods, "addon.jar")
                .is_err()
        );
        assert_eq!(fs::read(mods.join("addon.jar")).unwrap(), b"selected");
        fs::write(mods.join("edited.jar"), b"edited").unwrap();
        assert!(
            bundled
                .publish(&engine, selected(), &mods, "edited.jar")
                .is_err()
        );
        assert_eq!(fs::read(mods.join("edited.jar")).unwrap(), b"edited");
        fs::remove_file(mods.join("link.jar")).unwrap();
        symlink(game.join("config/keep.txt"), mods.join("link.jar")).unwrap();
        assert!(
            bundled
                .publish(&engine, selected(), &mods, "link.jar")
                .is_err()
        );
        assert_eq!(fs::read(game.join("config/keep.txt")).unwrap(), b"original");
        bundled
            .publish(&engine, selected(), &mods, "added.jar")
            .unwrap();
        assert!(
            bundled
                .publish(&engine, selected(), &mods, "added.jar")
                .is_err()
        );
    }

    #[test]
    fn pack_libraries_precede_minecraft_but_main_class_and_tweakers_follow_the_loader() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let mut components = vec![
            json!({"uid":"net.minecraft","version":"1.12.2","important":true}),
            json!({"uid":"net.minecraftforge","version":"14.23.5.2859"}),
        ];
        let library =
            json!({"name":"test:shared:1","MMC-hint":"local","MMC-filename":"shared.jar"});
        let launch = json!({"mainClass":"fixture.Main","+tweakers":["fixture.Tweak"]});
        add_patches(
            root,
            &mut components,
            "Wool",
            "1.0",
            vec![library.clone()],
            launch,
        )
        .unwrap();
        assert_eq!(components.len(), 4);
        assert_eq!(components[1]["uid"], "net.minecraft");
        assert_eq!(components[2]["uid"], "net.minecraftforge");
        let patch = |index: usize| {
            let id = text(&components[index]["uid"]);
            assert!(
                components[index]["custom"] == true && id.starts_with("org.multimc.atlauncher.")
            );
            crate::metadata::document(&root.join(format!("patches/{id}.json"))).unwrap()
        };
        let first = patch(0);
        let last = patch(3);
        assert_eq!(first["name"], "Wool 1.0 (libraries)");
        assert_eq!(first["+libraries"][0], library);
        assert!(first.get("mainClass").is_none());
        assert_eq!(last["mainClass"], "fixture.Main");
        assert_eq!(last["+tweakers"][0], "fixture.Tweak");
        assert!(last.get("+libraries").is_none());
    }
}

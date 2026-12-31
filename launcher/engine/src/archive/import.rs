use super::{
    BOOTSTRAP, MAX_ENTRIES, MAX_EXPANDED, MAX_INDEX, MAX_METADATA, Operation, folder_option,
    normalized, opt_in_file, private_directory, private_file, profile, valid_component, valid_path,
};
use crate::{Config, Engine, Reply, write_atomic, write_config};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
#[cfg(unix)]
use std::os::unix::fs::FileExt;

#[cfg(windows)]
trait FileExt {
    fn read_exact_at(&self, buffer: &mut [u8], offset: u64) -> std::io::Result<()>;
}

#[cfg(windows)]
impl FileExt for File {
    fn read_exact_at(&self, mut buffer: &mut [u8], mut offset: u64) -> std::io::Result<()> {
        use std::os::windows::fs::FileExt;
        while !buffer.is_empty() {
            let count = self.seek_read(buffer, offset)?;
            if count == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            offset += count as u64;
            buffer = &mut buffer[count..];
        }
        Ok(())
    }
}
use std::path::{Path, PathBuf};
use zip::ZipArchive;

const ZIP_ERROR: &str = "Could not open the selected ZIP archive.";
const CONFLICT: &str = "The archive contains conflicting file paths.";
const INVALID: &str = "The archive has conflicting or missing pack metadata.";
const LIMIT: &str = "Could not read or unpack the archive within the size limit.";
const METADATA: &str = "Could not read the instance metadata.";
const MODRINTH: &str = "modrinth.index.json";

#[derive(Default)]
pub(super) struct ArchiveOptions<'a> {
    pub remote: bool,
    pub allow_bundled_mods: Option<bool>,
    pub packwiz: Option<&'a super::PackwizReview>,
    pub minecraft_version: Option<&'a str>,
    pub interactive: bool,
    pub use_template: bool,
}

pub(super) struct Archive {
    zip: ZipArchive<File>,
    entries: Vec<Entry>,
    expanded: u64,
    digest: String,
    remote: bool,
    mrpack: bool,
}

struct Entry {
    path: String,
    index: usize,
    directory: bool,
}

fn open_file(path: &Path) -> Result<File, String> {
    let file = crate::platform_fs::open_read(path)
        .map_err(|_| "Choose a readable local .mrpack or instance .zip file.")?;
    if !file
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_EXPANDED)
    {
        return Err("Could not open the local archive or its staging folder.".into());
    }
    Ok(file)
}

fn snapshot(mut file: File, operation: &Operation) -> Result<(File, String), String> {
    let error = "Could not copy the local archive. Select it again and retry.";
    let size = file.metadata().map_err(|_| error)?.len();
    let mut copy = tempfile::tempfile().map_err(|_| error)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    let mut copied = 0;
    loop {
        operation.check()?;
        let count = file.read(&mut buffer).map_err(|_| error)?;
        if count == 0 {
            break;
        }
        copied += count as u64;
        if copied > size {
            return Err(error.into());
        }
        hash.update(&buffer[..count]);
        copy.write_all(&buffer[..count]).map_err(|_| error)?;
        operation.report((copied * 250 / size) as usize);
    }
    if copied != size {
        return Err(error.into());
    }
    copy.seek(SeekFrom::Start(0)).map_err(|_| error)?;
    Ok((copy, hex::encode(hash.finalize())))
}

impl Archive {
    pub fn open(path: &Path, options: &ArchiveOptions, op: &Operation) -> Result<Self, String> {
        let remote = options.remote;
        let bundled = options.allow_bundled_mods == Some(true);
        if remote && bundled {
            return Err("Bundled mods can only be approved for a locally selected archive.".into());
        }
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mrpack = ext == "mrpack";
        if let Some(review) = options.packwiz
            && (remote
                || ext != "zip"
                || bundled
                || options.use_template
                || review.digest.len() != 64
                || !review
                    .digest
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')))
        {
            return Err("Packwiz setup requires a reviewed local instance ZIP.".into());
        }
        if !path.is_absolute() || !matches!(ext.as_str(), "mrpack" | "zip") {
            return Err("Choose a readable local .mrpack or instance .zip file.".into());
        }
        let (file, digest) = snapshot(open_file(path)?, op)?;
        if options
            .packwiz
            .is_some_and(|review| review.digest != digest)
        {
            return Err(
                "The local archive changed after review. Select it again to continue.".into(),
            );
        }
        let mut archive = Self::scan(file, op)?;
        archive.digest = digest;
        archive.remote = remote;
        archive.mrpack = mrpack;
        Ok(archive)
    }

    pub fn downloaded(path: &Path, op: &Operation) -> Result<Self, String> {
        let mut archive = Self::scan(open_file(path)?, op)?;
        archive.remote = true;
        Ok(archive)
    }

    pub fn scan(file: File, op: &Operation) -> Result<Self, String> {
        let headers = file.try_clone().map_err(|_| ZIP_ERROR)?;
        let mut zip = ZipArchive::new(file).map_err(|_| ZIP_ERROR)?;
        let mut central = zip.central_directory_start();
        let mut entries = Vec::new();
        let mut seen = HashMap::new();
        let mut expanded = 0u64;
        let invalid = "The archive contains links, unsupported entries, or too many files.";
        if zip.len() > MAX_ENTRIES {
            return Err(invalid.into());
        }
        op.report(250);
        for index in 0..zip.len() {
            op.check()?;
            let entry = zip.by_index_raw(index).map_err(|_| ZIP_ERROR)?;
            if !zip::SUPPORTED_COMPRESSION_METHODS.contains(&entry.compression())
                && entry.compression() != zip::CompressionMethod::Lzma
            {
                return Err(invalid.into());
            }
            if entry.central_header_start() != central {
                return Err(CONFLICT.into());
            }
            let mut lengths = [0; 6];
            headers
                .read_exact_at(&mut lengths, central + 28)
                .map_err(|_| ZIP_ERROR)?;
            central += 46
                + lengths
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes(*pair) as u64)
                    .sum::<u64>();
            let directory = entry.is_dir();
            let kind = entry.unix_mode().unwrap_or_default() & 0o170000;
            if entry.is_symlink() || entry.encrypted() || !matches!(kind, 0 | 0o100000 | 0o040000) {
                return Err(invalid.into());
            }
            expanded = expanded
                .checked_add(entry.size())
                .filter(|size| *size <= MAX_EXPANDED)
                .ok_or(LIMIT)?;
            let name = std::str::from_utf8(entry.name_raw())
                .map_err(|_| "The archive contains an invalid file path.")?;
            if directory && matches!(name, "./" | ".") {
                continue;
            }
            let path = name.trim_start_matches("./");
            let path = if directory {
                path.strip_suffix('/').unwrap_or(path)
            } else {
                path
            };
            if !valid_path(path) {
                return Err("The archive contains an invalid file path.".into());
            }
            if seen.insert(normalized(path), directory).is_some() {
                return Err(CONFLICT.into());
            }
            entries.push(Entry {
                path: path.to_owned(),
                index,
                directory,
            });
        }
        let mut signature = [0; 4];
        headers
            .read_exact_at(&mut signature, central)
            .map_err(|_| ZIP_ERROR)?;
        if signature == *b"PK\x01\x02" {
            return Err(CONFLICT.into());
        }
        for path in seen.keys() {
            op.check()?;
            for (index, _) in path.match_indices('/') {
                if seen.get(&path[..index]) == Some(&false) {
                    return Err(CONFLICT.into());
                }
            }
        }
        op.report(400);
        Ok(Self {
            zip,
            entries,
            expanded,
            digest: String::new(),
            remote: false,
            mrpack: false,
        })
    }

    fn contains(&self, name: &str) -> bool {
        self.entries
            .iter()
            .any(|entry| !entry.directory && entry.path == name)
    }

    pub fn metadata(&mut self, path: &str, limit: usize) -> Result<Option<Vec<u8>>, String> {
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| !entry.directory && entry.path == path)
        else {
            return Ok(None);
        };
        let file = crate::zip_entry::by_index(&mut self.zip, entry.index).map_err(|_| METADATA)?;
        let size = file.size();
        if size > limit as u64 {
            return Err(METADATA.into());
        }
        let mut bytes = Vec::new();
        file.take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| METADATA)?;
        if bytes.len() as u64 != size {
            return Err(METADATA.into());
        }
        Ok(Some(bytes))
    }

    pub fn local_modrinth(&mut self) -> Result<Option<(Value, String)>, String> {
        let Some(bytes) = self.metadata(MODRINTH, MAX_INDEX)? else {
            return Ok(None);
        };
        let Ok(manifest) = serde_json::from_slice::<Value>(&bytes) else {
            return Ok(None);
        };
        if !super::managed_manifest(&manifest) {
            return Ok(None);
        }
        Ok(Some((manifest, hex::encode(Sha256::digest(bytes)))))
    }

    pub fn unpack(
        &mut self,
        engine: &Engine,
        options: &ArchiveOptions,
        staging: &Path,
        operation: &Operation,
    ) -> Reply<Option<String>> {
        let manifest = self
            .metadata("manifest.json", MAX_INDEX)?
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        let curse = manifest
            .as_ref()
            .is_some_and(|v| v.get("manifestType").is_some());
        let prism = self.entries.iter().any(|entry| {
            !entry.directory
                && entry.path.ends_with("instance.cfg")
                && entry.path.rsplit('/').next() == Some("instance.cfg")
                && entry.path.split('/').count() <= 2
        });
        let index = self.contains(MODRINTH);
        let technic = self.contains("bin/version.json") || self.contains("bin/modpack.jar");
        if curse && self.remote {
            return Err(
                "CurseForge modpacks can only be imported from local archive files.".into(),
            );
        }
        if [index, prism, curse, technic]
            .iter()
            .filter(|v| **v)
            .count()
            > 1
            || (self.mrpack && !index)
            || (options.packwiz.is_some() && (index || curse || technic))
        {
            return Err(INVALID.into());
        }
        if index {
            let install = super::ModrinthInstall {
                interactive: options.interactive,
                remote: options.remote,
                allow_bundled_mods: options.allow_bundled_mods,
                ..Default::default()
            };
            self.modrinth(engine, &install, staging, operation)
                .map(|(warning, _)| warning)
        } else if curse {
            self.curse(staging, manifest.as_ref().unwrap(), operation)
        } else if technic {
            self.technic(options.minecraft_version, staging, operation)
        } else {
            self.instance(options.packwiz, staging, operation)
        }
    }

    fn extract(
        &mut self,
        destination: &Path,
        operation: &Operation,
        cancel: &dyn Fn() -> bool,
        mut choose: impl FnMut(&str, bool) -> Result<Option<(String, u64)>, String>,
    ) -> Result<(), String> {
        let mut buffer = vec![0; 64 * 1024];
        #[cfg(feature = "qa-fixtures")]
        let mut fixture = operation.fixture.upgrade();
        for (n, entry) in self.entries.iter().enumerate() {
            if cancel() {
                return Err("Aborted".into());
            }
            operation.advance(n + 1, self.entries.len())?;
            let Some((path, limit)) = choose(&entry.path, entry.directory)? else {
                continue;
            };
            let target = destination.join(path);
            if entry.directory {
                fs::create_dir_all(&target)
                    .map_err(|_| "Could not create a folder for the imported archive.")?;
                continue;
            }
            let mut file =
                crate::zip_entry::by_index(&mut self.zip, entry.index).map_err(|_| LIMIT)?;
            let size = file.size();
            if size > limit {
                return Err(LIMIT.into());
            }
            fs::create_dir_all(target.parent().unwrap())
                .map_err(|_| "Could not create a folder for the imported archive.")?;
            let mut output = crate::platform_fs::private_file()
                .create_new(true)
                .write(true)
                .open(target)
                .map_err(|_| "Could not create a file for the imported archive.")?;
            let mut copied = 0;
            loop {
                operation.check()?;
                if cancel() {
                    return Err("Aborted".into());
                }
                let count = file.read(&mut buffer).map_err(|_| LIMIT)?;
                if count == 0 {
                    break;
                }
                copied += count as u64;
                if copied > size {
                    return Err(LIMIT.into());
                }
                output.write_all(&buffer[..count]).map_err(|_| LIMIT)?;
            }
            if copied != size {
                return Err(LIMIT.into());
            }
            #[cfg(feature = "qa-fixtures")]
            if let Some(state) = fixture.take() {
                state.hold_qa_operation("archive-extraction")?;
                operation.check()?;
            }
        }
        Ok(())
    }

    pub fn modrinth(
        &mut self,
        engine: &Engine,
        install: &super::ModrinthInstall,
        staging: &Path,
        operation: &Operation,
    ) -> Reply<(Option<String>, Option<image::DynamicImage>)> {
        let unpacked = tempfile::tempdir().map_err(|_| "Could not prepare the modpack.")?;
        self.unpack_modrinth(unpacked.path(), operation, &|| engine.stopping())?;
        let cancelled = || operation.check().is_err() || engine.stopping();
        engine.import_modrinth_pack(install, staging, unpacked.path(), None, &cancelled)?;
        let warning = engine.prepare_created_instance(staging, None, cancelled)?;
        let icon = if install.source == super::ModrinthSource::VerifiedCatalog && !install.updating
        {
            self.metadata("icon.png", crate::icons::MAX_BYTES as usize)
                .ok()
                .flatten()
                .and_then(|bytes| crate::icons::decode_image(std::io::Cursor::new(bytes)).ok())
                .or_else(|| {
                    crate::icons::image_input(&unpacked.path().join("overrides/icon.png")).ok()
                })
        } else {
            None
        };
        Ok((warning, icon))
    }

    fn unpack_modrinth(
        &mut self,
        path: &Path,
        operation: &Operation,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        if !self.contains(MODRINTH) {
            return Err("The archive does not contain a Modrinth pack index.".into());
        }
        self.extract(path, operation, cancel, |name, dir| {
            if name == MODRINTH {
                return Ok(Some((name.into(), MAX_INDEX as u64)));
            }
            let root = name.split('/').next().unwrap();
            if !matches!(root, "overrides" | "client-overrides")
                || (!dir && name == root)
                || hidden(name, dir)
            {
                return Ok(None);
            }
            Ok(Some((name.into(), MAX_EXPANDED)))
        })
    }

    fn technic(
        &mut self,
        minecraft_version: Option<&str>,
        staging: &Path,
        operation: &Operation,
    ) -> Reply<Option<String>> {
        let game = staging.join("minecraft");
        fs::create_dir_all(&game).map_err(|_| LIMIT)?;
        self.extract(&game, operation, &|| false, |path, dir| {
            game_entry(path, dir, false, true)
        })?;
        super::technic::profile(staging, minecraft_version, operation)?;
        Ok(None)
    }

    fn curse(
        &mut self,
        staging: &Path,
        manifest: &Value,
        operation: &Operation,
    ) -> Reply<Option<String>> {
        let error =
            "Choose a CurseForge v1 modpack with one overrides folder and at most one loader.";
        let mc = &manifest["minecraft"];
        let loaders = mc["modLoaders"]
            .as_array()
            .filter(|items| items.len() <= 1)
            .ok_or(error)?;
        let overrides = manifest["overrides"]
            .as_str()
            .filter(|s| valid_component(s) && !private_directory(s))
            .ok_or(error)?;
        if manifest["manifestType"] != "minecraftModpack" || manifest["manifestVersion"] != 1 {
            return Err(error.into());
        }
        let files = profile::references(&manifest["files"])?;
        let mut components = vec![json!({"uid":"net.minecraft","version":mc["version"]})];
        for loader in loaders {
            let id = loader["id"].as_str().unwrap_or_default();
            let (name, mut version) = id
                .split_once('-')
                .ok_or("Unsupported CurseForge mod loader.")?;
            let uid = profile::LOADERS
                .iter()
                .find(|(_, provider, _)| *provider == name)
                .ok_or("Unsupported CurseForge mod loader.")?
                .0;
            if name == "neoforge" && mc["version"] == "1.20.1" {
                version = version.strip_prefix("1.20.1-").unwrap_or(version);
            }
            if matches!(version, "latest" | "recommended") {
                return Err("Offline imports need an exact loader version.".into());
            }
            components.push(json!({"uid":uid,"version":version}));
        }
        profile::save(staging, components)?;
        let game = staging.join("minecraft");
        fs::create_dir_all(&game).map_err(|_| LIMIT)?;
        let prefix = format!("{overrides}/");
        self.extract(&game, operation, &|| false, |path, dir| {
            let Some(name) = path.strip_prefix(&prefix) else {
                return Ok(None);
            };
            Ok((!hidden(name, dir)).then(|| (name.into(), MAX_EXPANDED)))
        })?;
        let count = files.as_array().unwrap().len();
        if count > 0 {
            write_atomic(
                &staging.join("curseforge-files.json"),
                &serde_json::to_vec(&files).unwrap(),
            )?;
            return Ok(Some(format!(
                "Imported overrides only. {count} CurseForge files were not downloaded. Check curseforge-files.json in the instance folder and install required files before playing."
            )));
        }
        Ok(None)
    }

    fn instance(
        &mut self,
        consent: Option<&super::PackwizReview>,
        staging: &Path,
        operation: &Operation,
    ) -> Reply<Option<String>> {
        let metadata = self
            .entries
            .iter()
            .filter(|entry| {
                !entry.directory
                    && matches!(
                        entry.path.rsplit('/').next(),
                        Some("instance.cfg" | "mmc-pack.json")
                    )
            })
            .collect::<Vec<_>>();
        if metadata.len() > 16 {
            return Err("The ZIP contains too many instance metadata files.".into());
        }
        let roots = metadata
            .iter()
            .filter_map(|entry| entry.path.strip_suffix("instance.cfg"))
            .filter(|prefix| self.contains(&format!("{prefix}mmc-pack.json")))
            .collect::<Vec<_>>();
        if roots.len() != 1 {
            return Err("Choose a ZIP containing one Prism or MultiMC instance.".into());
        }
        let prefix = roots[0].to_owned();
        let settings = self
            .metadata(&format!("{prefix}instance.cfg"), MAX_METADATA)?
            .ok_or(METADATA)?;
        let config = crate::storage::parse_config(
            std::str::from_utf8(&settings).map_err(|_| "The instance settings are invalid.")?,
        )
        .map_err(|_| "The instance settings are invalid.")?;
        if config
            .get("InstanceType")
            .is_some_and(|kind| !kind.is_empty() && kind != "OneSix")
        {
            return Err("This legacy instance type cannot be imported.".into());
        }
        let bytes = self
            .metadata(&format!("{prefix}mmc-pack.json"), MAX_METADATA)?
            .ok_or(METADATA)?;
        let profile = profile::portable(
            &serde_json::from_slice(&bytes)
                .map_err(|_| "The instance has an invalid Minecraft component profile.")?,
        )?;
        let bootstrap = ["minecraft", ".minecraft"]
            .iter()
            .any(|folder| self.contains(&format!("{prefix}{folder}/{BOOTSTRAP}")));
        let setup = (!self.remote && bootstrap)
            .then(|| packwiz(&config))
            .flatten();
        if let Some((_, scheme, host)) = &setup
            && consent.is_none()
        {
            return Err(format!(
                "PACKWIZ_CONFIRMATION_REQUIRED:{}:{scheme}:{host}",
                self.digest
            ));
        }
        if setup.is_none() && consent.is_some() {
            return Err("The archive no longer has a supported Packwiz setup.".into());
        }
        let trust = consent.is_some_and(|review| review.trust);
        let mut source = None;
        let game = staging.join("minecraft");
        fs::create_dir_all(&game).map_err(|_| LIMIT)?;
        self.extract(&game, operation, &|| false, |path, dir| {
            let Some(relative) = path.strip_prefix(&prefix) else {
                return Ok(None);
            };
            let (folder, tail) = relative.split_once('/').unwrap_or((relative, ""));
            if folder == "patches" && !dir {
                return Err("Instances with custom launcher components cannot be imported.".into());
            }
            if !matches!(folder, "minecraft" | ".minecraft") {
                return Ok(None);
            }
            if source.as_deref().is_some_and(|current| current != folder) {
                return Err("The ZIP contains multiple Minecraft directories.".into());
            }
            source = Some(folder.to_owned());
            game_entry(tail, dir, trust, false)
        })?;
        write_atomic(
            &staging.join("mmc-pack.json"),
            &serde_json::to_vec_pretty(&profile).unwrap(),
        )?;
        let mut output = Config::new();
        if trust {
            output.insert("OverrideCommands".into(), "true".into());
            output.insert("PreLaunchCommand".into(), setup.unwrap().0);
            for key in ["PreLoadCommand", "PostExitCommand", "WrapperCommand"] {
                output.insert(key.into(), String::new());
            }
            write_config(&staging.join("instance.cfg"), &output)?;
        }
        let omitted = (!trust && bootstrap)
            || [
                "PreLaunchCommand",
                "PreLoadCommand",
                "PostExitCommand",
                "WrapperCommand",
            ]
            .iter()
            .any(|key| {
                (!trust || *key != "PreLaunchCommand")
                    && config.get(*key).is_some_and(|s| !s.is_empty())
            });
        Ok(omitted.then(|| {
            "Imported without the archive's unsupported or unapproved launch commands.".to_owned()
        }))
    }
}

fn hidden(path: &str, directory: bool) -> bool {
    path.split('/').any(private_directory)
        || (!directory && private_file(path.rsplit('/').next().unwrap()))
}

fn technic_catalog_entry(path: &str, dir: bool) -> Result<Option<(String, u64)>, String> {
    if hidden(path, dir) || path.eq_ignore_ascii_case(BOOTSTRAP) {
        return Ok(None);
    }
    let entry = game_entry(path, dir, false, true)?;
    Ok(Some(entry.unwrap_or_else(|| (path.into(), MAX_EXPANDED))))
}

fn game_entry(
    path: &str,
    dir: bool,
    trust: bool,
    technic: bool,
) -> Result<Option<(String, u64)>, String> {
    if path.is_empty() || hidden(path, dir) {
        return Ok(None);
    }
    let top = path.split('/').next().unwrap();
    if folder_option(top).is_some() {
        if top == path && !dir {
            return Err("A selected Minecraft content folder is not a directory.".into());
        }
        return Ok(Some((path.into(), MAX_EXPANDED)));
    }
    if !(opt_in_file(path)
        || matches!(path, "bin/modpack.jar" | "bin/version.json")
        || trust && path == BOOTSTRAP)
    {
        return Ok(None);
    }
    if dir {
        return Err("A selected Minecraft content file is not a regular file.".into());
    }
    let limit = if path == BOOTSTRAP {
        MAX_INDEX as u64
    } else if technic && path == "bin/version.json" {
        MAX_METADATA as u64
    } else {
        MAX_EXPANDED
    };
    Ok(Some((path.into(), limit)))
}

fn packwiz(config: &Config) -> Option<(String, String, String)> {
    if !matches!(config.get("OverrideCommands")?.as_str(), "true" | "1") {
        return None;
    }
    let command = config.get("PreLaunchCommand")?;
    let pattern = regex::Regex::new(r#"\A(?:\"\$INST_JAVA\"|\$INST_JAVA)[ \t]+-jar[ \t]+(?:\"\$INST_MC_DIR/packwiz-installer-bootstrap\.jar\"|\"packwiz-installer-bootstrap\.jar\"|packwiz-installer-bootstrap\.jar)[ \t]+(-g[ \t]+)?(?:\"([^\" \t]+)\"|([^\" \t]+))[ \t]*\z"#).ok()?;
    let captures = pattern.captures(command)?;
    let raw = captures.get(2).or_else(|| captures.get(3))?.as_str();
    if raw.len() > 2048
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._~:/%+-".contains(&b))
    {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    let host = url.host_str()?;
    if !matches!(url.scheme(), "http" | "https")
        || host.len() > 253
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        || url.path_segments()?.next_back()? != "pack.toml"
        || url.port() == Some(0)
    {
        return None;
    }
    let flags = if captures.get(1).is_some() { "-g " } else { "" };
    Some((
        format!("\"$INST_JAVA\" -jar {BOOTSTRAP} {flags}{url}"),
        url.scheme().into(),
        host.into(),
    ))
}

impl Engine {
    pub(crate) fn stage_technic_archives(
        &self,
        minecraft_version: Option<&str>,
        root: &Path,
        files: &[std::path::PathBuf],
    ) -> Reply<Option<String>> {
        let operation = Operation::default();
        let game = root.join("minecraft");
        fs::create_dir_all(&game).map_err(|_| LIMIT)?;
        let mut expanded = 0u64;
        for (index, file) in files.iter().enumerate() {
            if self.stopping() {
                return Err("Aborted".into());
            }
            let mut archive = Archive::downloaded(file, &operation)?;
            expanded = expanded
                .checked_add(archive.expanded)
                .filter(|size| *size <= MAX_EXPANDED)
                .ok_or(LIMIT)?;
            if index == 0 {
                archive.extract(
                    &game,
                    &operation,
                    &|| self.stopping(),
                    technic_catalog_entry,
                )?;
                continue;
            }
            let unpacked = tempfile::tempdir_in(root).map_err(|_| LIMIT)?;
            archive.extract(
                unpacked.path(),
                &operation,
                &|| self.stopping(),
                technic_catalog_entry,
            )?;
            for entry in &archive.entries {
                if self.stopping() {
                    return Err("Aborted".into());
                }
                let source = unpacked.path().join(&entry.path);
                if !source.exists() {
                    continue;
                }
                let target = game.join(&entry.path);
                if entry.directory {
                    fs::create_dir_all(&target).map_err(|_| LIMIT)?;
                    continue;
                }
                fs::create_dir_all(target.parent().unwrap()).map_err(|_| LIMIT)?;
                fs::rename(source, target).map_err(|_| LIMIT)?;
            }
        }
        super::technic::profile(root, minecraft_version, &operation)?;
        Ok(None)
    }

    pub(crate) fn extract_atl(
        &self,
        file: &Path,
        target: &Path,
        source: &str,
        single: bool,
        mut prepare_file: impl FnMut(&Path) -> Result<(), String>,
    ) -> Result<Vec<PathBuf>, String> {
        let op = Operation::default();
        let mut archive = Archive::downloaded(file, &op)?;
        let source = source.trim_matches('/');
        if !source.is_empty() && !valid_path(source) {
            return Err("Invalid ATLauncher extraction path.".into());
        }
        let prefix = format!("{source}/");
        let mut copied = false;
        let mut paths = Vec::new();
        archive.extract(target, &op, &|| self.stopping(), |name, dir| {
            if self.stopping() {
                return Err("Aborted".into());
            }
            let relative = if single {
                if name != source || dir {
                    return Ok(None);
                }
                name
            } else if source.is_empty() {
                name
            } else {
                let Some(tail) = name.strip_prefix(&prefix) else {
                    return Ok(None);
                };
                tail
            };
            if hidden(relative, dir) {
                return Ok(None);
            }
            let path = crate::metadata::files::child(target, relative)?;
            copied = true;
            if !dir {
                prepare_file(&path)?;
                paths.push(path);
            }
            Ok(Some((relative.to_owned(), MAX_EXPANDED)))
        })?;
        if !copied && !source.is_empty() {
            return Err("The ATLauncher archive does not contain the requested path.".into());
        }
        Ok(paths)
    }

    pub(crate) fn extract_modrinth(
        &self,
        file: &Path,
        unpacked: &Path,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let op = Operation::default();
        if cancel() {
            return Err(super::CANCELLED.into());
        }
        let mut archive = Archive::downloaded(file, &op)?;
        archive.unpack_modrinth(unpacked, &op, cancel)?;
        if cancel() {
            return Err(super::CANCELLED.into());
        }
        Ok(())
    }
}

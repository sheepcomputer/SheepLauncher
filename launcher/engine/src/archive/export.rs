use super::{
    MAX_DEPTH, MAX_ENTRIES, MAX_EXPANDED, MAX_METADATA, folder_option, fs::Folder, normalized,
    opt_in_file, private_directory, private_file, profile, valid_component,
};
use crate::platform_fs::{
    EntryMetadata, Metadata as Stat, MetadataExt, Snapshot, rename_at, unlink_at,
};
use crate::{Engine, Reply, game_root, read_config};
use std::io::ErrorKind;

#[derive(Clone, Copy, PartialEq)]
enum FileType {
    Directory,
    RegularFile,
    Other,
}

fn kind(meta: &EntryMetadata) -> FileType {
    if meta.is_dir() {
        FileType::Directory
    } else if meta.is_file() {
        FileType::RegularFile
    } else {
        FileType::Other
    }
}
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use zip::{ZipWriter, write::SimpleFileOptions};

const LINK: &str =
    "A selected instance file is linked, unreadable, or exceeds the archive size limit.";
const STALE: &str =
    "Some selected files are no longer available. Refresh the file list and try again.";
const SAVE: &str = "Could not save the instance ZIP.";
const CHANGED: &str = "The staged ZIP changed during export. Check the destination and try again.";
const EXISTING: &str = "Choose an export filename that does not already exist.";

#[derive(Clone, Debug)]
pub enum ExportFormat {
    Instance,
    Modrinth {
        name: String,
        version: String,
        summary: String,
    },
    CurseForge {
        name: String,
        version: String,
        author: String,
        references: bool,
    },
}

#[derive(Clone)]
pub struct ExportSelection {
    pub files: BTreeSet<String>,
    pub include_directories: bool,
}

#[derive(Clone)]
pub struct ExportRequest {
    pub instance_id: String,
    pub path: PathBuf,
    pub format: ExportFormat,
    pub selection: Option<ExportSelection>,
}

pub struct ArchivePreview {
    pub files: Vec<String>,
    pub sizes: Vec<u64>,
}

impl ArchivePreview {
    pub fn default_file(path: &str) -> bool {
        !opt_in_file(path) && !path.starts_with("saves/")
    }
}

impl ExportFormat {
    fn validate(&self) -> Reply<()> {
        let (name, version) = match self {
            Self::Instance => return Ok(()),
            Self::Modrinth {
                name,
                version,
                summary,
            } => {
                if summary.trim().encode_utf16().count() > 4096 {
                    return Err("Invalid pack summary.".into());
                }
                (name, version)
            }
            Self::CurseForge {
                name,
                version,
                author,
                ..
            } => {
                if author.trim().encode_utf16().count() > 128 {
                    return Err("Invalid pack format, author or version.".into());
                }
                (name, version)
            }
        };
        if version.trim().is_empty() || version.trim().encode_utf16().count() > 128 {
            return Err("Invalid pack format, author or version.".into());
        }
        if name.trim().encode_utf16().count() > 256 {
            return Err("Invalid pack name.".into());
        }
        Ok(())
    }

    fn prefix(&self) -> &'static str {
        if matches!(self, Self::Instance) {
            "minecraft/"
        } else {
            "overrides/"
        }
    }

    fn pack_index(&self, folder: &Folder, profile: &Value, name: &str) -> Reply<Value> {
        let mut dependencies = json!({});
        let mut loaders = Vec::new();
        let components = profile["components"].as_array().unwrap();
        for item in components {
            if item["uid"] == "net.minecraft" {
                dependencies["minecraft"] = item["version"].clone();
            }
        }
        for item in components {
            if item["disabled"] == true {
                continue;
            }
            let uid = item["uid"].as_str().unwrap();
            if uid == "com.mumfrey.liteloader" {
                return Err("Use an instance ZIP to export LiteLoader.".into());
            }
            let Some((_, curse, modrinth)) =
                profile::LOADERS.iter().find(|(key, _, _)| *key == uid)
            else {
                continue;
            };
            let version = item["version"]
                .as_str()
                .filter(|s| !s.is_empty() && loaders.is_empty())
                .ok_or("Choose one loader with an exact version.")?;
            dependencies[*modrinth] = json!(version);
            let prefix = if *curse == "neoforge" && dependencies["minecraft"] == "1.20.1" {
                "neoforge-1.20.1"
            } else {
                *curse
            };
            loaders.push(json!({"id":format!("{prefix}-{version}"),"primary":true}));
        }
        let fallback_name = name;
        let name = match self {
            Self::Modrinth { name, .. } | Self::CurseForge { name, .. }
                if !name.trim().is_empty() =>
            {
                name.trim()
            }
            _ => fallback_name,
        };
        if let Self::Modrinth {
            version, summary, ..
        } = self
        {
            let mut index = json!({"formatVersion":1,"game":"minecraft","name":name,"versionId":version.trim(),"dependencies":dependencies,"files":[]});
            if !summary.trim().is_empty() {
                index["summary"] = json!(summary.trim());
            }
            return Ok(index);
        }
        let Self::CurseForge {
            version,
            author,
            references,
            ..
        } = self
        else {
            return Err("Instance archives do not use a pack index.".into());
        };
        let files = if *references {
            let bytes = folder
                .read("curseforge-files.json", MAX_METADATA)
                .ok_or("No saved CurseForge file references were found.")?;
            let files = profile::references(
                &serde_json::from_slice(&bytes).map_err(|_| "Invalid CurseForge file list.")?,
            )?;
            if files.as_array().unwrap().is_empty() {
                return Err("No saved CurseForge file references were found.".into());
            }
            files
        } else {
            json!([])
        };
        Ok(
            json!({"manifestType":"minecraftModpack","manifestVersion":1,"version":version.trim(),"name":name,"author":author.trim(),"files":files,
            "overrides":"overrides","minecraft":{"version":dependencies["minecraft"],"modLoaders":loaders}}),
        )
    }
}

struct Contents<'a> {
    format: &'a ExportFormat,
    selection: Option<&'a ExportSelection>,
    engine: &'a Engine,
    writer: Option<ZipWriter<File>>,
    files: Vec<String>,
    sizes: Vec<u64>,
    preview_bytes: usize,
    expanded: u64,
    written: usize,
    seen: HashSet<String>,
}

impl<'a> Contents<'a> {
    fn new(
        engine: &'a Engine,
        format: &'a ExportFormat,
        selection: Option<&'a ExportSelection>,
        writer: Option<ZipWriter<File>>,
    ) -> Self {
        Self {
            engine,
            format,
            selection,
            writer,
            files: Vec::new(),
            sizes: Vec::new(),
            preview_bytes: 0,
            expanded: 0,
            written: 0,
            seen: HashSet::new(),
        }
    }

    fn walk(&mut self, folder: &Folder, game: &str) -> Result<(), String> {
        let game = match folder.child(game) {
            Ok(game) => game,
            Err(e) if e.kind() == ErrorKind::NotFound => return self.verify(),
            Err(_) => return Err("Could not open the Minecraft folder.".into()),
        };
        let include_saves = self.writer.is_none()
            || self
                .selection
                .is_some_and(|s| s.files.iter().any(|path| path.starts_with("saves/")));
        for name in game.names()? {
            if folder_option(&name).is_some_and(|key| key != "saves" || include_saves) {
                self.add(&game, &name, &name, Some(FileType::Directory), 2)?;
            } else if opt_in_file(&name)
                && (self.writer.is_none()
                    || self.selection.is_some_and(|s| s.files.contains(&name)))
            {
                self.add(&game, &name, &name, Some(FileType::RegularFile), 2)?;
            } else if name == "bin" {
                let bin = game
                    .child("bin")
                    .map_err(|_| "Could not open the Minecraft bin folder.")?;
                for file in ["modpack.jar", "version.json"] {
                    if !matches!(bin.metadata(file), Err(e) if e.kind() == ErrorKind::NotFound) {
                        self.add(
                            &bin,
                            file,
                            &format!("bin/{file}"),
                            Some(FileType::RegularFile),
                            3,
                        )?;
                    }
                }
            }
        }
        self.verify()
    }

    fn verify(&self) -> Result<(), String> {
        if self.writer.is_some()
            && self
                .selection
                .is_some_and(|selection| selection.files.len() != self.written)
        {
            return Err(STALE.into());
        }
        Ok(())
    }

    fn add(
        &mut self,
        parent: &Folder,
        name: &str,
        relative: &str,
        expected: Option<FileType>,
        depth: usize,
    ) -> Result<(), String> {
        if self.engine.stopping() {
            return Err("Aborted".into());
        }
        let path = format!("{}{relative}", self.format.prefix());
        if !valid_component(name)
            || self.seen.len() >= MAX_ENTRIES - 3
            || depth > MAX_DEPTH
            || path.encode_utf16().count() > 4096
        {
            return Err(
                "A selected instance file has an invalid path or exceeds the archive limits."
                    .into(),
            );
        }
        if !self.seen.insert(normalized(&path)) {
            return Err("Selected instance files have conflicting paths.".into());
        }
        let info = parent
            .metadata(name)
            .map_err(|_| "Could not read a selected instance file.")?;
        let kind = kind(&info);
        if private_directory(name) || (kind != FileType::Directory && private_file(name)) {
            return Ok(());
        }
        if expected == Some(FileType::Directory) && kind != FileType::Directory {
            return Err(
                "A selected Minecraft content folder is linked or is not a directory.".into(),
            );
        }
        if expected == Some(FileType::RegularFile) && kind != FileType::RegularFile {
            return Err(
                "A selected Minecraft content file is linked or is not a regular file.".into(),
            );
        }
        if kind == FileType::Directory {
            let folder = parent.child(name).map_err(|_| LINK)?;
            if let Some(writer) = &mut self.writer
                && self
                    .selection
                    .is_none_or(|selection| selection.include_directories)
            {
                writer
                    .add_directory(path, SimpleFileOptions::default())
                    .map_err(|_| SAVE)?;
            }
            for child in folder.names()? {
                self.add(
                    &folder,
                    &child,
                    &format!("{relative}/{child}"),
                    None,
                    depth + 1,
                )?;
            }
            return Ok(());
        }
        if self
            .selection
            .is_some_and(|selection| !selection.files.contains(relative))
        {
            return Ok(());
        }
        let Some(writer) = &mut self.writer else {
            if kind != FileType::RegularFile || info.nlink() != 1 {
                return Err("A selected instance file is linked or is not a regular file.".into());
            }
            self.preview_bytes += relative.len();
            if self.files.len() >= 5000 || self.preview_bytes > 500000 {
                return Err("Too many files to preview.".into());
            }
            self.files.push(relative.to_owned());
            self.sizes.push(info.len());
            return Ok(());
        };
        let file = parent.file(name).map_err(|_| LINK)?;
        let metadata = file.snapshot().map_err(|_| LINK)?;
        if metadata.dev() != info.dev() || metadata.ino() != info.ino() {
            return Err(STALE.into());
        }
        let size = metadata.len();
        if size > MAX_EXPANDED - self.expanded {
            return Err(LINK.into());
        }
        self.expanded += size;
        writer
            .start_file(
                path,
                SimpleFileOptions::default().large_file(size >= u32::MAX as u64),
            )
            .map_err(|_| SAVE)?;
        super::fs::copy_regular(file, writer, &|| self.engine.stopping()).map_err(|_| LINK)?;
        let current = parent.metadata(name).map_err(|_| STALE)?;
        if current.dev() != info.dev()
            || current.ino() != info.ino()
            || current.mtime() != info.mtime()
            || current.mtime_nsec() != info.mtime_nsec()
            || current.ctime() != info.ctime()
            || current.ctime_nsec() != info.ctime_nsec()
            || current.len() != info.len()
        {
            return Err(STALE.into());
        }
        self.written += 1;
        Ok(())
    }
}

fn add_file(writer: &mut ZipWriter<File>, name: &str, data: &[u8]) -> Result<(), String> {
    writer
        .start_file(name, SimpleFileOptions::default())
        .map_err(|_| SAVE)?;
    writer.write_all(data).map_err(|_| SAVE.into())
}

fn export_zip(
    engine: &Engine,
    folder: &Folder,
    game: &str,
    request: &ExportRequest,
    file: File,
    name: &str,
    icon: &str,
) -> Result<(), String> {
    match folder.child("patches") {
        Ok(patches) => {
            if patches
                .names()?
                .iter()
                .any(|e| e.to_ascii_lowercase().ends_with(".json"))
            {
                return Err("Instances with custom launcher components cannot be exported.".into());
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(_) => return Err("Could not read the launcher components.".into()),
    }
    let bytes = folder
        .read("mmc-pack.json", MAX_METADATA)
        .ok_or("Could not read the launcher components.")?;
    let profile = profile::portable(
        &serde_json::from_slice(&bytes)
            .map_err(|_| "The instance has an invalid Minecraft component profile.")?,
    )?;
    let mut writer = ZipWriter::new(file);
    if matches!(request.format, ExportFormat::Instance) {
        let config = crate::Config::from([
            ("name".into(), name.into()),
            ("iconKey".into(), icon.into()),
            ("InstanceType".into(), "OneSix".into()),
        ]);
        let temp = tempfile::tempdir().map_err(|_| SAVE)?;
        let cfg = temp.path().join("instance.cfg");
        crate::write_config(&cfg, &config)?;
        add_file(
            &mut writer,
            "instance.cfg",
            &std::fs::read(cfg).map_err(|_| SAVE)?,
        )?;
        add_file(
            &mut writer,
            "mmc-pack.json",
            &serde_json::to_vec_pretty(&profile).unwrap(),
        )?;
    } else {
        let index = request.format.pack_index(folder, &profile, name)?;
        let filename = if matches!(request.format, ExportFormat::Modrinth { .. }) {
            "modrinth.index.json"
        } else {
            "manifest.json"
        };
        add_file(
            &mut writer,
            filename,
            &serde_json::to_vec_pretty(&index).unwrap(),
        )?;
    }
    writer
        .add_directory(request.format.prefix(), SimpleFileOptions::default())
        .map_err(|_| SAVE)?;
    let mut contents = Contents::new(
        engine,
        &request.format,
        request.selection.as_ref(),
        Some(writer),
    );
    contents.walk(folder, game)?;
    contents
        .writer
        .take()
        .unwrap()
        .finish()
        .map_err(|_| SAVE)?
        .sync_all()
        .map_err(|_| SAVE.into())
}

fn matches_zip(target: &Folder, name: &str, original: &Stat, renamed: bool) -> bool {
    target.metadata(name).is_ok_and(|current| {
        kind(&current) == FileType::RegularFile
            && current.nlink() == 1
            && current.dev() == original.dev()
            && current.ino() == original.ino()
            && current.len() == original.len()
            && current.mtime() == original.mtime()
            && current.mtime_nsec() == original.mtime_nsec()
            && (renamed
                || (current.ctime() == original.ctime()
                    && current.ctime_nsec() == original.ctime_nsec()))
    })
}

fn publish_zip(
    target: &Folder,
    path: &Path,
    filename: &str,
    temporary: &str,
    file: &File,
    ready: impl FnOnce() -> Reply<()>,
) -> Reply<()> {
    let staged = file.snapshot().map_err(|_| SAVE)?;
    let publish = || {
        ready()?;
        let parent = path
            .parent()
            .ok_or(SAVE)?
            .canonicalize()
            .map_err(|_| SAVE)?;
        let current = Folder::open(&parent)
            .and_then(|f| f.0.snapshot())
            .map_err(|_| SAVE)?;
        let original = target.0.snapshot().map_err(|_| SAVE)?;
        if current.dev() != original.dev() || current.ino() != original.ino() {
            return Err("The export folder changed. Choose the destination again.".into());
        }
        if !matches_zip(target, temporary, &staged, false) {
            return Err(CHANGED.into());
        }
        rename_at(&target.0, temporary, &target.0, filename, false).map_err(|e| {
            if e.kind() == ErrorKind::AlreadyExists {
                EXISTING
            } else {
                SAVE
            }
        })?;
        if !matches_zip(target, filename, &staged, true) {
            return Err(CHANGED.into());
        }
        Ok(())
    };
    let result = publish();
    if result.is_err() && matches_zip(target, temporary, &staged, false) {
        unlink_at(&target.0, temporary).map_err(|_| SAVE)?;
    }
    result
}

impl Engine {
    pub fn instances_export_preview(&self, id: String) -> Reply<ArchivePreview> {
        self.with_export_source(&id, |_, folder, game| {
            let mut preview = Contents::new(self, &ExportFormat::Instance, None, None);
            preview.walk(folder, game)?;
            Ok(ArchivePreview {
                files: preview.files,
                sizes: preview.sizes,
            })
        })
    }

    fn with_export_source<T>(
        &self,
        id: &str,
        read: impl FnOnce(&Path, &Folder, &str) -> Reply<T>,
    ) -> Reply<T> {
        if self.running(id) {
            return Err("Stop the instance before exporting it".into());
        }
        let _lock = self.lock_instance(id)?;
        let instance = self.instance(id)?;
        let folder =
            Folder::open(&instance).map_err(|_| "The instance folder is no longer available.")?;
        let game = game_root(&instance);
        let game = game
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Could not open the Minecraft folder.")?;
        read(&instance, &folder, game)
    }

    pub fn instances_export(&self, request: ExportRequest) -> Reply<()> {
        request.format.validate()?;
        if request
            .selection
            .as_ref()
            .is_some_and(|s| s.files.len() > 5000)
        {
            return Err("Invalid file selection.".into());
        }
        let _staging = self.begin_staging()?;
        self.with_export_source(&request.instance_id, |instance, folder, game| {
            let id = request.instance_id.as_str();
            let invalid =
                "Choose a new archive with the correct extension outside the instance folder.";
            let path = &request.path;
            let ext = if matches!(request.format, ExportFormat::Modrinth { .. }) {
                "mrpack"
            } else {
                "zip"
            };
            if !path.is_absolute()
                || path.components().any(|part| part == Component::ParentDir)
                || !path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case(ext))
            {
                return Err(invalid.into());
            }
            let filename = path
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| valid_component(s))
                .ok_or(invalid)?;
            let parent = path
                .parent()
                .ok_or(invalid)?
                .canonicalize()
                .map_err(|_| invalid)?;
            if parent.starts_with(instance) {
                return Err(invalid.into());
            }
            let target =
                Folder::open(&parent).map_err(|_| "Could not open the export destination.")?;
            if !matches!(target.metadata(filename), Err(e) if e.kind() == ErrorKind::NotFound) {
                return Err(EXISTING.into());
            }
            let config = read_config(&instance.join("instance.cfg"))?;
            let name = config.get("name").map(String::as_str).unwrap_or(id);
            let icon = config
                .get("iconKey")
                .map(String::as_str)
                .filter(|s| crate::icons::builtin(s))
                .unwrap_or("default");
            let temp = format!(".sheep-export-{}", uuid::Uuid::new_v4().simple());
            let file = target
                .output(&temp, 0o600)
                .map_err(|_| "Could not create a temporary file for the instance export.")?;
            let result = file
                .try_clone()
                .map_err(|_| SAVE.to_owned())
                .and_then(|writer| export_zip(self, folder, game, &request, writer, name, icon));
            publish_zip(&target, path, filename, &temp, &file, || {
                result?;
                #[cfg(feature = "qa-fixtures")]
                self.hold_qa_operation("stage-instance-export")?;
                if self.stopping() {
                    return Err("Aborted".into());
                }
                Ok(())
            })
        })
    }
}

#[cfg(test)]
mod publication_tests {
    use super::*;
    use std::fs;

    #[test]
    fn altered_archive_is_never_published_or_removed_on_quit() {
        for replace in [false, true] {
            for abort in [false, true] {
                let root = tempfile::tempdir().unwrap();
                let folder = Folder::open(root.path()).unwrap();
                let path = root.path().join("instance.zip");
                let pending = root.path().join(".pending");
                let mut file = folder.output(".pending", 0o600).unwrap();
                file.write_all(b"zip").unwrap();
                file.sync_all().unwrap();
                let result = publish_zip(&folder, &path, "instance.zip", ".pending", &file, || {
                    if replace {
                        fs::remove_file(&pending).unwrap();
                        fs::write(&pending, b"zip").unwrap();
                    } else {
                        fs::write(&pending, b"external").unwrap();
                    }
                    if abort { Err("Aborted".into()) } else { Ok(()) }
                });
                assert_eq!(result.unwrap_err(), if abort { "Aborted" } else { CHANGED });
                assert!(!path.exists());
                assert_eq!(
                    fs::read(pending).unwrap(),
                    if replace { &b"zip"[..] } else { b"external" }
                );
            }
        }
    }

    #[test]
    fn late_conflicts_do_not_publish_into_the_wrong_folder_or_overwrite_a_file() {
        for moved in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let parent = root.path().join("destination");
            let previous = root.path().join("previous");
            fs::create_dir(&parent).unwrap();
            let replace_parent = || {
                fs::rename(&parent, &previous).unwrap();
                fs::create_dir(&parent).unwrap();
            };
            // Windows blocks moving a directory with an open child. Reopen the
            // original directory after the move to exercise the same identity check.
            let folder = if cfg!(windows) && moved {
                replace_parent();
                Folder::open(&previous).unwrap()
            } else {
                Folder::open(&parent).unwrap()
            };
            let path = parent.join("instance.zip");
            let file = folder.output(".pending", 0o600).unwrap();
            let result = publish_zip(&folder, &path, "instance.zip", ".pending", &file, || {
                if cfg!(unix) && moved {
                    replace_parent();
                }
                fs::write(&path, b"external").unwrap();
                Ok(())
            });
            let error = result.unwrap_err();
            if moved {
                assert!(error.contains("folder changed"));
                assert!(!previous.join("instance.zip").exists());
                assert!(!previous.join(".pending").exists());
            } else {
                assert_eq!(error, EXISTING);
            }
            assert_eq!(fs::read(path).unwrap(), b"external");
            assert!(!parent.join(".pending").exists());
        }
    }
}

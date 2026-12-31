use super::{
    digest, identity, listing::capabilities, move_instance_directory, new_id, safe_game,
    valid_label,
};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{
    Engine, Reply, read_config, storage::documents::Directory, write_atomic, write_config,
};
use serde_json::json;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const ROOT_ERROR: &str = "The selected instance folder is no longer available.";
const TEMPLATE_ERROR: &str = "The configured instance template is unavailable.";
const ICON_ERROR: &str = "Choose a built-in or installed custom instance icon.";

struct StagedInstance {
    temp: tempfile::TempDir,
    directory: Directory,
}

impl StagedInstance {
    fn new(parent: &Path) -> Reply<Self> {
        let mut temp = tempfile::Builder::new()
            .disable_cleanup(true)
            .tempdir_in(parent)
            .map_err(|error| error.to_string())?;
        let directory = Directory::open(temp.path(), ROOT_ERROR, ROOT_ERROR)?;
        temp.disable_cleanup(false);
        Ok(Self { temp, directory })
    }

    fn publish(mut self, destination: &Path, save: impl FnOnce() -> Reply<()>) -> Reply<()> {
        let opened = &self.directory.directory;
        let path = self.temp.path();
        move_instance_directory(opened, path, destination)?;
        self.temp.disable_cleanup(true);
        if let Err(error) = save() {
            move_instance_directory(opened, destination, self.temp.path()).map_err(|_| {
                format!("{error} Could not roll back the new instance. Check the library before retrying.")
            })?;
            self.temp.disable_cleanup(false);
            return Err(error);
        }
        Ok(())
    }
}

impl Drop for StagedInstance {
    fn drop(&mut self) {
        if !self.directory.current_directory() {
            self.temp.disable_cleanup(true);
        }
    }
}

struct Destination<'a> {
    name: &'a str,
    group: &'a str,
    icon: &'a str,
    root: Option<&'a str>,
    template: Option<&'a str>,
}

#[derive(Clone, Default)]
pub struct CreationSettings {
    pub name: String,
    pub group: String,
    pub icon: Option<String>,
    pub root: Option<String>,
    pub template_id: Option<String>,
}

#[derive(Debug)]
pub struct InstalledInstance {
    pub id: String,
    pub warning: Option<String>,
}

#[derive(Debug)]
pub enum CreationOutcome {
    Created(InstalledInstance),
    Updated(InstalledInstance),
    Cancelled,
}

pub struct CreationRoot {
    pub path: String,
    pub primary: bool,
}

pub struct CreationRoots {
    pub roots: Vec<CreationRoot>,
    pub last_used: String,
}

fn usable_root(path: &Path) -> bool {
    let writable = |folder: &Path| {
        folder
            .linked_snapshot()
            .is_ok_and(|m| m.is_dir() && crate::platform_fs::writable(&m))
            && folder.canonicalize().ok().as_deref() == Some(folder)
    };
    let staging = path.join(".tmp");
    writable(path)
        && (writable(&staging)
            || staging
                .linked_snapshot()
                .is_err_and(|e| e.kind() == ErrorKind::NotFound))
}

fn check_tree(path: &Path, destination: bool) -> Result<bool, String> {
    let metadata = path.linked_snapshot().map_err(|e| e.to_string())?;
    if metadata.is_dir() {
        let mut has_files = false;
        for entry in fs::read_dir(path).map_err(|e| e.to_string())? {
            has_files |= check_tree(&entry.map_err(|e| e.to_string())?.path(), destination)?;
        }
        Ok(has_files)
    } else if metadata.is_file() && (!destination || metadata.nlink() == 1) {
        Ok(true)
    } else {
        Err("Instances containing symbolic links or special files cannot be copied.".into())
    }
}

impl Engine {
    fn template(&self) -> Option<(PathBuf, String)> {
        let global = self.effective_global().ok()?;
        if global["TemplateDir"].is_empty() {
            return None;
        }
        let path = self.data.join(&global["TemplateDir"]);
        let meta = path.linked_snapshot().ok()?;
        if !meta.is_dir() || !crate::platform_fs::readable(&meta) {
            return None;
        }
        let path = path.canonicalize().ok()?;
        for root in self.roots().ok()? {
            let staging = root.join(".tmp");
            if root.starts_with(&path) || staging.is_symlink() || path.starts_with(&staging) {
                return None;
            }
        }
        let hash = digest(format!("{}:{}:{}", path.to_str()?, meta.dev(), meta.ino()).as_bytes());
        Some((path, hash))
    }

    pub fn instances_template(&self, _: ()) -> Reply<Option<String>> {
        Ok(self.template().map(|(_, hash)| hash))
    }

    pub fn instances_creation_roots(&self, _: ()) -> Reply<CreationRoots> {
        let roots = self
            .roots()?
            .into_iter()
            .enumerate()
            .filter(|(_, path)| usable_root(path))
            .map(|(i, path)| {
                Ok(CreationRoot {
                    path: path
                        .into_os_string()
                        .into_string()
                        .map_err(|_| ROOT_ERROR)?,
                    primary: i == 0,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut last_used = self
            .global()?
            .remove("LastUsedInstDirForNewInstance")
            .unwrap_or_default();
        if !last_used.is_empty()
            && !roots.iter().any(|r| r.path == last_used)
            && let Ok(paths) = crate::storage::configured_roots(
                &self.data,
                &self.home,
                &crate::Config::from([("InstanceDir".into(), last_used.clone())]),
            )
            && let Some(root) = roots.iter().find(|r| paths[0] == Path::new(&r.path))
        {
            last_used.clone_from(&root.path);
        }
        Ok(CreationRoots { roots, last_used })
    }

    pub fn creation_labels(settings: &CreationSettings) -> Result<(&str, &str), String> {
        Self::validate_labels(&settings.name, &settings.group)
    }

    fn validate_labels<'a>(name: &'a str, group: &'a str) -> Result<(&'a str, &'a str), String> {
        let bad_name = "Choose a valid instance name and group.";
        let name = valid_label(name, false).ok_or(bad_name)?;
        let group = valid_label(group, true).ok_or(bad_name)?;
        if matches!(name, "." | "..") || name.eq_ignore_ascii_case(".tmp") {
            return Err(bad_name.into());
        }
        Ok((name, group))
    }

    pub(crate) fn stage_instance(
        &self,
        settings: &CreationSettings,
        import: Option<&crate::archive::Operation>,
        populate: impl FnOnce(&Path) -> Reply<Option<String>>,
    ) -> Reply<InstalledInstance> {
        self.stage_instance_with_icon(settings, import, |path| {
            populate(path).map(|warning| (warning, None))
        })
    }

    pub(crate) fn stage_instance_with_icon(
        &self,
        settings: &CreationSettings,
        import: Option<&crate::archive::Operation>,
        populate: impl FnOnce(&Path) -> Reply<(Option<String>, Option<image::DynamicImage>)>,
    ) -> Reply<InstalledInstance> {
        let (name, group) = Self::creation_labels(settings)?;
        let (id, warning) = self.publish_instance(
            Destination {
                name,
                group,
                icon: settings.icon.as_deref().unwrap_or("default"),
                root: settings.root.as_deref(),
                template: settings.template_id.as_deref(),
            },
            import,
            populate,
        )?;
        Ok(InstalledInstance { id, warning })
    }

    fn publish_instance<T>(
        &self,
        destination: Destination<'_>,
        import: Option<&crate::archive::Operation>,
        populate: impl FnOnce(&Path) -> Reply<(T, Option<image::DynamicImage>)>,
    ) -> Reply<(String, T)> {
        let Destination {
            name,
            group,
            icon,
            root: requested_root,
            template,
        } = destination;
        let check = || {
            if self.stopping() {
                return Err("Aborted".into());
            }
            import.map_or(Ok(()), |op| op.check())
        };
        check()?;
        let _staging = self.begin_staging()?;
        let _creating = self
            .library
            .creating
            .try_lock()
            .map_err(|_| "Another instance is being created.")?;
        if icon != "default" && !self.valid_icon(icon) {
            return Err(ICON_ERROR.into());
        }
        let roots = self.roots()?;
        let root = if let Some(requested) = requested_root {
            roots
                .iter()
                .find(|path| path.to_str() == Some(requested))
                .ok_or(ROOT_ERROR)?
        } else {
            roots.first().ok_or(ROOT_ERROR)?
        };
        if !usable_root(root) {
            return Err(ROOT_ERROR.into());
        }
        let root_id = identity(&root.linked_snapshot().map_err(|_| ROOT_ERROR)?);
        let template = template
            .map(|expected| {
                self.template()
                    .filter(|(_, hash)| expected == hash)
                    .ok_or(TEMPLATE_ERROR)
            })
            .transpose()?;
        let staging = root.join(".tmp");
        fs::create_dir_all(&staging).map_err(|_| ROOT_ERROR)?;
        if !usable_root(root) {
            return Err(ROOT_ERROR.into());
        }
        let temporary = StagedInstance::new(&staging)?;
        let path = temporary.temp.path();
        let (result, bundled_icon) = populate(path)?;
        check()?;
        if !temporary.directory.current_directory() {
            return Err(ROOT_ERROR.into());
        }
        if let Some((source, hash)) = template {
            if self.template().is_none_or(|(_, current)| current != hash) {
                return Err(TEMPLATE_ERROR.into());
            }
            let unsafe_template =
                "The configured instance template is unavailable or unsafe to copy.";
            check_tree(&source, false).map_err(|_| unsafe_template)?;
            check_tree(path, true).map_err(|_| unsafe_template)?;
            let game = path.join("minecraft");
            fs::create_dir_all(&game).map_err(|e| e.to_string())?;
            copy_tree(
                &source,
                &game,
                &CopyRequest::default(),
                Path::new(""),
                &check,
            )?;
            if self.template().is_none_or(|(_, current)| current != hash) {
                return Err(TEMPLATE_ERROR.into());
            }
        }
        if !temporary.directory.current_directory() {
            return Err(ROOT_ERROR.into());
        }
        let mut config = read_config(&path.join("instance.cfg"))?;
        config.insert("InstanceType".into(), "OneSix".into());
        config.insert("name".into(), name.into());
        config.insert("uuid".into(), Uuid::new_v4().simple().to_string());
        if icon != "default" {
            if !self.valid_icon(icon) {
                return Err(ICON_ERROR.into());
            }
            config.insert("iconKey".into(), icon.into());
        } else if config
            .get("iconKey")
            .is_none_or(|key| !self.valid_icon(key))
        {
            config.insert("iconKey".into(), "grass".into());
        }
        write_config(&path.join("instance.cfg"), &config)?;
        let _guard = self.library_mutation().map_err(|error| {
            if import.is_some() {
                "Aborted".to_owned()
            } else {
                error
            }
        })?;
        if !self.roots()?.contains(root)
            || !usable_root(root)
            || root.linked_snapshot().ok().as_ref().map(identity) != Some(root_id)
            || !temporary.directory.current_directory()
        {
            return Err(ROOT_ERROR.into());
        }
        let id = new_id(&roots, name)?;
        let destination = root.join(&id);
        let mut update = self.group_update()?;
        let update_group = update.groups.group_of(&id) != group;
        if update_group {
            update.groups.assign(&id, group);
        }
        let mut global = self.global()?;
        if requested_root.is_some() {
            global.insert(
                "LastUsedInstDirForNewInstance".into(),
                root.to_string_lossy().into_owned(),
            );
        }
        check()?;
        if let Some(operation) = import {
            self.publish_import(operation)?;
        }
        let save_preferences = || {
            if requested_root.is_some() {
                write_config(&self.data.join("sheeplauncher.cfg"), &global)?;
            }
            Ok(())
        };
        let installed_icon = bundled_icon
            .filter(|_| icon == "default")
            .and_then(|image| self.register_bundled_icon(&image).ok());
        let save_icon = if let Some(artwork) = &installed_icon {
            config.insert("iconKey".into(), artwork.key.clone());
            write_config(&path.join("instance.cfg"), &config)
        } else {
            Ok(())
        };
        let published = save_icon.and_then(|()| {
            temporary.publish(&destination, || {
                if update_group {
                    update.save_then(save_preferences)
                } else {
                    save_preferences()
                }
            })
        });
        self.changed();
        if let Err(error) = published {
            if let Some(artwork) = installed_icon {
                artwork.rollback().map_err(|rollback| {
                    format!("{error} Could not remove the new pack icon. {rollback}")
                })?;
            }
            return Err(error);
        }
        Ok((id, result))
    }

    pub(crate) fn create_local(
        &self,
        settings: &CreationSettings,
        version: &str,
        loader: Option<(&str, &str)>,
    ) -> Reply<InstalledInstance> {
        if version.is_empty() {
            return Err("Choose a Minecraft version.".into());
        }
        self.stage_instance(settings, None, |path| {
            self.validate_creation_version(version, loader)?;
            let mut components =
                vec![json!({"uid":"net.minecraft","version":version,"important":true})];
            if let Some((uid, version)) = loader {
                components.push(json!({"uid":uid,"version":version}));
            }
            let manifest = json!({"formatVersion":1,"components":components});
            write_atomic(&path.join("mmc-pack.json"), manifest.to_string().as_bytes())?;
            write_config(
                &path.join("instance.cfg"),
                &crate::Config::from([
                    ("InstanceType".into(), "OneSix".into()),
                    ("name".into(), settings.name.trim().into()),
                ]),
            )?;
            self.prepare_created_instance(path, None, || false)
        })
    }
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub enum CopyMode {
    #[default]
    Files,
    Clone,
    SymbolicLinks,
    HardLinks,
}

impl CopyMode {
    pub fn uses_links(self) -> bool {
        matches!(self, Self::SymbolicLinks | Self::HardLinks)
    }

    pub fn supported(self, source: &super::Instance) -> bool {
        match self {
            Self::Files => true,
            Self::Clone => source.can_clone,
            Self::SymbolicLinks => source.can_link,
            Self::HardLinks => source.can_hard_link,
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub enum CopyPart {
    Playtime,
    Saves,
    Options,
    ResourcePacks,
    ShaderPacks,
    Servers,
    Mods,
    Screenshots,
}

impl CopyPart {
    fn for_path(part: &str) -> Option<Self> {
        Some(match part {
            "saves" => Self::Saves,
            "options.txt" => Self::Options,
            "resourcepacks" | "texturepacks" => Self::ResourcePacks,
            "shaderpacks" => Self::ShaderPacks,
            "servers.dat" | "servers.dat_old" | "server-resource-packs" => Self::Servers,
            "mods" | "coremods" | "config" => Self::Mods,
            "screenshots" => Self::Screenshots,
            _ => return None,
        })
    }
}

#[derive(Default)]
pub struct CopyRequest {
    pub name: String,
    pub group: Option<String>,
    pub icon: Option<String>,
    pub mode: CopyMode,
    pub excluded: std::collections::HashSet<CopyPart>,
    pub recursive: bool,
    pub private_saves: bool,
}

impl CopyRequest {
    fn shallow_links(&self) -> bool {
        self.mode == CopyMode::SymbolicLinks && !self.recursive
    }

    fn validate(&self) -> Reply<()> {
        if !self.mode.uses_links() && (self.recursive || self.private_saves) {
            return Err("Choose symbolic links or hard links to use link options.".into());
        }
        if self.private_saves && self.excluded.contains(&CopyPart::Saves) {
            return Err("Include saves to copy them separately.".into());
        }
        if !self.recursive
            && (self.mode == CopyMode::HardLinks
                || self.private_saves
                || (self.mode == CopyMode::SymbolicLinks
                    && self.excluded.iter().any(|part| *part != CopyPart::Playtime)))
        {
            return Err(
                "Enable recursive links to use hard links, omit content, or copy saves separately."
                    .into(),
            );
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn clone_file(source: &Path, dest: &Path) -> std::io::Result<()> {
    let source = std::ffi::CString::new(source.as_os_str().as_encoded_bytes())?;
    let dest = std::ffi::CString::new(dest.as_os_str().as_encoded_bytes())?;
    if unsafe { libc::clonefile(source.as_ptr(), dest.as_ptr(), 0) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn clone_file(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn clone_file(source: &Path, dest: &Path) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let input = fs::File::open(source)?;
    let output = fs::File::create_new(dest)?;
    if unsafe { libc::ioctl(output.as_raw_fd(), 0x40049409, input.as_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn copy_tree(
    source: &Path,
    dest: &Path,
    options: &CopyRequest,
    base: &Path,
    check: &dyn Fn() -> Result<(), String>,
) -> Result<(), String> {
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        check()?;
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name();
        let output = dest.join(&name);
        let relative = base.join(&name);
        let normalized = relative.to_string_lossy().to_ascii_lowercase();
        let game_entry = normalized
            .strip_prefix("minecraft/")
            .or_else(|| normalized.strip_prefix(".minecraft/"));
        if game_entry
            .and_then(CopyPart::for_path)
            .is_some_and(|part| options.excluded.contains(&part))
        {
            continue;
        }
        let private = matches!(
            normalized.as_str(),
            "instance.cfg" | "mmc-pack.json" | "minecraft" | ".minecraft"
        ) || game_entry.is_some_and(|part| {
            matches!(part, "allowed_symlinks.txt" | "bin" | "bin/minecraft.jar")
                || (options.private_saves && (part == "saves" || part.starts_with("saves/")))
        });
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if !kind.is_dir() && !kind.is_file() {
            return Err("Instances containing symbolic links cannot be copied.".into());
        }
        let link_directory = options.shallow_links() && !base.as_os_str().is_empty();
        if options.mode == CopyMode::SymbolicLinks && !private && (!kind.is_dir() || link_directory)
        {
            if kind.is_dir() && !check_tree(&path, false)? {
                continue;
            }
            crate::platform_fs::symlink(&path, &output).map_err(|e| e.to_string())?;
        } else if kind.is_dir() {
            fs::create_dir_all(&output).map_err(|e| e.to_string())?;
            copy_tree(&path, &output, options, &relative, check)?;
        } else if options.mode == CopyMode::HardLinks && !private {
            fs::hard_link(&path, &output).map_err(|e| e.to_string())?;
        } else if options.mode == CopyMode::Clone {
            clone_file(&path, &output).map_err(|e| e.to_string())?;
        } else {
            fs::copy(&path, &output).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

impl Engine {
    pub fn instances_copy(&self, options: CopyRequest) -> Reply<String> {
        let id = self.editor_id()?;
        options.validate()?;
        if options
            .icon
            .as_ref()
            .is_some_and(|key| !self.valid_icon(key))
        {
            return Err(ICON_ERROR.into());
        }
        let bad = "Choose a valid instance name and group.";
        let name = valid_label(&options.name, false)
            .filter(|name| !matches!(*name, "." | "..") && !name.eq_ignore_ascii_case(".tmp"))
            .ok_or(bad)?;
        let source = self.locked_instance(id)?;
        let game = safe_game(&source.path)?;
        let primary = self.roots()?.remove(0);
        let (_, link, hard, clone) = capabilities(&source.path, &primary);
        if options.mode == CopyMode::Clone && !clone {
            return Err("Reflinks are unavailable between these instance directories.".into());
        }
        if options.mode.uses_links() && !link {
            return Err("Links are unavailable between these instance directories.".into());
        }
        if options.mode == CopyMode::HardLinks && !hard {
            return Err(
                "Hard links require the source and destination to be on the same filesystem."
                    .into(),
            );
        }
        let inherited;
        let group = if let Some(group) = &options.group {
            valid_label(group, true).ok_or(bad)?
        } else {
            inherited = self.read_groups()?;
            inherited.group_of(id)
        };
        let destination = Destination {
            name,
            group,
            icon: options.icon.as_deref().unwrap_or("default"),
            root: None,
            template: None,
        };
        let (created, ()) = self.publish_instance(destination, None, |stage| {
            if !options.shallow_links() {
                check_tree(&source.path, false)?;
            }
            copy_tree(&source.path, stage, &options, Path::new(""), &|| {
                if self.stopping() {
                    Err("Aborted".into())
                } else {
                    Ok(())
                }
            })?;
            if !source.current() {
                return Err("The instance directory is no longer available.".into());
            }
            let mut config = source.config.clone();
            config.remove("shortcuts");
            config.remove("linkedInstances");
            config.insert("lastLaunchTime".into(), "0".into());
            if options.excluded.contains(&CopyPart::Playtime) {
                config.remove("totalTimePlayed");
                config.remove("lastTimePlayed");
            }
            if options.mode.uses_links() {
                config.insert("linkedInstances".into(), json!([id]).to_string());
            }
            if options.mode == CopyMode::SymbolicLinks {
                let dest = stage.join(game.file_name().ok_or("Invalid game directory.")?);
                fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
                let allowed = dest.join("allowed_symlinks.txt");
                let mut text = if allowed.exists() {
                    fs::read_to_string(&allowed).map_err(|e| e.to_string())?
                } else {
                    String::new()
                };
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&game.to_string_lossy());
                text.push('\n');
                write_atomic(&allowed, text.as_bytes())?;
            }
            write_config(&stage.join("instance.cfg"), &config)?;
            Ok(((), None))
        })?;
        Ok(created)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_publication_cleans_only_the_directory_created_for_this_instance() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let staging = root.join(".tmp");
        fs::create_dir(&staging).unwrap();
        let destination = root.join("Seed");
        let stage = StagedInstance::new(&staging).unwrap();
        fs::write(stage.temp.path().join("seed"), "owned").unwrap();
        let failed = stage.publish(&destination, || {
            assert_eq!(
                fs::read_to_string(destination.join("seed")).unwrap(),
                "owned"
            );
            Err("preferences failed".into())
        });
        assert_eq!(failed.unwrap_err(), "preferences failed");
        assert!(!destination.exists());
        assert_eq!(fs::read_dir(&staging).unwrap().count(), 0);

        let stage = StagedInstance::new(&staging).unwrap();
        fs::write(stage.temp.path().join("seed"), "owned").unwrap();
        let moved = root.join("Moved");
        let failed = stage.publish(&destination, || {
            fs::rename(&destination, &moved).unwrap();
            fs::create_dir(&destination).unwrap();
            fs::write(destination.join("witness"), "replacement").unwrap();
            Err("preferences failed".into())
        });
        assert!(failed.unwrap_err().contains("Could not roll back"));
        assert_eq!(fs::read_to_string(moved.join("seed")).unwrap(), "owned");
        assert_eq!(
            fs::read_to_string(destination.join("witness")).unwrap(),
            "replacement"
        );
        assert_eq!(fs::read_dir(&staging).unwrap().count(), 0);
    }

    #[test]
    fn staging_cleanup_leaves_replacements_and_occupied_rollback_paths_intact() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let stage = StagedInstance::new(&root).unwrap();
        let path = stage.temp.path().to_owned();
        fs::rename(&path, root.join("held")).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("marker"), "replaced").unwrap();
        drop(stage);
        assert_eq!(fs::read_to_string(path.join("marker")).unwrap(), "replaced");

        let stage = StagedInstance::new(&root).unwrap();
        let path = stage.temp.path().to_owned();
        let destination = root.join("Seed");
        fs::write(path.join("marker"), "instance").unwrap();
        let failed = stage.publish(&destination, || {
            fs::create_dir(&path).unwrap();
            fs::write(path.join("marker"), "occupied").unwrap();
            Err("settings failed".into())
        });
        assert!(failed.unwrap_err().contains("Could not roll back"));
        assert_eq!(fs::read_to_string(path.join("marker")).unwrap(), "occupied");
        assert_eq!(
            fs::read_to_string(destination.join("marker")).unwrap(),
            "instance"
        );
    }
}

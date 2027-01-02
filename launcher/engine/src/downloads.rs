use crate::content::{FileSelection, WorldSelection, resources::InstalledResource};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{
    Engine, Reply, game_root,
    metadata::{array, files, text},
    runtime::{flag, setting},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

mod browse;
mod install;
mod pack_metadata;
mod plan;
#[cfg(test)]
mod tests;

#[derive(Clone)]
pub struct Target {
    pub instance_id: String,
    pub section: String,
    pub world: Option<World>,
}

#[derive(Clone)]
pub struct World {
    pub name: String,
    pub identity: String,
}

pub struct Search {
    pub target: Target,
    pub query: String,
    pub offset: i32,
    pub sort: &'static str,
    pub filters: SearchFilters,
}

#[derive(Clone, Default)]
pub struct SearchFilters {
    pub versions: Option<BTreeSet<String>>,
    pub loaders: BTreeSet<String>,
    pub any_loader: bool,
    pub categories: BTreeSet<String>,
    pub side: &'static str,
    pub open_source: bool,
    pub hide_installed: bool,
    pub game_version: String,
    pub category: String,
}

#[derive(Clone)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub logo_key: Option<String>,
}

#[derive(Default)]
pub struct Projects {
    pub projects: Vec<Project>,
    pub next_offset: Option<i32>,
    pub instance_version: String,
    pub instance_loaders: BTreeSet<String>,
    pub missing_loader: bool,
}

pub struct Browse {
    pub target: Target,
    pub project_id: String,
    pub releases: BTreeSet<String>,
    pub side: &'static str,
}

pub struct Versions {
    pub versions: Vec<Version>,
    pub project: ProjectDetails,
}

pub struct ProjectDetails {
    pub body: String,
    pub archived: bool,
    pub homepage: String,
    pub issues: String,
    pub source: String,
    pub wiki: String,
    pub discord: String,
}

#[derive(Clone)]
pub struct Version {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub release_type: String,
    pub required_dependencies: usize,
    pub optional_dependencies: usize,
}

pub struct Identify {
    pub target: Target,
    pub file: FileSelection,
}

#[derive(Clone)]
pub struct Source {
    pub file: FileSelection,
    pub sha512: String,
}

pub struct Identified {
    pub source: Source,
    pub project_id: String,
    pub current_version_id: String,
    pub current_version: String,
    pub homepage: String,
    pub dependencies: Vec<Dependency>,
}

pub struct Check {
    pub target: Target,
    pub file: FileSelection,
    pub channel: String,
    pub check_locked_availability: bool,
}

pub enum Outcome {
    Current,
    Locked,
    Available(Box<Update>),
}

#[derive(Clone)]
pub struct Update {
    pub project_id: String,
    pub version_id: String,
    pub name: String,
    pub current_version: String,
    pub new_version: String,
    pub release_type: String,
    pub changelog: String,
    pub source: Source,
}

pub struct Verify {
    pub instance_id: String,
    pub filenames: Vec<String>,
}

pub struct Report {
    pub checked_mods: Vec<CheckedMod>,
    pub unchecked: Vec<String>,
    pub missing: Vec<MissingDependency>,
}

pub struct CheckedMod {
    pub filename: String,
    pub version: String,
}

pub struct MissingDependency {
    pub name: String,
    pub filename: String,
    pub version: String,
}

#[derive(Clone)]
pub struct VersionRef {
    pub project_id: String,
    pub version_id: String,
}

#[derive(Clone)]
pub enum Selection {
    Single(VersionRef),
    Replace {
        version: VersionRef,
        source: Source,
        channel: Option<String>,
    },
    Queue {
        versions: Vec<VersionRef>,
        optional_projects: BTreeSet<String>,
    },
}

#[derive(Clone)]
pub struct Review {
    pub target: Target,
    pub selection: Selection,
}

pub struct Install {
    pub review: Review,
    pub confirmed: Option<InstallPlan>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InstallPlan {
    pub queued: Vec<PlannedFile>,
    pub optional_choices: Vec<OptionalChoice>,
    pub dependencies: Vec<PlannedFile>,
    pub satisfied_dependencies: Vec<PlannedFile>,
    pub manual_dependencies: Vec<Dependency>,
    pub manual_count: usize,
    destination: String,
    selected: Option<SelectedFile>,
}

#[derive(Debug, PartialEq, Eq)]
struct SelectedFile {
    hash: String,
    filename: String,
    version_id: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OptionalChoice {
    pub project_id: String,
    pub name: String,
    pub filename: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PlannedFile {
    pub project_id: String,
    pub name: String,
    pub filename: String,
    pub release_type: String,
    pub required_by: Vec<String>,
    version_id: String,
    hash: String,
    hash_type: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub project_id: String,
    pub version_id: String,
}

#[derive(Debug)]
pub struct Installed {
    pub filename: String,
    pub backup_path: Option<String>,
    pub installed_dependencies: usize,
    pub installed_projects: usize,
    pub metadata_warning: bool,
}

const LOADERS: [&str; 10] = [
    "neoforge",
    "forge",
    "liteloader",
    "fabric",
    "quilt",
    "babric",
    "bta-babric",
    "legacy-fabric",
    "ornithe",
    "rift",
];

const INSTANCE_CHANGED: &str =
    "The instance changed during download. Review the installation again.";

fn instance_identity(root: &Path) -> Result<(u64, u64, String), String> {
    let directory = root.linked_snapshot().map_err(|_| INSTANCE_CHANGED)?;
    if !directory.is_dir() {
        return Err(INSTANCE_CHANGED.into());
    }
    let uuid = crate::read_config(&root.join("instance.cfg"))?
        .remove("uuid")
        .unwrap_or_default();
    Ok((directory.dev(), directory.ino(), uuid))
}

fn content_path(root: &Path, relative: &Path) -> Reply<PathBuf> {
    let relative = relative.to_str().ok_or("Invalid content directory.")?;
    #[cfg(windows)]
    let relative = &relative.replace('\\', "/");
    files::child(root, relative)
}

fn folder_identity(root: &Path, folder: &Path) -> Reply<Vec<(u64, u64)>> {
    let relative = folder.strip_prefix(root).map_err(|_| INSTANCE_CHANGED)?;
    content_path(root, relative)?;
    let mut path = root.to_owned();
    let mut identities = Vec::new();
    for part in relative.components() {
        path.push(part);
        match path.linked_snapshot() {
            Ok(info) if info.is_dir() => identities.push((info.dev(), info.ino())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            _ => return Err("The selected content folder is unavailable or unsafe.".into()),
        }
    }
    Ok(identities)
}

struct Catalog<'a> {
    engine: &'a Engine,
    _lock: Option<crate::InstanceLock>,
    missing_loader: bool,
    instance: String,
    root: PathBuf,
    identity: (u64, u64, String),
    folder_identity: Option<Vec<(u64, u64)>>,
    folder: PathBuf,
    world_identity: String,
    section: String,
    kind: &'static str,
    game: String,
    loaders: Vec<String>,
    releases: Vec<String>,
    dependencies: bool,
    metadata: bool,
    updating: bool,
    resource: Option<InstalledResource>,
}

#[derive(Clone)]
struct Resource {
    project: Value,
    version: Value,
    file: Value,
    hash: String,
    hash_type: &'static str,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version.as_bytes()[0].is_ascii_alphanumeric()
        && version
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b' '))
}

fn enabled_name(name: &str) -> &str {
    name.strip_suffix(".disabled").unwrap_or(name)
}

fn valid_file(name: &str, kind: &str) -> bool {
    crate::safe_name(name)
        && name.len() <= 255
        && !name.starts_with('.')
        && Path::new(name).extension().is_some_and(|ext| {
            ext.eq_ignore_ascii_case("zip")
                || (kind == "mod"
                    && (ext.eq_ignore_ascii_case("jar") || ext.eq_ignore_ascii_case("litemod")))
        })
}

pub(crate) fn game_string(version: &str) -> String {
    version.replace(" Pre-Release ", "-pre").replace(' ', "-")
}

fn project_kind(value: &Value) -> &str {
    if array(&value["loaders"])
        .iter()
        .chain(array(&value["all_project_types"]))
        .any(|s| s == "datapack")
    {
        "datapack"
    } else {
        text(&value["project_type"])
    }
}

fn limit(value: &Value, n: usize) -> String {
    let mut remaining = n;
    text(value)
        .chars()
        .take_while(|c| {
            let Some(next) = remaining.checked_sub(c.len_utf16()) else {
                return false;
            };
            remaining = next;
            true
        })
        .collect()
}

fn required(version: &Value) -> Vec<Dependency> {
    array(&version["dependencies"])
        .iter()
        .filter(|d| d["dependency_type"] == "required")
        .map(|d| Dependency {
            project_id: text(&d["project_id"]).to_owned(),
            version_id: text(&d["version_id"]).to_owned(),
        })
        .collect()
}

fn valid_dependencies(version: &Value) -> bool {
    if version.get("dependencies").is_some_and(|d| !d.is_array()) {
        return false;
    }
    array(&version["dependencies"]).iter().all(|dep| {
        if !dep["dependency_type"].is_string() {
            return false;
        }
        if dep["dependency_type"] != "required" {
            return true;
        }
        let valid = |key: &str| {
            dep.get(key)
                .is_none_or(|v| v.is_null() || v == "" || valid_id(text(v)))
        };
        valid("project_id")
            && valid("version_id")
            && (valid_id(text(&dep["project_id"])) || valid_id(text(&dep["version_id"])))
    })
}

fn require_texture((resource, texture): (bool, bool)) -> Result<(), String> {
    if texture {
        Ok(())
    } else if resource {
        Err("Use Resource Packs for this Minecraft version.".into())
    } else {
        Err("This Minecraft version does not support texture packs.".into())
    }
}

impl Resource {
    fn id(&self) -> &str {
        text(&self.version["project_id"])
    }
    fn version_id(&self) -> &str {
        text(&self.version["id"])
    }
    fn filename(&self) -> &str {
        text(&self.file["filename"])
    }
    fn name(&self) -> String {
        limit(&self.project["title"], 128)
    }
    fn release(&self) -> &str {
        text(&self.version["version_type"])
    }
    fn summary(&self, parents: &[String]) -> PlannedFile {
        PlannedFile {
            project_id: self.id().to_owned(),
            version_id: self.version_id().to_owned(),
            name: self.name(),
            filename: self.filename().to_owned(),
            release_type: self.release().to_owned(),
            hash: self.hash.clone(),
            hash_type: self.hash_type,
            required_by: parents.to_vec(),
        }
    }
}

const INVALID_REQUEST: &str = "Invalid Modrinth project or version request.";

#[derive(Clone, Copy)]
enum Purpose<'a> {
    Search,
    Browse(&'a str),
    Identify(&'a str),
    Check(&'a Check),
    Verify(usize),
    Review(&'a Selection),
    Install(&'a Selection),
}

impl Engine {
    pub fn instances_download_search(&self, request: Search) -> Reply<Projects> {
        let catalog = self.download_catalog(&request.target, Purpose::Search)?;
        if catalog.missing_loader {
            return Ok(Projects {
                missing_loader: true,
                ..Projects::default()
            });
        }
        catalog.search(&request)
    }

    pub fn instances_download_project(&self, request: Browse) -> Reply<Versions> {
        let catalog =
            self.download_catalog(&request.target, Purpose::Browse(&request.project_id))?;
        catalog.browse(&request)
    }

    pub fn instances_download_versions(&self, request: Browse) -> Reply<Vec<Version>> {
        let catalog =
            self.download_catalog(&request.target, Purpose::Browse(&request.project_id))?;
        catalog.inline_versions(&request)
    }

    pub fn instances_download_identify(&self, request: Identify) -> Reply<Identified> {
        let catalog =
            self.download_catalog(&request.target, Purpose::Identify(&request.file.id))?;
        catalog.identify(&request.file, None)
    }

    pub fn instances_download_check(&self, request: Check) -> Reply<Outcome> {
        let catalog = self.download_catalog(&request.target, Purpose::Check(&request))?;
        if catalog
            .resource
            .as_ref()
            .is_some_and(|file| file.update_locked)
            && !request.check_locked_availability
        {
            return Ok(Outcome::Locked);
        }
        catalog.check_provider()?;
        catalog.check(&request.file)
    }

    pub fn instances_download_verify(&self, request: Verify) -> Reply<Report> {
        let target = Target {
            instance_id: request.instance_id,
            section: "mods".into(),
            world: None,
        };
        let catalog = self.download_catalog(&target, Purpose::Verify(request.filenames.len()))?;
        if !catalog.dependencies || !catalog.metadata {
            return Err("Enable mod metadata and dependency checks before verifying mods.".into());
        }
        catalog.verify(&request.filenames)
    }

    pub fn instances_download_review(&self, request: Review) -> Reply<InstallPlan> {
        let catalog =
            self.download_catalog(&request.target, Purpose::Review(&request.selection))?;
        Ok(catalog.prepare(&request.selection)?.plan)
    }

    pub fn instances_download_install(&self, request: Install) -> Reply<Installed> {
        let catalog = self.download_catalog(
            &request.review.target,
            Purpose::Install(&request.review.selection),
        )?;
        let prepared = catalog.prepare(&request.review.selection)?;
        prepared.install(&catalog, request.confirmed)
    }

    fn download_catalog<'a>(&'a self, target: &Target, purpose: Purpose<'_>) -> Reply<Catalog<'a>> {
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        let instance = &target.instance_id;
        let section = target.section.as_str();
        let kind = match section {
            "mods" => "mod",
            "resourcepacks" | "texturepacks" => "resourcepack",
            "shaderpacks" => "shader",
            "datapacks" => "datapack",
            _ => return Err("Choose a supported instance content type.".into()),
        };
        let check = matches!(purpose, Purpose::Check(_));
        let identify = check || matches!(purpose, Purpose::Identify(_));
        let install = matches!(purpose, Purpose::Install(_));
        let mut channel = None;
        let mut source = None;
        match purpose {
            Purpose::Search => {}
            Purpose::Verify(count) if count > 1024 => return Err(INVALID_REQUEST.into()),
            Purpose::Verify(_) => {}
            Purpose::Browse(project) if !valid_id(project) => return Err(INVALID_REQUEST.into()),
            Purpose::Browse(_) => {}
            Purpose::Identify(filename) => {
                if !valid_file(enabled_name(filename), kind) {
                    return Err(INVALID_REQUEST.into());
                }
            }
            Purpose::Check(request) => {
                if request.check_locked_availability && kind != "mod" {
                    return Err("Invalid resource update request.".into());
                }
                if !valid_file(enabled_name(&request.file.id), kind) {
                    return Err(INVALID_REQUEST.into());
                }
                channel = Some(request.channel.as_str());
            }
            Purpose::Review(selection) | Purpose::Install(selection) => {
                let version = match selection {
                    Selection::Single(version) => Some(version),
                    Selection::Replace {
                        version,
                        source: file,
                        channel: update_channel,
                    } => {
                        source = Some(file);
                        channel = update_channel.as_deref();
                        Some(version)
                    }
                    Selection::Queue { .. } => None,
                };
                if version.is_some_and(|v| !valid_id(&v.project_id) || !valid_id(&v.version_id)) {
                    return Err(INVALID_REQUEST.into());
                }
            }
        }
        let updating = channel.is_some();
        let root = self.instance(instance)?;
        let lock = install.then(|| self.lock_instance(instance)).transpose()?;
        let identity = instance_identity(&root)?;
        if let Some(lock) = &lock {
            let directory = lock.snapshot().map_err(|_| INSTANCE_CHANGED)?;
            if (directory.dev(), directory.ino()) != (identity.0, identity.1) {
                return Err(INSTANCE_CHANGED.into());
            }
        }
        let profile = self.local_profile(&root);
        let game = profile.version.clone();
        if !valid_version(&game) {
            return Err("The instance does not have a supported Minecraft version.".into());
        }
        if section == "texturepacks" {
            require_texture(profile.pack_support())?;
        }
        let settings = self.effective_settings(&root)?;
        let global = self.effective_global()?;
        let metadata = !flag(&global, "ModMetadataDisabled");
        let dependencies = kind == "mod" && !flag(&global, "ModDependenciesDisabled");
        let mut releases =
            serde_json::from_str::<Vec<String>>(setting(&global, "ModUpdateReleaseTypes"))
                .unwrap_or_default();
        for item in &mut releases {
            item.make_ascii_lowercase();
        }
        if let Some(channel) = channel {
            if !metadata {
                return Err("Resource updates are unavailable when metadata is disabled.".into());
            }
            releases = match channel {
                "configured" => releases,
                "release" => vec!["release".into()],
                "beta" => vec!["release".into(), "beta".into()],
                "alpha" => vec!["release".into(), "beta".into(), "alpha".into()],
                _ => return Err("Choose a supported update channel.".into()),
            };
        }
        let missing_loader =
            kind == "mod" && matches!(purpose, Purpose::Search) && profile.loaders.is_empty();
        let mut loaders = Vec::new();
        if kind == "mod" {
            loaders = serde_json::from_str::<Vec<String>>(setting(&settings, "ModDownloadLoaders"))
                .unwrap_or_else(|_| {
                    profile
                        .supported_loaders()
                        .into_iter()
                        .map(str::to_owned)
                        .collect()
                });
            loaders.retain(|l| LOADERS.contains(&l.as_str()));
            if loaders.is_empty() && check {
                return Err(
                    "Select a supported mod loader before checking for mod updates.".into(),
                );
            }
            if loaders.is_empty() && !identify && !missing_loader {
                return Err("Select a supported mod loader before browsing Modrinth mods.".into());
            }
        } else if updating && kind == "datapack" {
            loaders.push("datapack".into());
        }
        let game_dir = crate::library::safe_game(&root)?;
        let mut world_identity = String::new();
        let relative = if let Some(world) = &target.world {
            let name = &world.name;
            if kind != "datapack"
                || !crate::safe_name(name)
                || name.starts_with('.')
                || name.len() > 255
            {
                return Err("Choose a valid world for these data packs.".into());
            }
            world_identity.clone_from(&world.identity);
            if world_identity.is_empty() {
                return Err("Choose a valid world for these data packs.".into());
            }
            format!("saves/{name}/datapacks")
        } else if kind == "datapack" {
            if !flag(&settings, "GlobalDataPacksEnabled") {
                return Err("Enable the instance-wide data pack folder before browsing Modrinth data packs.".into());
            }
            let path = setting(&settings, "GlobalDataPacksPath");
            if path.is_empty() {
                "datapacks".into()
            } else {
                path.to_owned()
            }
        } else {
            section.to_owned()
        };
        let folder = game_dir.join(&relative);
        let mut catalog = Catalog {
            engine: self,
            _lock: lock,
            missing_loader,
            instance: instance.to_owned(),
            folder_identity: folder_identity(&root, &folder).ok(),
            root,
            identity,
            folder,
            world_identity,
            section: section.to_owned(),
            kind,
            game,
            loaders,
            releases,
            dependencies,
            metadata,
            updating,
            resource: None,
        };
        let selected = match purpose {
            Purpose::Identify(filename) => Some(filename),
            Purpose::Check(request) => Some(request.file.id.as_str()),
            _ => source.map(|source| source.file.id.as_str()),
        };
        if let Some(filename) = selected {
            catalog.resource = Some(catalog.update_info(filename)?);
        }
        if source.is_some() && metadata {
            if updating
                && catalog
                    .resource
                    .as_ref()
                    .is_some_and(|file| file.update_locked)
            {
                return Err("Updates are locked for this resource.".into());
            }
            catalog.check_provider()?;
        }
        Ok(catalog)
    }
}

impl Catalog<'_> {
    fn check_provider(&self) -> Reply<()> {
        if self.resource.as_ref().is_some_and(|file| file.curseforge) {
            return Err(
                "This file uses CurseForge metadata. CurseForge updates are unavailable.".into(),
            );
        }
        Ok(())
    }

    fn check_game_directory(&self) -> Result<PathBuf, String> {
        let active = game_root(&self.root);
        if !self.folder.starts_with(&active)
            || self
                .folder_identity
                .as_ref()
                .and_then(|identities| identities.first())
                .is_some_and(|before| crate::library::directory_identity(&active) != Ok(*before))
        {
            return Err(INSTANCE_CHANGED.into());
        }
        Ok(active)
    }

    fn recheck_instance(&self) -> Result<(), String> {
        if self.engine.instance(&self.instance).as_ref() != Ok(&self.root)
            || instance_identity(&self.root)? != self.identity
        {
            return Err(INSTANCE_CHANGED.into());
        }
        self.check_game_directory().map(|_| ())
    }

    fn checked_folder(&self) -> Reply<PathBuf> {
        self.check_game_directory()?;
        let relative = self
            .folder
            .strip_prefix(&self.root)
            .map_err(|e| e.to_string())?;
        let path = content_path(&self.root, relative)?;
        if !self.world_identity.is_empty() {
            let world = path.parent().ok_or("Invalid world.")?;
            let stat = world.linked_snapshot().map_err(|e| e.to_string())?;
            if !stat.is_dir()
                || format!("{}:{}", stat.dev(), stat.ino()) != self.world_identity
                || !files::child(world, "level.dat")?.is_file()
            {
                return Err("The selected world changed.".into());
            }
        }
        Ok(path)
    }

    fn approved_folder(&self) -> Reply<PathBuf> {
        let path = self.checked_folder()?;
        if self.folder_identity.as_ref() != Some(&folder_identity(&self.root, &path)?) {
            return Err(
                "The content folder changed during download. Review the installation again.".into(),
            );
        }
        Ok(path)
    }

    fn directory(&self, create: bool) -> Result<PathBuf, String> {
        let path = self.approved_folder()?;
        if create {
            let relative = path
                .strip_prefix(&self.root)
                .map_err(|_| INSTANCE_CHANGED)?;
            let mut parent = self.root.clone();
            let existing = self.folder_identity.as_ref().ok_or(INSTANCE_CHANGED)?.len();
            for (index, part) in relative.components().enumerate() {
                parent.push(part);
                if index >= existing {
                    fs::create_dir(&parent).map_err(|e| e.to_string())?;
                }
            }
        }
        if !path.is_dir() {
            return Err("The selected content folder is unavailable or unsafe.".into());
        }
        Ok(path)
    }

    fn update_info(&self, filename: &str) -> Reply<InstalledResource> {
        self.directory(false)?;
        let world = if self.world_identity.is_empty() {
            None
        } else {
            let id = self
                .folder
                .parent()
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
                .ok_or("Invalid world.")?;
            Some(WorldSelection {
                id: id.into(),
                identity: self.world_identity.clone(),
            })
        };
        self.engine
            .installed_resource(&self.instance, &self.section, world.as_ref(), filename)
    }

    fn destination(&self) -> String {
        hex::encode(Sha256::digest(
            json!([
                self.section,
                self.root,
                self.identity,
                self.folder_identity,
                self.folder,
                self.world_identity
            ])
            .to_string(),
        ))
    }

    fn allowed(&self, resource: &Resource) -> bool {
        self.releases.is_empty() || self.releases.iter().any(|r| r == resource.release())
    }
}

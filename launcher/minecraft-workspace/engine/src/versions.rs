use crate::{
    Engine, Reply, game_root,
    library::read_file,
    metadata::{
        LOADERS, Loader, MAX_COMPONENTS, array, enabled, loader_supported, text, toggleable,
        uid_ok, valid_relationships,
    },
    safe_name,
    storage::documents::Directory,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

mod imports;
mod managed;
pub use managed::ManagedPack;
mod revision;
pub(crate) use revision::OverrideRevisions;
mod selection;
#[cfg(test)]
mod tests;

const MC: &str = "net.minecraft";
const MAX_PACK: u64 = 16 * 1024 * 1024;
const MAX_PATCH: u64 = 4 * 1024 * 1024;
const BAD_PROFILE: &str = "Could not reload the instance’s component profile.";
const STALE: &str =
    "The instance profile changed or could not be read. Review the installation again.";
const CHANGED: &str = "The component profile changed on disk. Reload Components before editing it.";
const UNSUPPORTED: &str = "Sheep could not apply this operation to the selected component.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentRevision(String);

#[derive(Debug, PartialEq, Eq)]
pub struct ComponentProfile {
    pub revision: ComponentRevision,
    pub warning: Option<String>,
    pub components: Vec<Component>,
    pub loaders: Vec<Loader>,
    pub pack: Option<ManagedPack>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Component {
    pub uid: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub custom: bool,
    pub changeable: bool,
    pub removable: bool,
    pub toggleable: bool,
    pub customizable: bool,
    pub revertible: bool,
    pub move_up: bool,
    pub move_down: bool,
    pub override_path: Option<PathBuf>,
    pub problems: Vec<ComponentProblem>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ComponentProblem {
    pub severity: ProblemSeverity,
    pub description: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProblemSeverity {
    Warning,
    Error,
}

#[derive(Clone, Copy)]
pub enum VersionFolder {
    Minecraft,
    Libraries,
}

pub enum ComponentEdit {
    SetVersion { uid: String, version: String },
    Enable(String),
    Disable(String),
    MoveUp(String),
    MoveDown(String),
    Move { uid: String, target: String },
    OpenOverride(String),
    Remove(String),
    Customize(String),
    Revert(String),
    AddEmpty { uid: String, name: String },
    ImportJson(PathBuf),
    AddJarMod(PathBuf),
    ReplaceJar(PathBuf),
    AddAgent(PathBuf),
}

impl ComponentEdit {
    pub fn uid(&self) -> Option<&str> {
        match self {
            Self::SetVersion { uid, .. }
            | Self::Move { uid, .. }
            | Self::AddEmpty { uid, .. }
            | Self::Enable(uid)
            | Self::Disable(uid)
            | Self::MoveUp(uid)
            | Self::MoveDown(uid)
            | Self::OpenOverride(uid)
            | Self::Remove(uid)
            | Self::Customize(uid)
            | Self::Revert(uid) => Some(uid),
            Self::ImportJson(_) | Self::AddJarMod(_) | Self::ReplaceJar(_) | Self::AddAgent(_) => {
                None
            }
        }
    }
}

pub struct LoaderPreviewRequest {
    pub revision: ComponentRevision,
    pub uid: String,
    pub version: String,
}

#[derive(Clone, Debug)]
pub struct LoaderInstallPreview {
    root: PathBuf,
    pack_digest: String,
    uid: String,
    version: String,
    conflicts: Vec<LoaderConflict>,
}

impl LoaderInstallPreview {
    pub fn uid(&self) -> &str {
        &self.uid
    }

    pub fn conflicts(&self) -> &[LoaderConflict] {
        &self.conflicts
    }
}

#[derive(Clone, Debug)]
pub struct LoaderConflict {
    pub uid: String,
    pub name: String,
    pub version: String,
    pub can_disable: bool,
    pub can_uninstall: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictAction {
    Keep,
    Disable,
    Uninstall,
}

impl ConflictAction {
    pub fn allowed(self, conflict: &LoaderConflict) -> bool {
        match self {
            Self::Keep => true,
            Self::Disable => conflict.can_disable,
            Self::Uninstall => conflict.can_uninstall,
        }
    }
}

pub enum ComponentUpdate {
    Reload,
    Edit {
        revision: ComponentRevision,
        edit: ComponentEdit,
    },
    Install {
        preview: LoaderInstallPreview,
        actions: BTreeMap<String, ConflictAction>,
    },
}

struct Profile {
    root: PathBuf,
    revision: ComponentRevision,
    pack_digest: String,
    files: revision::Files,
    document: Value,
    rows: Vec<Value>,
    meta: PathBuf,
    packages: HashSet<String>,
}

fn contents(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    read_file(path, limit)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("File exceeds the size limit.".into());
    }
    Ok(bytes)
}

pub(crate) fn read_launch_override(path: &Path) -> Reply<Value> {
    let bytes = contents(path, crate::metadata::MAX_METADATA)?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

fn digest(path: &Path) -> Result<(String, Vec<u8>), String> {
    let bytes = contents(&path.join("mmc-pack.json"), MAX_PACK).map_err(|_| BAD_PROFILE)?;
    Ok((hex::encode(Sha256::digest(&bytes)), bytes))
}

fn uid_valid(uid: &str) -> bool {
    uid.len() <= 160
        && uid
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && uid_ok(uid)
}

fn safe_dir(path: &Path) -> bool {
    !path.is_symlink() && (!path.exists() || path.is_dir())
}

fn patch_path(root: &Path, uid: &str) -> Option<PathBuf> {
    let dir = root.join("patches");
    if !uid_valid(uid) || !safe_dir(&dir) {
        return None;
    }
    let file = dir.join(format!("{uid}.json"));
    (!file.is_symlink() && (!file.exists() || file.is_file())).then_some(file)
}

pub(crate) fn stored_version(row: &Value) -> &str {
    row["cachedVersion"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| text(&row["version"]))
}

fn loader(uid: &str) -> Option<String> {
    LOADERS
        .iter()
        .find(|(id, _)| *id == uid)
        .map(|(_, name)| name.to_string())
}

fn name(row: &Value) -> String {
    let uid = text(&row["uid"]);
    match text(&row["cachedName"]) {
        s if !s.is_empty() && s != uid => s.to_owned(),
        _ if uid == MC => "Minecraft".into(),
        _ => loader(uid).unwrap_or_else(|| uid.to_owned()),
    }
}

fn problems(data: &Value) -> Vec<ComponentProblem> {
    let mut issues = vec![];
    let error = |message: &str| ComponentProblem {
        severity: ProblemSeverity::Error,
        description: message.into(),
    };
    if !data.is_object()
        || data.get("formatVersion").is_some_and(|v| v != 1)
        || ["uid", "name", "version"]
            .iter()
            .any(|key| data.get(key).is_some_and(|v| !v.is_string()))
        || !valid_relationships(data, ["requires", "conflicts"])
        || ["libraries", "+libraries", "jarMods", "+agents"]
            .iter()
            .any(|key| data.get(key).is_some_and(|v| !v.is_array()))
    {
        return vec![error("Could not read component metadata.")];
    }
    if data.get("libraries").is_some() && data.get("+libraries").is_some() {
        issues.push(ComponentProblem {
            severity: ProblemSeverity::Warning,
            description:
                "Version file has both '+libraries' and 'libraries'. This is no longer supported."
                    .into(),
        });
    }
    for key in [
        "tweakers",
        "-libraries",
        "-tweakers",
        "-minecraftArguments",
        "+minecraftArguments",
    ] {
        if data.get(key).is_some() {
            issues.push(error(&format!(
                "Version file contains unsupported element '{key}'"
            )));
        }
    }
    issues
}

#[derive(Default)]
struct Relations {
    requires: Vec<Value>,
    conflicts: Vec<Value>,
}

impl Relations {
    fn load(&mut self, source: Option<&Path>) -> Vec<ComponentProblem> {
        let Some(path) = source else {
            return vec![ComponentProblem {
                severity: ProblemSeverity::Error,
                description: "Patch is not loaded yet.".into(),
            }];
        };
        let mut value = contents(path, MAX_PATCH)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(Value::Null);
        let issues = problems(&value);
        if let Some(Value::Array(entries)) = value.get_mut("requires") {
            self.requires = std::mem::take(entries);
        }
        if let Some(Value::Array(entries)) = value.get_mut("conflicts") {
            self.conflicts = std::mem::take(entries);
        }
        issues
    }

    fn issues(
        self,
        component: &Component,
        components: &[Component],
        index: &BTreeMap<&str, usize>,
    ) -> Vec<ComponentProblem> {
        let mut issues = Vec::new();
        let mut report = |severity, description| {
            issues.push(ComponentProblem {
                severity,
                description,
            })
        };
        for requirement in self.requires {
            let uid = text(&requirement["uid"]);
            let exact = text(&requirement["equals"]);
            let suggested = text(&requirement["suggests"]);
            let Some(&pos) = index.get(uid) else {
                let version = if exact.is_empty() { suggested } else { exact };
                let missing = format!("{uid} {version}");
                report(
                    ProblemSeverity::Error,
                    format!("{} requires {}.", component.name, missing.trim_end()),
                );
                continue;
            };
            let dependency = &components[pos];
            if let Some(level) = dependency.problems.iter().map(|issue| issue.severity).max() {
                report(level, format!("{} has reported issues.", dependency.name));
            }
            if !exact.is_empty() && exact != dependency.version {
                report(
                    ProblemSeverity::Error,
                    format!(
                        "{} requires {} version {exact}.",
                        component.name, dependency.name
                    ),
                );
            } else if !suggested.is_empty() && suggested != dependency.version {
                report(
                    ProblemSeverity::Warning,
                    format!(
                        "{} recommends {} version {suggested}.",
                        component.name, dependency.name
                    ),
                );
            }
        }
        let mut seen = HashSet::new();
        for conflict in &self.conflicts {
            let uid = text(&conflict["uid"]);
            if let Some(&pos) = index.get(uid)
                && !components[pos].custom
                && seen.insert(uid)
            {
                report(
                    ProblemSeverity::Warning,
                    format!(
                        "{} and {} may not work together. Enable only one at a time.",
                        component.name, components[pos].name
                    ),
                );
            }
        }
        issues
    }
}

pub(crate) fn effective_components(rows: &mut Vec<Value>) -> bool {
    if !rows.iter().all(|row| {
        uid_ok(text(&row["uid"]))
            && ["cachedName", "cachedVersion", "version"]
                .iter()
                .all(|k| row.get(k).is_none_or(Value::is_string))
            && ["important", "disabled", "dependencyOnly"]
                .iter()
                .all(|k| row.get(k).is_none_or(Value::is_boolean))
            && valid_relationships(row, ["cachedRequires", "cachedConflicts"])
    }) {
        return false;
    }
    let mut seen = HashSet::new();
    rows.retain(|row| seen.insert(text(&row["uid"]).to_owned()));
    true
}

impl Profile {
    fn load(engine: &Engine, root: &Path, expected: Option<&str>) -> Result<Self, String> {
        let (pack_digest, bytes) = digest(root)?;
        if expected.is_some_and(|rev| rev != pack_digest) {
            return Err(STALE.into());
        }
        let malformed = if expected.is_some() {
            STALE
        } else {
            BAD_PROFILE
        };
        let mut doc: Value = serde_json::from_slice(&bytes).map_err(|_| malformed)?;
        if doc["formatVersion"] != 1 {
            return Err(malformed.into());
        }
        let Value::Array(mut rows) = doc["components"].take() else {
            return Err(malformed.into());
        };
        if !effective_components(&mut rows) {
            return Err(malformed.into());
        }
        let meta = engine.data.join("meta");
        let index: Value = if meta.is_symlink() {
            None
        } else {
            contents(&meta.join("index.json"), MAX_PATCH)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        }
        .unwrap_or_default();
        let packages: HashSet<String> = array(&index["packages"])
            .iter()
            .filter_map(|v| v["uid"].as_str().map(str::to_owned))
            .collect();
        let files = revision::Files::capture(root, &rows);
        let revision = ComponentRevision(files.revision(&pack_digest));
        Ok(Self {
            root: root.to_path_buf(),
            revision,
            pack_digest,
            files,
            document: doc,
            rows,
            meta,
            packages,
        })
    }

    fn row(&self, uid: &str) -> Option<&Value> {
        self.rows.iter().find(|r| r["uid"] == uid)
    }
    fn base(&self) -> &str {
        self.row(MC).map(stored_version).unwrap_or_default()
    }
    fn catalogued(&self, uid: &str) -> bool {
        if self.packages.contains(uid) {
            return true;
        }
        let directory = self.meta.join(uid);
        let catalog = directory.join("index.json");
        safe_dir(&self.meta) && safe_dir(&directory) && !catalog.is_symlink() && catalog.is_file()
    }
    fn official(&self, uid: &str) -> bool {
        uid_valid(uid)
            && (uid == MC
                || loader(uid).is_some()
                || (self.row(uid).is_some() && self.catalogued(uid)))
    }
    fn cached(&self, engine: &Engine, row: &Value) -> Option<PathBuf> {
        let uid = text(&row["uid"]);
        let v = match text(&row["version"]) {
            "" => text(&row["cachedVersion"]),
            requested => requested,
        };
        let meta = engine.data.join("meta");
        if !uid_valid(uid) || !safe_name(v) || meta.is_symlink() || meta.join(uid).is_symlink() {
            return None;
        }
        let file = meta.join(uid).join(format!("{v}.json"));
        file.symlink_metadata()
            .ok()
            .filter(|m| m.is_file() && m.len() <= MAX_PATCH)
            .map(|_| file)
    }

    fn snapshot(self, engine: &Engine) -> Reply<ComponentProfile> {
        let mut links = Vec::with_capacity(self.rows.len());
        let mut indices = BTreeMap::new();
        let mut components: Vec<Component> = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let uid = text(&row["uid"]);
                let file = patch_path(&self.root, uid);
                let managed = file.is_some();
                let custom = file.filter(|p| p.is_file());
                let cached = self.cached(engine, row);
                let official = self.official(uid);
                indices.insert(uid, index);
                let mut relations = Relations::default();
                let problems = relations.load(custom.as_deref().or(cached.as_deref()));
                links.push(relations);
                Component {
                    uid: uid.into(),
                    name: name(row),
                    version: stored_version(row).into(),
                    enabled: enabled(row),
                    custom: custom.is_some(),
                    changeable: managed
                        && custom.is_none()
                        && (official || matches!(uid, "org.lwjgl" | "org.lwjgl3")),
                    removable: managed && row["important"] != true,
                    toggleable: managed && toggleable(row),
                    customizable: managed && custom.is_none() && cached.is_some(),
                    revertible: official
                        && custom
                            .as_ref()
                            .is_some_and(|p| p.metadata().is_ok_and(|m| m.len() <= MAX_PATCH)),
                    move_up: managed && index > 0,
                    move_down: managed && index + 1 < self.rows.len(),
                    problems,
                    override_path: custom,
                }
            })
            .collect();
        for (index, relations) in links.into_iter().enumerate() {
            let issues = relations.issues(&components[index], &components, &indices);
            components[index].problems.extend(issues);
        }
        let loaders = LOADERS
            .into_iter()
            .filter(|(uid, _)| self.row(uid).is_some() || loader_supported(uid, self.base()))
            .map(|(uid, name)| Loader {
                uid: uid.into(),
                name: name.into(),
            })
            .collect();
        Ok(ComponentProfile {
            revision: self.revision,
            components,
            loaders,
            pack: ManagedPack::read(&self.root)?,
            warning: None,
        })
    }

    fn encoded(&mut self) -> Reply<Vec<u8>> {
        if self.rows.len() > MAX_COMPONENTS {
            return Err("The instance would have too many components.".into());
        }
        self.document["components"] = Value::Array(std::mem::take(&mut self.rows));
        let bytes = serde_json::to_vec_pretty(&self.document).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_PACK {
            return Err("The edited component profile would be too large.".into());
        }
        Ok(bytes)
    }

    fn save(&mut self, changes: &imports::Changes) -> Reply<()> {
        let directory = Directory::open(&self.root, CHANGED, BAD_PROFILE)?;
        let pack = directory.read("mmc-pack.json")?.ok_or(CHANGED)?;
        if hex::encode(Sha256::digest(&pack.bytes)) != self.pack_digest {
            return Err(CHANGED.into());
        }
        let staged = directory.stage(self.encoded()?)?;
        staged.sync_all()?;
        changes.check()?;
        staged.publish("mmc-pack.json", Some(&pack))?;
        Ok(())
    }

    fn edit(
        &mut self,
        engine: &Engine,
        edit: &ComponentEdit,
        transaction: &mut imports::Changes,
    ) -> Result<(), String> {
        use ComponentEdit::*;
        let uid = edit.uid().ok_or(UNSUPPORTED)?;
        if !uid_valid(uid) {
            return Err("Invalid component identifier.".into());
        }
        let i = self
            .rows
            .iter()
            .position(|v| v["uid"] == uid)
            .ok_or("The component is no longer installed.")?;
        let file =
            patch_path(&self.root, uid).ok_or("The component's override path is unavailable.")?;
        match edit {
            OpenOverride(_) => {
                let config = engine.global()?;
                let editor = config
                    .get("JsonEditor")
                    .map(String::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("open");
                if !file.is_file()
                    || Command::new(editor)
                        .arg(&file)
                        .spawn()
                        .map(|mut child| {
                            std::thread::spawn(move || child.wait());
                        })
                        .is_err()
                {
                    return Err("Could not open the component override in the JSON editor.".into());
                }
            }
            Remove(_) if self.rows[i]["important"] != true => {
                transaction.remove_patch(&self.root, uid, &file)?;
                self.rows.remove(i);
            }
            Customize(_) if !file.exists() => {
                let cached = self.cached(engine, &self.rows[i]).ok_or(UNSUPPORTED)?;
                let bytes = contents(&cached, MAX_PATCH)?;
                let patch: Value = serde_json::from_slice(&bytes).map_err(|_| UNSUPPORTED)?;
                if patch["uid"] != uid
                    || problems(&patch)
                        .iter()
                        .any(|p| p.severity == ProblemSeverity::Error)
                {
                    return Err(UNSUPPORTED.into());
                }
                transaction.create(&file, bytes.as_slice())?;
            }
            Revert(_)
                if self.official(uid) && file.metadata().is_ok_and(|m| m.len() <= MAX_PATCH) =>
            {
                transaction.remove(&file)?;
            }
            Enable(_) | Disable(_) if toggleable(&self.rows[i]) => {
                if matches!(edit, Enable(_)) {
                    for conflict in array(&self.rows[i]["cachedConflicts"]) {
                        if let Some(installed) =
                            self.row(text(&conflict["uid"])).filter(|c| enabled(c))
                        {
                            return Err(format!(
                                "Disable or remove {} before enabling this component.",
                                name(installed)
                            ));
                        }
                    }
                }
                if matches!(edit, Disable(_)) {
                    self.rows[i]["disabled"] = json!(true);
                } else {
                    self.rows[i].as_object_mut().unwrap().remove("disabled");
                }
            }
            Move { .. } | MoveUp(_) | MoveDown(_) => {
                let target = match edit {
                    MoveUp(_) => i.checked_sub(1).ok_or(UNSUPPORTED)?,
                    MoveDown(_) if i + 1 < self.rows.len() => i + 1,
                    Move { target, .. } => self
                        .rows
                        .iter()
                        .position(|row| {
                            row["uid"] == target.as_str() && uid != target && uid_valid(target)
                        })
                        .ok_or("Choose a different installed component as the drop target.")?,
                    _ => return Err(UNSUPPORTED.into()),
                };
                let row = self.rows.remove(i);
                self.rows.insert(target, row);
            }
            _ => return Err(UNSUPPORTED.into()),
        }
        Ok(())
    }
}

impl Engine {
    pub fn instances_versions_open_folder(&self, folder: VersionFolder) -> Reply<PathBuf> {
        let root = self.instance(self.editor_id()?)?;
        let folder = match folder {
            VersionFolder::Minecraft => game_root(&root),
            VersionFolder::Libraries => root.join("libraries"),
        };
        if folder.is_symlink() {
            return Err("The selected folder is a link or is outside this instance.".into());
        }
        if !folder.exists() {
            let _ = fs::create_dir(&folder);
        }
        if !folder.is_dir() || folder.canonicalize().as_ref().ok() != Some(&folder) {
            return Err("Could not access the selected instance folder.".into());
        }
        Ok(folder)
    }

    pub fn instances_versions(&self, (): ()) -> Reply<ComponentProfile> {
        let root = self.instance(self.editor_id()?)?;
        Profile::load(self, &root, None)?.snapshot(self)
    }

    pub fn preview_loader_install(
        &self,
        request: LoaderPreviewRequest,
    ) -> Reply<LoaderInstallPreview> {
        let locked = self.locked_instance(self.editor_id()?)?;
        check_loader_path(&locked.path, &request.uid)?;
        let profile = Profile::load(self, &locked.path, None)?;
        if profile.revision != request.revision {
            return Err(CHANGED.into());
        }
        profile.preview(self, request)
    }

    pub fn instances_versions_update(&self, update: ComponentUpdate) -> Reply<ComponentProfile> {
        let id = self.editor_id()?;
        let locked = self.locked_instance(id)?;
        let root = &locked.path;
        let expected = if let ComponentUpdate::Install { preview, .. } = &update {
            if preview.root != *root {
                return Err(STALE.into());
            }
            check_loader_path(root, &preview.uid)?;
            Some(preview.pack_digest.as_str())
        } else {
            None
        };
        let mut profile = Profile::load(self, root, expected)?;
        let reload = matches!(update, ComponentUpdate::Reload);
        let mut resolve = reload;
        let mut minecraft_selection = false;
        let mut warning = None;
        let mut replacing_dependency = false;
        let cancelled = || self.stopping();
        if !reload {
            match &update {
                ComponentUpdate::Edit { revision, edit } => {
                    if *revision != profile.revision {
                        return Err(CHANGED.into());
                    }
                    if let ComponentEdit::SetVersion { uid, version } = edit {
                        replacing_dependency = profile.set_version(self, uid, version, None)?;
                        resolve = true;
                        minecraft_selection = uid == MC;
                    }
                }
                ComponentUpdate::Install { preview, actions } => {
                    replacing_dependency = profile.set_version(
                        self,
                        &preview.uid,
                        &preview.version,
                        Some((preview, actions)),
                    )?;
                    resolve = true;
                }
                ComponentUpdate::Reload => unreachable!(),
            }
            let mut overrides = None;
            if replacing_dependency {
                let mut revisions =
                    OverrideRevisions::capture(self, root, &profile.rows, &cancelled)?;
                let minecraft = profile.base().to_owned();
                self.resolve_components(
                    root,
                    &mut profile.rows,
                    &minecraft,
                    false,
                    &cancelled,
                    &mut revisions,
                )
                .map_err(|error| format!("Could not change the version. {error}"))?;
                overrides = Some(revisions);
                resolve = false;
            }
            let _mutation = self.library_mutation()?;
            if !locked.current()
                || self.instance(id)? != *root
                || digest(root)?.0 != profile.pack_digest
            {
                return Err(CHANGED.into());
            }
            match &update {
                ComponentUpdate::Edit {
                    edit: ComponentEdit::SetVersion { uid, .. },
                    ..
                } => profile.recheck_selection(uid)?,
                ComponentUpdate::Install { preview, .. } => {
                    profile.recheck_selection(&preview.uid)?
                }
                _ => {}
            }
            if let Some(revisions) = overrides
                && !revisions.current()?
            {
                return Err(CHANGED.into());
            }
            let mut changes = imports::Changes::new(std::mem::take(&mut profile.files));
            if let ComponentUpdate::Edit { edit, .. } = &update {
                match edit {
                    ComponentEdit::AddEmpty { .. }
                    | ComponentEdit::ImportJson(_)
                    | ComponentEdit::AddJarMod(_)
                    | ComponentEdit::ReplaceJar(_)
                    | ComponentEdit::AddAgent(_) => profile.import(edit, &mut changes)?,
                    ComponentEdit::SetVersion { .. } => {}
                    _ => profile.edit(self, edit, &mut changes)?,
                }
                if matches!(edit, ComponentEdit::OpenOverride(_)) {
                    return profile.snapshot(self);
                }
            }
            if minecraft_selection {
                profile.save_minecraft(self, &locked)?;
            } else {
                profile.save(&changes)?;
            }
            warning = changes.commit();
        }
        if resolve && let Err(error) = self.resolve_profile(&locked.path, false) {
            if error.contains("changed while") || error.contains("changed on disk") {
                return Err(error);
            }
            let prefix = if reload {
                "Could not resolve the reloaded components."
            } else {
                "Version saved. Sheep could not resolve its dependencies."
            };
            warning = Some(format!("{prefix} {error}"));
        }
        let mut updated = Profile::load(self, &locked.path, None)?.snapshot(self)?;
        updated.warning = warning;
        drop(locked);
        self.changed();
        Ok(updated)
    }
}

fn check_loader_path(root: &Path, uid: &str) -> Reply<()> {
    if loader(uid).is_none() || patch_path(root, uid).is_none_or(|p| p.exists()) {
        return Err("The loader override path is unavailable or already in use.".into());
    }
    Ok(())
}

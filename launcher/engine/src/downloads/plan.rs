use super::install::fingerprint;
use super::*;
use crate::platform_fs::{MetadataExt, Snapshot};
use std::{collections::VecDeque, io::Read};
use unicode_normalization::UnicodeNormalization;

#[derive(Default)]
struct Installed {
    files: BTreeMap<String, String>,
    hashes: BTreeMap<String, Vec<String>>,
}

pub(super) struct Prepared {
    pub plan: InstallPlan,
    roots: Vec<Resource>,
    resolution: Resolution,
    source: Option<Source>,
}

impl Prepared {
    fn confirm(&self, confirmed: Option<&InstallPlan>) -> Reply<()> {
        let requires_confirmation = self.plan.selected.is_none()
            || self.source.is_some()
            || !self.resolution.dependencies.is_empty()
            || !self.resolution.satisfied.is_empty()
            || !self.resolution.manual.is_empty();
        if (requires_confirmation || confirmed.is_some()) && confirmed != Some(&self.plan) {
            return Err("Review the installation plan again. The files or dependency settings have changed.".into());
        }
        Ok(())
    }

    pub(super) fn install(
        self,
        catalog: &Catalog<'_>,
        confirmed: Option<InstallPlan>,
    ) -> Reply<super::Installed> {
        self.confirm(confirmed.as_ref())?;
        catalog.publish(
            &self.roots,
            &self.resolution.dependencies,
            &self.resolution.satisfied,
            self.source.as_ref(),
        )
    }
}

struct Resolution {
    dependencies: Vec<Resource>,
    satisfied: Vec<(Resource, String)>,
    parents: BTreeMap<String, Vec<String>>,
    manual: Vec<Dependency>,
    version_projects: BTreeMap<String, String>,
}

impl Resolution {
    fn bind_metadata(&mut self, roots: &mut [Resource], loaders: &[String]) {
        for resource in roots.iter_mut().chain(&mut self.dependencies) {
            let Some(dependencies) = resource
                .version
                .get_mut("dependencies")
                .and_then(Value::as_array_mut)
            else {
                continue;
            };
            for dependency in dependencies
                .iter_mut()
                .filter(|d| d["dependency_type"] == "required")
            {
                let mut project = text(&dependency["project_id"]);
                if project.is_empty() {
                    let Some(resolved) = self.version_projects.get(text(&dependency["version_id"]))
                    else {
                        continue;
                    };
                    project = resolved;
                }
                if let Some(replacement) = loader_override(project, loaders) {
                    dependency["project_id"] = json!(replacement);
                    dependency["version_id"] = Value::Null;
                } else if text(&dependency["project_id"]).is_empty() {
                    dependency["project_id"] = json!(project);
                }
            }
        }
    }
}

const INVALID_DEPENDENCY: &str = "Could not resolve the required Modrinth dependencies.";
const TOO_MANY: &str = "This version has too many required dependencies to install together.";

struct Requirement {
    project: String,
    version: String,
    parent: String,
    depth: u8,
}

#[derive(Default)]
struct Requirements {
    pending: VecDeque<Requirement>,
    edges: usize,
    versions: BTreeMap<String, String>,
}

fn loader_override(project: &str, loaders: &[String]) -> Option<&'static str> {
    let quilt = loaders.iter().any(|id| id == "quilt");
    if !quilt && !loaders.iter().any(|id| id == "fabric") {
        return None;
    }
    for (quilt_id, fabric_id) in [("qvIfYCYJ", "P7dR8mSH"), ("lwVhp9o5", "Ha28R6CL")] {
        let (from, to) = if quilt {
            (fabric_id, quilt_id)
        } else {
            (quilt_id, fabric_id)
        };
        if project == from {
            return Some(to);
        }
    }
    None
}

impl Requirements {
    fn push(&mut self, mut item: Requirement, loaders: &[String]) {
        if let Some(replacement) = loader_override(&item.project, loaders) {
            item.project = replacement.to_owned();
            item.version.clear();
        }
        if item.version.is_empty() {
            self.pending.push_back(item);
        } else {
            self.pending.push_front(item);
        }
    }

    fn collect(
        &mut self,
        resource: &Resource,
        depth: u8,
        loaders: &[String],
    ) -> Result<(), String> {
        for dependency in array(&resource.version["dependencies"])
            .iter()
            .filter(|d| d["dependency_type"] == "required")
        {
            self.edges += 1;
            if self.edges > 256 {
                return Err(TOO_MANY.into());
            }
            let project = text(&dependency["project_id"]);
            let version = text(&dependency["version_id"]);
            if (project.is_empty() && version.is_empty())
                || (!project.is_empty() && !valid_id(project))
                || (!version.is_empty() && !valid_id(version))
            {
                return Err(INVALID_DEPENDENCY.into());
            }
            self.push(
                Requirement {
                    project: project.to_owned(),
                    version: version.to_owned(),
                    parent: resource.name(),
                    depth,
                },
                loaders,
            );
        }
        Ok(())
    }
}

impl Installed {
    fn lookup(&self, resource: &Resource) -> Option<&[String]> {
        self.hashes.get(&resource.hash).map(Vec::as_slice)
    }
}

impl Catalog<'_> {
    fn installed(&self) -> Result<Installed, String> {
        let mut installed = Installed::default();
        if !self.folder.exists() && !self.folder.is_symlink() {
            return Ok(installed);
        }
        let dir = self
            .directory(false)
            .map_err(|_| "The mods folder could not be checked safely.")?;
        let mut size = 0u64;
        for entry in fs::read_dir(dir).map_err(|_| "The mods folder could not be read.")? {
            if self.engine.stopping() {
                return Err("The launcher is closing.".into());
            }
            let entry = entry.map_err(|_| "The mods folder could not be read.")?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !valid_file(enabled_name(&name), "mod") {
                continue;
            }
            let metadata = entry.path().linked_snapshot().map_err(|e| e.to_string())?;
            if !metadata.is_file() {
                continue;
            }
            size = size.saturating_add(metadata.len());
            if size > 1024 * 1024 * 1024 || installed.files.len() >= 1024 {
                return Err(
                    "The mods folder is too large to check for installed dependencies.".into(),
                );
            }
            let mut sha = String::new();
            if let Some(file) = fingerprint(&entry.path(), true) {
                if metadata.nlink() == 1 && enabled_name(&name) == name {
                    sha = file.sha512.clone();
                }
                for digest in [file.sha512, file.sha1] {
                    installed
                        .hashes
                        .entry(digest)
                        .or_default()
                        .push(name.clone());
                }
            }
            installed.files.insert(name, sha);
        }
        Ok(installed)
    }

    fn resolve(&self, roots: &[Resource], installed: &Installed) -> Result<Resolution, String> {
        self.resolve_with(
            roots,
            installed,
            |id| {
                #[cfg(feature = "qa-fixtures")]
                if self.engine.qa_instance_flag(&self.root, "no-dependency") == Some(b'1') {
                    return Ok(Vec::new());
                }
                let versions = self.version_list(id, false)?;
                #[cfg(feature = "qa-fixtures")]
                if self.engine.qa_instance_flag(&self.root, "shared-artifact") == Some(b'1') {
                    let mut versions = versions;
                    if let Some(entry) = versions.iter_mut().find(|v| installed.lookup(v).is_some())
                    {
                        entry.project["title"] = json!("Shared archive");
                        let mut alias = entry.clone();
                        alias.version["id"] = json!("qa-shared-archive");
                        versions.insert(0, alias);
                    }
                    return Ok(versions);
                }
                Ok(versions)
            },
            |pin| {
                #[cfg(feature = "qa-fixtures")]
                if pin == "qa-quilt-version"
                    && self
                        .engine
                        .qa_instance_flag(&self.root, "version-dependency")
                        == Some(b'1')
                {
                    return Ok(json!({"id":pin, "project_id":"qvIfYCYJ"}));
                }
                self.engine.modrinth_json(&format!("version/{pin}"), &[])
            },
        )
    }

    fn resolve_with(
        &self,
        roots: &[Resource],
        installed: &Installed,
        versions: impl Fn(&str) -> Result<Vec<Resource>, String>,
        version_by_id: impl Fn(&str) -> Reply<Value>,
    ) -> Result<Resolution, String> {
        let mut plan = Resolution {
            dependencies: Vec::new(),
            satisfied: Vec::new(),
            parents: BTreeMap::new(),
            manual: Vec::new(),
            version_projects: BTreeMap::new(),
        };
        let mut selected: BTreeMap<_, _> = roots
            .iter()
            .map(|r| (r.id().to_owned(), r.version_id().to_owned()))
            .collect();
        let initial = selected.len();
        let mut requirements = Requirements::default();
        for root in roots {
            if self.dependencies {
                requirements.collect(root, 20, &self.loaders)?;
            } else {
                plan.manual.extend(required(&root.version));
            }
        }
        while let Some(mut item) = requirements.pending.pop_front() {
            if self.engine.stopping() {
                return Err("The launcher is closing.".into());
            }
            if item.project.is_empty() {
                if let Some(project) = requirements.versions.get(&item.version) {
                    item.project.clone_from(project);
                } else {
                    let version = version_by_id(&item.version)?;
                    let project = text(&version["project_id"]);
                    if version["id"] != item.version || !valid_id(project) {
                        return Err(INVALID_DEPENDENCY.into());
                    }
                    item.project = project.to_owned();
                    requirements
                        .versions
                        .insert(item.version.clone(), item.project.clone());
                }
                requirements.push(item, &self.loaders);
                continue;
            }
            let id = item.project;
            let pin = item.version.as_str();
            let parents = plan.parents.entry(id.clone()).or_default();
            if !parents.contains(&item.parent) {
                parents.push(item.parent);
            }
            if let Some(version) = selected.get(&id) {
                if !pin.is_empty() && version != pin {
                    return Err("Conflicting required mod versions.".into());
                }
                continue;
            }
            if item.depth == 0 || selected.len() - initial >= 31 {
                return Err(TOO_MANY.into());
            }
            let candidates = versions(&id)?;
            let conflict = || {
                format!(
                    "A disabled, duplicate, or different version of {} is already installed.",
                    candidates
                        .first()
                        .map(Resource::name)
                        .unwrap_or_else(|| "a required mod".to_owned())
                )
            };
            if candidates.first().is_some_and(|entry| entry.id() != id) {
                return Err("Could not resolve the required Modrinth dependencies.".into());
            }
            let mut installed_file = None;
            let mut matching = None;
            for entry in &candidates {
                let Some(files) = installed.lookup(entry) else {
                    continue;
                };
                let [file] = files else {
                    return Err(conflict());
                };
                if enabled_name(file) != file || installed_file.is_some_and(|prior| prior != file) {
                    return Err(conflict());
                }
                installed_file = Some(file);
                if pin.is_empty() || entry.version_id() == pin {
                    matching.get_or_insert(entry);
                }
            }
            let resource = if let Some(file) = installed_file {
                let resource = matching.ok_or_else(conflict)?;
                plan.satisfied.push((resource.clone(), file.clone()));
                resource
            } else {
                let resource = candidates.iter().find(|v| {
                    if pin.is_empty() {
                        self.allowed(v)
                    } else {
                        v.version_id() == pin
                    }
                }).ok_or_else(|| {
                    let name = candidates.first().map(Resource::name).unwrap_or_else(|| "a required mod".into());
                    format!("No compatible version of {name} is available for this instance and its update channels.")
                })?;
                plan.dependencies.push(resource.clone());
                resource
            };
            selected.insert(id, resource.version_id().to_owned());
            requirements.collect(resource, item.depth - 1, &self.loaders)?;
        }
        plan.version_projects = requirements.versions;
        plan.dependencies.sort_by(|a, b| a.id().cmp(b.id()));
        plan.satisfied.sort_by(|a, b| a.0.id().cmp(b.0.id()));
        Ok(plan)
    }

    fn optional_candidates(&self, roots: &[Resource]) -> Vec<(String, String)> {
        let mut candidates = BTreeMap::<String, String>::new();
        let mut excluded = BTreeSet::new();
        if self.kind == "mod" {
            for root in roots {
                excluded.insert(root.id().to_owned());
                for dep in array(&root.version["dependencies"]) {
                    let id = text(&dep["project_id"]);
                    let pin = text(&dep["version_id"]);
                    if dep["dependency_type"] == "required" {
                        excluded.insert(id.to_owned());
                    }
                    if dep["dependency_type"] != "optional"
                        || !valid_id(id)
                        || (!pin.is_empty() && !valid_id(pin))
                    {
                        continue;
                    }
                    let selected = candidates.entry(id.to_owned()).or_default();
                    if !pin.is_empty() {
                        if !selected.is_empty() && selected != pin {
                            excluded.insert(id.to_owned());
                        }
                        *selected = pin.to_owned();
                    }
                }
            }
        }
        candidates
            .into_iter()
            .filter(|(id, _)| !excluded.contains(id))
            .take(12)
            .collect()
    }

    fn optional(
        &self,
        optional_projects: &BTreeSet<String>,
        roots: &mut Vec<Resource>,
        installed: &Installed,
        candidates: Vec<(String, String)>,
    ) -> Result<Vec<OptionalChoice>, String> {
        let mut requested = BTreeSet::new();
        if optional_projects.len() > 12 {
            return Err("Choose up to 12 optional dependencies.".into());
        }
        for id in optional_projects {
            if !valid_id(id) {
                return Err("An optional dependency has an invalid project ID.".into());
            }
            requested.insert(id.as_str());
        }
        let mut choices = Vec::new();
        for (project, pin) in candidates {
            let versions = match self.version_list(&project, false) {
                Ok(v) => v,
                Err(e) if requested.contains(project.as_str()) => return Err(e),
                Err(_) => continue,
            };
            if versions.iter().any(|v| installed.lookup(v).is_some()) {
                continue;
            }
            if let Some(item) = versions.iter().find(|v| {
                v.id() == project && (pin.is_empty() || v.version_id() == pin) && self.allowed(v)
            }) {
                choices.push(OptionalChoice {
                    project_id: project.clone(),
                    name: item.name(),
                    filename: item.filename().to_owned(),
                });
                if requested.remove(project.as_str()) {
                    roots.push(item.clone());
                }
            }
        }
        if !requested.is_empty() {
            return Err(
                "An optional dependency is no longer available. Review the queue again.".into(),
            );
        }
        Ok(choices)
    }

    fn review_dependencies(
        &self,
        optional_projects: Option<&BTreeSet<String>>,
        roots: &mut Vec<Resource>,
    ) -> Result<(Resolution, Vec<OptionalChoice>), String> {
        let candidates = if optional_projects.is_some() {
            self.optional_candidates(roots)
        } else {
            Vec::new()
        };
        let installed = if !candidates.is_empty()
            || (self.dependencies && roots.iter().any(|v| !required(&v.version).is_empty()))
        {
            self.installed()?
        } else {
            Installed::default()
        };
        let choices = if let Some(projects) = optional_projects {
            self.optional(projects, roots, &installed, candidates)?
        } else {
            Vec::new()
        };
        let mut plan = self.resolve(roots, &installed)?;
        if self.dependencies && self.metadata {
            plan.bind_metadata(roots, &self.loaders);
        }
        Ok((plan, choices))
    }

    pub(super) fn prepare(&self, selection: &Selection) -> Reply<Prepared> {
        if let Selection::Replace {
            version, source, ..
        } = selection
        {
            let current = self.identify(&source.file, Some(&source.sha512))?;
            if version.project_id != current.project_id
                || version.version_id == current.current_version_id
            {
                return Err("The selected replacement must be a different version of the same Modrinth project.".into());
            }
        }
        self.prepare_with(selection, |id| self.version_list(id, false))
    }

    fn prepare_with(
        &self,
        selection: &Selection,
        versions_for: impl Fn(&str) -> Reply<Vec<Resource>>,
    ) -> Reply<Prepared> {
        let (queue, optional, source) = match selection {
            Selection::Single(version) => (std::slice::from_ref(version), None, None),
            Selection::Replace {
                version, source, ..
            } => (std::slice::from_ref(version), None, Some(source)),
            Selection::Queue {
                versions,
                optional_projects,
            } => {
                if !(1..=12).contains(&versions.len()) {
                    return Err("Choose up to 12 projects for the download queue.".into());
                }
                (versions.as_slice(), Some(optional_projects), None)
            }
        };
        let bulk = optional.is_some();
        let mut roots = Vec::new();
        let mut projects = BTreeSet::new();
        for entry in queue {
            let project = &entry.project_id;
            let version = &entry.version_id;
            if !valid_id(project)
                || !valid_id(version)
                || !projects.insert(project.to_ascii_lowercase())
            {
                return Err("Choose one version per queued Modrinth project.".into());
            }
            let versions = versions_for(project)?;
            let item = versions
                .into_iter()
                .find(|v| v.version_id() == version && self.allowed(v))
                .ok_or(
                    "That file version is unavailable for this instance and its update channels.",
                )?;
            roots.push(item);
        }
        #[cfg(feature = "qa-fixtures")]
        if roots.len() == 1
            && roots[0].id() == "AANobbMI"
            && self
                .engine
                .qa_instance_flag(&self.root, "version-dependency")
                == Some(b'1')
        {
            roots[0].version["dependencies"] = json!([{
                "project_id":null,"version_id":"qa-quilt-version","dependency_type":"required"
            }]);
        }
        let (plan, mut choices) = self.review_dependencies(optional, &mut roots)?;
        let filename = source.map_or_else(|| roots[0].filename(), |v| v.file.id.as_str());
        let mut names = BTreeSet::new();
        for resource in roots.iter().chain(&plan.dependencies) {
            let name = if resource.id() == roots[0].id() {
                filename
            } else {
                resource.filename()
            };
            if !names.insert(enabled_name(name).to_lowercase().nfc().collect::<String>()) {
                return Err(if bulk {
                    "Queued files contain conflicting filenames."
                } else {
                    "The selected version and its dependencies contain conflicting filenames."
                }
                .into());
            }
        }
        let parents = |resource: &Resource| {
            plan.parents
                .get(resource.id())
                .map_or(&[][..], Vec::as_slice)
        };
        let dependencies: Vec<_> = plan
            .dependencies
            .iter()
            .map(|v| v.summary(parents(v)))
            .collect();
        let satisfied: Vec<_> = plan
            .satisfied
            .iter()
            .map(|(v, file)| {
                let mut value = v.summary(parents(v));
                value.filename.clone_from(file);
                value.release_type.clear();
                value
            })
            .collect();
        let queued = if bulk {
            choices.retain(|v| !plan.parents.contains_key(&v.project_id));
            roots.iter().map(|v| v.summary(parents(v))).collect()
        } else {
            Vec::new()
        };
        let selected = (!bulk).then(|| SelectedFile {
            hash: roots[0].hash.clone(),
            filename: filename.to_owned(),
            version_id: roots[0].version_id().to_owned(),
        });
        let output = InstallPlan {
            dependencies,
            satisfied_dependencies: satisfied,
            manual_dependencies: plan.manual.iter().take(20).cloned().collect(),
            manual_count: plan.manual.len(),
            destination: self.destination(),
            queued,
            optional_choices: choices,
            selected,
        };
        Ok(Prepared {
            roots,
            resolution: plan,
            source: source.cloned(),
            plan: output,
        })
    }

    pub(super) fn recheck_dependencies(
        &self,
        dependencies: &[Resource],
        satisfied: &[(Resource, String)],
    ) -> Result<(), String> {
        if dependencies.is_empty() && satisfied.is_empty() {
            return Ok(());
        }
        let installed = self.installed()?;
        if dependencies
            .iter()
            .any(|item| installed.lookup(item).is_some())
            || satisfied.iter().any(|(item, name)| {
                installed
                    .lookup(item)
                    .is_none_or(|files| files != [name.as_str()])
                    || installed.files.get(name).is_none_or(String::is_empty)
            })
        {
            return Err(super::install::DEPENDENCY_CHANGED.into());
        }
        Ok(())
    }

    pub(super) fn verify(&self, selection: &[String]) -> Reply<Report> {
        let installed = self.installed()?;
        let mut requested = BTreeSet::new();
        for entry in selection {
            let name = entry.as_str();
            if !installed.files.contains_key(name) || !requested.insert(name) {
                return Err("Some selected mods are missing or unreadable. Reopen the mod list and select them again.".into());
            }
        }
        if installed.files.is_empty() {
            return Err("There are no installed mods to check.".into());
        }
        let hashes = installed
            .files
            .iter()
            .filter(|(name, hash)| {
                !hash.is_empty() && (requested.is_empty() || requested.contains(name.as_str()))
            })
            .map(|(_, hash)| hash.as_str())
            .collect();
        let versions = self
            .engine
            .lookup_versions(&hashes, &|| self.engine.stopping())?;
        self.verify_lookup(&installed, &requested, &versions)
    }

    fn verify_lookup(
        &self,
        installed: &Installed,
        requested: &BTreeSet<&str>,
        versions: &Value,
    ) -> Reply<Report> {
        let mut unchecked = Vec::new();
        let mut checked = Vec::new();
        let mut roots = Vec::new();
        let mut projects = BTreeSet::new();
        for (filename, hash) in &installed.files {
            if !requested.is_empty() && !requested.contains(filename.as_str()) {
                continue;
            }
            let version = versions.get(hash).filter(|v| {
                !hash.is_empty()
                    && valid_id(text(&v["project_id"]))
                    && valid_id(text(&v["id"]))
                    && array(&v["files"])
                        .iter()
                        .any(|file| text(&file["hashes"]["sha512"]).eq_ignore_ascii_case(hash))
            });
            if let Some(version) = version.filter(|v| {
                valid_dependencies(v)
                    && array(&v["game_versions"])
                        .iter()
                        .any(|g| g == &self.game || g == &game_string(&self.game))
                    && array(&v["loaders"])
                        .iter()
                        .any(|l| self.loaders.iter().any(|id| id == text(l)))
            }) {
                let id = text(&version["project_id"]);
                if !projects.insert(id.to_owned())
                    || installed.hashes.get(hash).is_some_and(|v| v.len() > 1)
                {
                    return Err(
                        "A selected Modrinth project has duplicate or disabled copies.".into(),
                    );
                }
                checked.push(CheckedMod {
                    filename: filename.clone(),
                    version: limit(&version["name"], 128),
                });
                roots.push(Resource {
                    project: json!({"title":filename}),
                    version: version.clone(),
                    file: json!({"filename":filename}),
                    hash: hash.clone(),
                    hash_type: "sha512",
                });
            } else {
                unchecked.push(filename.clone());
            }
        }
        let plan = self.resolve(&roots, installed)?;
        let missing = plan
            .dependencies
            .iter()
            .map(|v| MissingDependency {
                name: v.name(),
                filename: v.filename().to_owned(),
                version: limit(&v.version["name"], 128),
            })
            .collect();
        Ok(Report {
            checked_mods: checked,
            unchecked,
            missing,
        })
    }
}

pub(super) fn lookup_bytes(
    response: ureq::http::Response<ureq::Body>,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let failed = "Could not check installed mods on Modrinth. Try again.";
    if !response.status().is_success() || stop() {
        return Err(failed.into());
    }
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| failed)?;
    if stop() || bytes.len() as u64 > LIMIT {
        return Err(failed.into());
    }
    Ok(bytes)
}

impl Engine {
    pub(super) fn lookup_versions(
        &self,
        hashes: &BTreeSet<&str>,
        cancel: &dyn Fn() -> bool,
    ) -> Reply<Value> {
        if hashes.is_empty() {
            return Ok(json!({}));
        }
        let agent = self.http()?;
        let body = json!({"hashes":hashes,"algorithm":"sha512"}).to_string();
        files::interruptible(&agent, cancel, |stop| {
            let failed = "Could not check installed mods on Modrinth. Try again.";
            let response = agent
                .post("https://api.modrinth.com/v2/version_files")
                .header("Content-Type", "application/json")
                .send(body.as_bytes())
                .map_err(|_| failed)?;
            let lookup: Value = serde_json::from_slice(&lookup_bytes(response, stop)?)
                .map_err(|_| "Modrinth returned an invalid version lookup.")?;
            if !lookup.is_object() {
                return Err("Modrinth returned an invalid version lookup.".into());
            }
            Ok(lookup)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resource(project: &str, version: &str, edges: &[(&str, &str)]) -> Resource {
        let dependencies = edges
            .iter()
            .map(|(id, pin)| {
                json!({
                    "project_id":id, "version_id":pin, "dependency_type":"required"
                })
            })
            .collect::<Vec<_>>();
        Resource {
            project: json!({"title":project}),
            version: json!({"project_id":project,"id":version,"version_type":"release","dependencies":dependencies}),
            file: json!({"filename":format!("{project}.jar")}),
            hash: format!("{project}-{version}"),
            hash_type: "sha512",
        }
    }

    #[test]
    fn typed_approval_is_bound_to_the_destination_and_every_reviewed_file() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let mut catalog = super::super::tests::catalog(&engine, "mod");
        let version = VersionRef {
            project_id: "root".into(),
            version_id: "one".into(),
        };
        let single = Selection::Single(version.clone());
        let queue = Selection::Queue {
            versions: vec![version.clone()],
            optional_projects: BTreeSet::new(),
        };
        let replacement = Selection::Replace {
            version,
            source: Source {
                file: FileSelection {
                    id: "renamed.jar.disabled".into(),
                    revision: String::new(),
                },
                sha512: "0".repeat(128),
            },
            channel: None,
        };
        let lookup = |id: &str| Ok(vec![resource(id, "one", &[])]);
        let original = catalog.prepare_with(&single, lookup).unwrap();
        assert!(original.confirm(None).is_ok());
        for selection in [&queue, &replacement] {
            let reviewed = catalog.prepare_with(selection, lookup).unwrap();
            assert!(reviewed.confirm(None).is_err());
            assert!(reviewed.confirm(Some(&reviewed.plan)).is_ok());
            assert!(reviewed.confirm(Some(&original.plan)).is_err());
            let changed = catalog
                .prepare_with(selection, |id| {
                    let mut file = resource(id, "one", &[]);
                    file.hash = "changed".into();
                    Ok(vec![file])
                })
                .unwrap();
            assert!(changed.confirm(Some(&reviewed.plan)).is_err());
        }
        catalog.dependencies = false;
        let manual = catalog
            .prepare_with(&single, |id| {
                Ok(vec![resource(id, "one", &[("dep", "pin")])])
            })
            .unwrap();
        assert!(manual.confirm(None).is_err());
        assert!(manual.confirm(Some(&original.plan)).is_err());
        assert_eq!(manual.plan.manual_dependencies[0].version_id, "pin");
        catalog.world_identity = "changed".into();
        let moved = catalog.prepare_with(&single, lookup).unwrap();
        assert!(moved.confirm(Some(&original.plan)).is_err());
        assert_eq!(fs::read_dir(&catalog.folder).unwrap().count(), 0);
    }

    #[test]
    fn typed_queue_rejects_duplicate_projects_and_unavailable_optional_choices() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let catalog = super::super::tests::catalog(&engine, "mod");
        let first = VersionRef {
            project_id: "root".into(),
            version_id: "one".into(),
        };
        let duplicate = VersionRef {
            project_id: "ROOT".into(),
            version_id: "two".into(),
        };
        let lookup = |id: &str| Ok(vec![resource(id, "one", &[])]);
        for versions in [
            vec![],
            vec![first.clone(), duplicate],
            vec![first.clone(); 13],
        ] {
            let queue = Selection::Queue {
                versions,
                optional_projects: BTreeSet::new(),
            };
            assert!(catalog.prepare_with(&queue, lookup).is_err());
        }
        let queue = Selection::Queue {
            versions: vec![first],
            optional_projects: BTreeSet::from(["missing".into()]),
        };
        assert!(catalog.prepare_with(&queue, lookup).is_err());
    }

    #[test]
    fn queue_scans_installed_mods_only_for_dependency_checks() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let mut catalog = super::super::tests::catalog(&engine, "mod");
        let large = catalog.folder.join("Existing.jar.disabled");
        let size = 1024 * 1024 * 1024 + 1;
        fs::File::create(&large).unwrap().set_len(size).unwrap();
        let queue = BTreeSet::new();
        let mut roots = vec![resource("root", "one", &[])];
        let (plan, choices) = catalog
            .review_dependencies(Some(&queue), &mut roots)
            .unwrap();
        assert!(plan.dependencies.is_empty() && choices.is_empty());
        roots[0].version["dependencies"] = json!([
            {"dependency_type":"optional","project_id":"root"},
            {"dependency_type":"required","project_id":"base"}
        ]);
        let too_large = "The mods folder is too large to check for installed dependencies.";
        assert!(
            matches!(catalog.review_dependencies(Some(&queue), &mut roots), Err(e) if e == too_large)
        );
        catalog.dependencies = false;
        let (plan, choices) = catalog
            .review_dependencies(Some(&queue), &mut roots)
            .unwrap();
        assert_eq!(
            plan.manual,
            [Dependency {
                project_id: "base".into(),
                version_id: String::new()
            }]
        );
        assert!(choices.is_empty());
        roots[0].version["dependencies"][0]["project_id"] = json!("extra");
        assert!(
            matches!(catalog.review_dependencies(Some(&queue), &mut roots), Err(e) if e == too_large)
        );
        assert_eq!(fs::metadata(large).unwrap().len(), size);
    }

    #[test]
    fn mandatory_loader_libraries_follow_the_selected_loader_after_version_lookup() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let mut catalog = super::super::tests::catalog(&engine, "mod");
        for (quilt, fabric) in [("qvIfYCYJ", "P7dR8mSH"), ("lwVhp9o5", "Ha28R6CL")] {
            for (loaders, input, expected) in [
                (vec!["fabric"], quilt, fabric),
                (vec!["quilt"], fabric, quilt),
                (vec!["fabric", "quilt"], fabric, quilt),
                (vec!["quilt", "fabric"], quilt, quilt),
                (vec!["forge"], quilt, quilt),
                (vec!["quilt"], "ordinary", "ordinary"),
            ] {
                catalog.loaders = loaders.into_iter().map(str::to_owned).collect();
                let mut roots = [
                    resource("first", "root", &[(input, "pinned")]),
                    resource("second", "root", &[("", "pinned")]),
                ];
                let mut plan = catalog
                    .resolve_with(
                        &roots,
                        &Installed::default(),
                        |project| {
                            assert_eq!(project, expected);
                            Ok(vec![
                                resource(project, "latest", &[]),
                                resource(project, "pinned", &[]),
                            ])
                        },
                        |version| Ok(json!({"id":version, "project_id":input})),
                    )
                    .unwrap();
                assert_eq!(plan.dependencies.len(), 1);
                assert_eq!(plan.dependencies[0].id(), expected);
                assert_eq!(
                    plan.dependencies[0].version_id(),
                    if input == expected {
                        "pinned"
                    } else {
                        "latest"
                    }
                );
                assert_eq!(plan.parents[expected].len(), 2);
                plan.bind_metadata(&mut roots, &catalog.loaders);
                for root in &roots {
                    let directory = tempfile::tempdir().unwrap();
                    let path = directory.path().join(".index");
                    fs::create_dir(&path).unwrap();
                    let sidecar = path.join("root.pw.toml");
                    super::super::install::write_index(
                        &sidecar,
                        root,
                        root.filename(),
                        false,
                        None,
                    )
                    .unwrap();
                    let reopened = crate::content::resources::metadata::indexes(
                        directory.path(),
                        "mods",
                        true,
                    )
                    .unwrap();
                    assert_eq!(reopened.len(), 1);
                    assert_eq!(reopened[0].required, [expected]);
                    let data = fs::read_to_string(sidecar)
                        .unwrap()
                        .parse::<toml::Table>()
                        .unwrap();
                    assert_eq!(
                        data["x-prismlauncher-dependencies"][0]["version"].as_str(),
                        Some(if input == expected { "pinned" } else { "" })
                    );
                }
            }
        }
    }

    #[test]
    fn unresolved_required_versions_block_automatic_installation_and_remain_in_manual_review() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let mut catalog = super::super::tests::catalog(&engine, "mod");
        let installed = Installed::default();
        let roots = [resource("root", "one", &[("dep", "pinned")])];
        for candidates in [Vec::new(), vec![resource("dep", "different", &[])]] {
            let result = catalog.resolve_with(
                &roots,
                &installed,
                |_| Ok(candidates.clone()),
                |_| unreachable!(),
            );
            assert!(
                matches!(result, Err(reason) if reason.starts_with("No compatible version of "))
            );
        }
        let result = catalog.resolve_with(
            &roots,
            &installed,
            |_| Err("Unavailable".into()),
            |_| unreachable!(),
        );
        assert!(matches!(result, Err(reason) if reason == "Unavailable"));
        catalog.dependencies = false;
        let review = catalog
            .resolve_with(&roots, &installed, |_| unreachable!(), |_| unreachable!())
            .unwrap();
        assert_eq!(review.manual, required(&roots[0].version));
        assert_eq!(review.manual.len(), 1);
        assert!(review.dependencies.is_empty());
        assert!(review.satisfied.is_empty());
    }

    #[test]
    fn explicit_requirements_win_over_unpinned_requests_and_keep_installation_checks() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let catalog = super::super::tests::catalog(&engine, "mod");
        let latest = resource("dep", "latest", &[]);
        let pinned = resource("dep", "pinned", &[("root", "")]);
        let resolve = |roots: &[Resource], installed: &Installed| {
            catalog.resolve_with(
                roots,
                installed,
                |_| Ok(vec![latest.clone(), pinned.clone()]),
                |_| unreachable!(),
            )
        };
        let roots = [
            resource("root", "one", &[("dep", "")]),
            resource("other", "two", &[("dep", "pinned")]),
        ];
        let mut installed = Installed::default();
        let plan = resolve(&roots, &installed).unwrap();
        assert_eq!(plan.dependencies.len(), 1);
        assert_eq!(plan.dependencies[0].version_id(), "pinned");
        assert_eq!(plan.parents["dep"].len(), 2);
        installed
            .hashes
            .insert(pinned.hash.clone(), vec!["dep.jar".into()]);
        let plan = resolve(&roots, &installed).unwrap();
        assert_eq!(plan.satisfied.len(), 1);
        assert!(plan.dependencies.is_empty());
        installed
            .hashes
            .insert(pinned.hash.clone(), vec!["dep.jar.disabled".into()]);
        assert!(resolve(&roots, &installed).is_err());
        let conflicting = resource("root", "one", &[("dep", "latest"), ("dep", "pinned")]);
        assert!(resolve(&[conflicting], &Installed::default()).is_err());
    }

    #[test]
    fn dependency_versions_sharing_an_installed_file_respect_pins_and_real_conflicts() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let catalog = super::super::tests::catalog(&engine, "mod");
        let latest = resource("dep", "latest", &[]);
        let mut older = resource("dep", "older", &[]);
        older.hash.clone_from(&latest.hash);
        let different = resource("dep", "different", &[]);
        let resolve = |pin: &str, installed: &Installed| {
            catalog.resolve_with(
                &[resource("root", "one", &[("dep", pin)])],
                installed,
                |_| Ok(vec![latest.clone(), older.clone(), different.clone()]),
                |_| unreachable!(),
            )
        };
        let mut installed = Installed::default();
        installed
            .hashes
            .insert(latest.hash.clone(), vec!["Renamed.jar".into()]);
        for (pin, expected) in [("", "latest"), ("latest", "latest"), ("older", "older")] {
            let plan = resolve(pin, &installed).unwrap();
            assert!(plan.dependencies.is_empty());
            assert_eq!(plan.satisfied.len(), 1);
            assert_eq!(plan.satisfied[0].0.version_id(), expected);
            assert_eq!(plan.satisfied[0].1, "Renamed.jar");
        }
        assert!(resolve("different", &installed).is_err());
        installed
            .hashes
            .insert(different.hash.clone(), vec!["different.jar".into()]);
        assert!(resolve("older", &installed).is_err());
        installed.hashes.remove(&different.hash);
        for copies in [
            vec!["a.jar".into(), "b.jar".into()],
            vec!["disabled.jar.disabled".into()],
        ] {
            installed.hashes.insert(latest.hash.clone(), copies);
            assert!(resolve("", &installed).is_err());
        }
    }

    #[test]
    fn dependency_limits_bound_depth_fanout_and_repeated_edges() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let catalog = super::super::tests::catalog(&engine, "mod");
        let root = resource("root", "one", &[("0", "")]);
        let chain = |end: usize| {
            catalog.resolve_with(
                std::slice::from_ref(&root),
                &Installed::default(),
                |key| {
                    let next = key.parse::<usize>().unwrap() + 1;
                    let name = next.to_string();
                    Ok(vec![if next == end {
                        resource(key, "v", &[])
                    } else {
                        resource(key, "v", &[(&name, "")])
                    }])
                },
                |_| unreachable!(),
            )
        };
        assert_eq!(chain(20).unwrap().dependencies.len(), 20);
        assert!(matches!(chain(21), Err(message) if message==TOO_MANY));
        let names = (0..32).map(|i| i.to_string()).collect::<Vec<_>>();
        let edges = names.iter().map(|id| (id.as_str(), "")).collect::<Vec<_>>();
        for rows in [edges, vec![("same", ""); 257]] {
            let root = resource("root", "one", &rows);
            let result = catalog.resolve_with(
                &[root],
                &Installed::default(),
                |id| Ok(vec![resource(id, "v", &[])]),
                |_| unreachable!(),
            );
            assert!(matches!(result,Err(message) if message==TOO_MANY));
        }
    }

    #[test]
    fn verify_uses_matching_artifacts_and_reports_unrecognized_or_disabled_files() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let catalog = super::super::tests::catalog(&engine, "mod");
        let path = catalog.folder.join("Fixture.jar");
        fs::write(&path, b"synthetic").unwrap();
        fs::write(catalog.folder.join("Disabled.jar.disabled"), b"disabled").unwrap();
        fs::write(catalog.folder.join("Other.jar"), b"unknown").unwrap();
        let installed = catalog.installed().unwrap();
        let hash = &installed.files["Fixture.jar"];
        let versions = json!({(hash): {
            "project_id":"fixture","id":"version","game_versions":["1.21.1"],
            "loaders":["fabric"],"name":"Fixture","files":[{"hashes":{"sha512":hash}}]
        }});
        let report = catalog
            .verify_lookup(&installed, &BTreeSet::new(), &versions)
            .unwrap();
        assert_eq!(report.checked_mods.len(), 1);
        assert_eq!(report.unchecked, ["Disabled.jar.disabled", "Other.jar"]);
        assert!(report.missing.is_empty());
        let mut mismatched = versions.clone();
        mismatched[hash]["files"][0]["hashes"]["sha512"] = json!("different");
        let report = catalog
            .verify_lookup(&installed, &BTreeSet::new(), &mismatched)
            .unwrap();
        assert_eq!(report.checked_mods.len(), 0);
        fs::copy(&path, catalog.folder.join("Fixture.jar.disabled")).unwrap();
        assert!(
            catalog
                .verify_lookup(&catalog.installed().unwrap(), &BTreeSet::new(), &versions)
                .is_err()
        );
    }
}

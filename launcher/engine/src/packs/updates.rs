use super::*;
use crate::InstalledInstance;
use crate::archive::{ModrinthInstall, ModrinthSource};
use crate::library::{LockedInstance, read_file};
use crate::settings::flag;
use zip::ZipArchive;

mod merge;
#[cfg(test)]
mod tests;

const LOST: &str = "The original Modrinth instance is no longer available.";
const STALE: &str = "The installed version changed. Reload the modpack versions.";
const INVALID_ARCHIVE: &str = "The selected archive has an invalid Modrinth pack index.";
const NO_INDEX: &str = "The installed pack index is missing.";
const BAD_SWITCH: &str = "The archive does not match the installed Modrinth pack.";
const HASH_CHANGED: &str = "The selected pack changed. Choose it again.";
const NO_MATCH: &str = "No matching Modrinth pack version is available.";
const LIMIT: u64 = 16 * 1024 * 1024;

fn get<'a>(cfg: &'a Config, key: &str) -> &'a str {
    cfg.get(key).map(String::as_str).unwrap_or_default()
}
fn managed(cfg: &Config) -> bool {
    flag(cfg, "ManagedPack") && get(cfg, "ManagedPackType") == "modrinth"
}

struct Manifest {
    data: Value,
    hash: String,
}

impl Manifest {
    fn parse(reader: impl Read) -> Result<Self, String> {
        let mut bytes = Vec::new();
        reader
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| INVALID_ARCHIVE)?;
        if bytes.len() as u64 > LIMIT {
            return Err(INVALID_ARCHIVE.into());
        }
        let data: Value = serde_json::from_slice(&bytes).map_err(|_| INVALID_ARCHIVE)?;
        if !crate::archive::managed_manifest(&data) {
            return Err(INVALID_ARCHIVE.into());
        }
        Ok(Self {
            data,
            hash: hex::encode(Sha256::digest(bytes)),
        })
    }

    fn archive(path: &Path) -> Result<Self, String> {
        const BAD: &str = "Choose a readable local .mrpack file.";
        const UNREADABLE: &str =
            "The selected archive does not contain a readable Modrinth pack index.";
        if !path.is_absolute()
            || path
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("mrpack"))
        {
            return Err(BAD.into());
        }
        let mut zip =
            ZipArchive::new(read_file(path, MAX_FILE).map_err(|_| BAD)?).map_err(|_| UNREADABLE)?;
        let index =
            crate::zip_entry::by_name(&mut zip, "modrinth.index.json").map_err(|_| UNREADABLE)?;
        Self::parse(index)
    }

    fn installed(path: &Path) -> Result<Self, String> {
        let index = files::child(path, "mrpack/modrinth.index.json")?;
        Self::parse(read_file(&index, LIMIT).map_err(|_| NO_INDEX)?)
    }

    fn name(&self) -> &str {
        text(&self.data["name"]).trim()
    }
}

#[derive(Clone, Copy)]
pub(crate) enum DuplicateSource<'a> {
    Local {
        name: &'a str,
        path: &'a Path,
        hash: &'a str,
        operation_id: Option<&'a str>,
    },
    Catalog(&'a CatalogInstall<'a>),
}

struct ManagedUpdate<'a> {
    instance_id: &'a str,
    install: ModrinthInstall<'a>,
    manifest_hash: Option<&'a str>,
    operation_id: Option<&'a str>,
}

#[derive(Clone)]
pub struct PackPreviewRequest {
    pub instance_id: String,
    pub path: PathBuf,
}

#[derive(Debug)]
pub struct PackPreview {
    pub matches: bool,
    pub version: String,
    pub manifest_hash: String,
}

#[derive(Clone)]
pub struct PackUpdateRequest {
    pub archive: PackPreviewRequest,
    pub manifest_hash: String,
    pub interactive: bool,
    pub expected_uuid: Option<String>,
    pub operation_id: Option<String>,
}

#[derive(Clone)]
pub struct PackVersionsRequest {
    pub instance_id: String,
    pub url: Option<String>,
    pub expected_uuid: Option<String>,
}

pub struct PackApplyRequest {
    pub source: PackVersionsRequest,
    pub installed: ManagedPackSnapshot,
    pub version_id: String,
    pub hash: String,
    pub interactive: bool,
    pub operation_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedPackSnapshot {
    pub project: String,
    pub id: String,
    pub name: String,
}

pub struct ManagedPackCatalog {
    pub installed: ManagedPackSnapshot,
    pub versions: Vec<ManagedPackRelease>,
}

pub struct ManagedPackRelease {
    pub id: String,
    pub name: String,
    pub title: String,
    pub version: String,
    pub release_time: String,
    pub kind: String,
    pub current: bool,
    pub hash: String,
    pub changelog: String,
}

fn snapshot(cfg: &Config) -> ManagedPackSnapshot {
    ManagedPackSnapshot {
        project: get(cfg, "ManagedPackID").to_owned(),
        id: get(cfg, "ManagedPackVersionID").to_owned(),
        name: get(cfg, "ManagedPackVersionName").to_owned(),
    }
}

fn source(cfg: &Config, url: Option<&str>) -> Result<(String, Option<Url>), String> {
    let installed = get(cfg, "ManagedPackID");
    let Some(raw) = url else {
        if !valid_id(installed) {
            return Err(
                "This pack has no Modrinth project. Choose a local archive or a Modrinth link."
                    .into(),
            );
        }
        return Ok((installed.to_owned(), None));
    };
    let invalid = "Enter a direct HTTPS download link from Modrinth for a .mrpack file.";
    let url = https(raw).map_err(|_| invalid)?;
    let parts = url.path().split('/').collect::<Vec<_>>();
    if url.host_str() != Some("cdn.modrinth.com")
        || url.query().is_some()
        || parts.len() != 6
        || parts[1] != "data"
        || parts[3] != "versions"
        || !valid_id(parts[2])
        || !valid_id(parts[4])
        || !parts[5].to_ascii_lowercase().ends_with(".mrpack")
    {
        return Err(invalid.into());
    }
    if !installed.is_empty() && installed != parts[2] {
        return Err("This download belongs to a different Modrinth project.".into());
    }
    if installed.is_empty() && get(cfg, "ManagedPackName").trim().is_empty() {
        return Err(
            "This pack has no Modrinth project. Choose a local archive or a Modrinth link.".into(),
        );
    }
    Ok((parts[2].to_owned(), Some(url)))
}

fn current(release: &modrinth::Release, old: &ManagedPackSnapshot) -> bool {
    if old.id.is_empty() {
        old.name == release.data["version_number"] || old.name == release.data["name"]
    } else {
        old.id == release.data["id"]
    }
}

impl Engine {
    fn managed_instance(
        &self,
        instance_id: &str,
        expected_uuid: Option<&str>,
    ) -> Result<LockedInstance, String> {
        let instance = self.locked_instance(instance_id)?;
        if !managed(&instance.config) {
            return Err("Choose a managed Modrinth instance.".into());
        }
        if let Some(uuid) = expected_uuid
            && get(&instance.config, "uuid") != uuid
        {
            return Err(LOST.into());
        }
        Ok(instance)
    }

    pub(crate) fn modrinth_duplicate(
        &self,
        source: DuplicateSource,
    ) -> Result<Option<CreationOutcome>, String> {
        if flag(&self.global()?, "SkipModpackUpdatePrompt") {
            return Ok(None);
        }
        let (project, version, operation_id) = match source {
            DuplicateSource::Local { operation_id, .. } => ("", "", operation_id),
            DuplicateSource::Catalog(install) => (install.project_id, install.version_id, None),
        };
        let mut targets = vec![];
        let mut items = vec![];
        for (folder, path) in self.instance_folders()? {
            let cfg = read_config(&path.join("instance.cfg"))?;
            let uuid = get(&cfg, "uuid");
            if uuid.is_empty() || !managed(&cfg) || get(&cfg, "ManagedPackID") != project {
                continue;
            }
            if let DuplicateSource::Local { name, .. } = source
                && !Manifest::installed(&path).is_ok_and(|old| old.name() == name)
            {
                continue;
            }
            let current = matches!(source, DuplicateSource::Catalog(_))
                && get(&cfg, "ManagedPackVersionID") == version;
            let stored = get(&cfg, "ManagedPackVersionName");
            let mut description = if stored.is_empty() {
                folder.clone()
            } else {
                format!("{stored} · {folder}")
            };
            if current {
                description += " · Already installed";
            }
            items.push(PackPromptItem {
                name: get(&cfg, "name").to_owned(),
                description: Some(description),
                update_disabled: current,
                ..Default::default()
            });
            targets.push((folder, uuid.to_owned()));
        }
        if items.is_empty() {
            return Ok(None);
        }
        let decision = self.decide(PackPromptKind::Duplicate, items, &|| {
            self.import_cancelled(operation_id)
        })?;
        let (instance_id, uuid) = match decision {
            Answer::Cancel => return Ok(Some(CreationOutcome::Cancelled)),
            Answer::Separate => return Ok(None),
            Answer::Update(index) => targets.get(index).ok_or(LOST)?.clone(),
            _ => return Err(LOST.into()),
        };
        let updated = if let DuplicateSource::Local { path, hash, .. } = source {
            self.instances_modpack_update(PackUpdateRequest {
                archive: PackPreviewRequest {
                    instance_id,
                    path: path.to_owned(),
                },
                manifest_hash: hash.to_owned(),
                interactive: true,
                expected_uuid: Some(uuid),
                operation_id: operation_id.map(str::to_owned),
            })
        } else {
            let source = PackVersionsRequest {
                instance_id,
                url: None,
                expected_uuid: Some(uuid),
            };
            let catalog = self.instances_modpack_versions(source.clone())?;
            if catalog.installed.project != project {
                return Err(LOST.into());
            }
            let selected = catalog
                .versions
                .iter()
                .find(|v| v.id == version)
                .ok_or("That Modrinth modpack version is unavailable.")?;
            self.instances_modpack_apply(PackApplyRequest {
                source,
                installed: catalog.installed,
                version_id: version.to_owned(),
                hash: selected.hash.clone(),
                interactive: true,
                operation_id: None,
            })
        };
        match updated {
            Err(error) if error == CANCELLED => Ok(Some(CreationOutcome::Cancelled)),
            Ok(result) => Ok(Some(CreationOutcome::Updated(result))),
            Err(error) => Err(error),
        }
    }

    pub fn instances_modpack_preview(&self, request: PackPreviewRequest) -> Reply<PackPreview> {
        let instance = self.managed_instance(&request.instance_id, None)?;
        let manifest = Manifest::archive(&request.path)?;
        let matches =
            Manifest::installed(&instance.path).is_ok_and(|old| old.name() == manifest.name());
        Ok(PackPreview {
            matches,
            version: text(&manifest.data["versionId"]).to_owned(),
            manifest_hash: manifest.hash,
        })
    }

    pub fn instances_modpack_update(&self, request: PackUpdateRequest) -> Reply<InstalledInstance> {
        let instance = self.managed_instance(
            &request.archive.instance_id,
            request.expected_uuid.as_deref(),
        )?;
        let manifest = Manifest::archive(&request.archive.path)?;
        let previous = Manifest::installed(&instance.path)?;
        if previous.name() != manifest.name() {
            return Err(BAD_SWITCH.into());
        }
        if request.manifest_hash != manifest.hash {
            return Err(HASH_CHANGED.into());
        }
        let update = ManagedUpdate {
            instance_id: &request.archive.instance_id,
            install: ModrinthInstall {
                project_id: get(&instance.config, "ManagedPackID"),
                interactive: request.interactive,
                updating: true,
                ..Default::default()
            },
            manifest_hash: Some(&request.manifest_hash),
            operation_id: request.operation_id.as_deref(),
        };
        self.update_pack(&instance, &update, &request.archive.path, &previous)
    }

    pub fn instances_modpack_versions(
        &self,
        request: PackVersionsRequest,
    ) -> Reply<ManagedPackCatalog> {
        let instance =
            self.managed_instance(&request.instance_id, request.expected_uuid.as_deref())?;
        let (project, url) = source(&instance.config, request.url.as_deref())?;
        let installed = snapshot(&instance.config);
        drop(instance);
        let versions = self
            .releases(&project, true)?
            .into_iter()
            .filter(|release| url.as_ref().is_none_or(|u| release.url == u.as_str()))
            .map(|release| {
                let fields = &release.data;
                ManagedPackRelease {
                    id: text(&fields["id"]).to_owned(),
                    name: release.label(),
                    title: text(&fields["name"]).to_owned(),
                    version: text(&fields["version_number"]).to_owned(),
                    release_time: text(&fields["date_published"]).to_owned(),
                    kind: text(&fields["version_type"]).to_owned(),
                    current: current(&release, &installed),
                    hash: release.hash,
                    changelog: text(&fields["changelog"]).to_owned(),
                }
            })
            .collect::<Vec<_>>();
        if versions.is_empty() {
            return Err(NO_MATCH.into());
        }
        Ok(ManagedPackCatalog {
            installed,
            versions,
        })
    }

    pub fn instances_modpack_apply(&self, request: PackApplyRequest) -> Reply<InstalledInstance> {
        let instance = self.managed_instance(
            &request.source.instance_id,
            request.source.expected_uuid.as_deref(),
        )?;
        let (project, url) = source(&instance.config, request.source.url.as_deref())?;
        let installed = snapshot(&instance.config);
        if request.installed != installed || !valid_id(&request.version_id) {
            return Err(STALE.into());
        }
        let previous = Manifest::installed(&instance.path)?;
        let release = self
            .releases(&project, false)?
            .into_iter()
            .find(|r| {
                r.data["id"] == request.version_id
                    && url.as_ref().is_none_or(|u| r.url == u.as_str())
            })
            .ok_or(NO_MATCH)?;
        if current(&release, &installed) {
            return Err("This version is already installed.".into());
        }
        if release.hash != request.hash {
            return Err("The archive changed. Reload the modpack versions.".into());
        }
        let update = ManagedUpdate {
            instance_id: &request.source.instance_id,
            install: ModrinthInstall {
                project_id: &project,
                version_id: &request.version_id,
                interactive: request.interactive,
                updating: true,
                source: if url.is_some() {
                    ModrinthSource::Import
                } else {
                    ModrinthSource::VerifiedCatalog
                },
                ..Default::default()
            },
            manifest_hash: None,
            operation_id: request.operation_id.as_deref(),
        };
        let file = self.pack_file_cancellable(&release.url, &release.hash, MAX_FILE, &|| {
            self.stopping() || self.import_cancelled(update.operation_id)
        })?;
        self.update_pack(&instance, &update, file.path(), &previous)
    }

    fn update_pack(
        &self,
        instance: &LockedInstance,
        update: &ManagedUpdate,
        file: &Path,
        previous: &Manifest,
    ) -> Reply<InstalledInstance> {
        let _staging = self.begin_staging()?;
        let _guard = self
            .library
            .creating
            .try_lock()
            .map_err(|_| "Another instance operation is in progress.")?;
        let path = &instance.path;
        let cancel = || self.stopping() || self.import_cancelled(update.operation_id);
        let parent = path.parent().ok_or(LOST)?;
        let stage = tempfile::Builder::new()
            .prefix(".sheep-pack-")
            .tempdir_in(parent)
            .map_err(|e| e.to_string())?;
        let unpacked = stage.path().join("archive");
        let incoming = stage.path().join("incoming");
        let staged = stage.path().join("replacement");
        fs::create_dir(&unpacked).map_err(|e| e.to_string())?;
        fs::create_dir(&incoming).map_err(|e| e.to_string())?;
        self.extract_modrinth(file, &unpacked, &cancel)?;
        let manifest = Manifest::parse(read_file(&unpacked.join("modrinth.index.json"), LIMIT)?)?;
        if let Some(hash) = update.manifest_hash
            && manifest.hash != hash
        {
            return Err(HASH_CHANGED.into());
        }
        if get(&instance.config, "ManagedPackID").is_empty() && previous.name() != manifest.name() {
            return Err(BAD_SWITCH.into());
        }
        let previous_files = crate::archive::client_files(&previous.data)?;
        if !instance.current() {
            return Err(LOST.into());
        }
        let old = merge::snapshot(path, &cancel)?;
        let reused =
            self.import_modrinth_pack(&update.install, &incoming, &unpacked, Some(path), &cancel)?;
        let incoming_files = crate::archive::client_files(&manifest.data)?;
        let changes = self.review_overrides(
            update.install.interactive,
            path,
            &incoming,
            &reused,
            &cancel,
        )?;
        merge::assemble(
            path,
            &incoming,
            &staged,
            &changes,
            &previous_files,
            &incoming_files,
            &cancel,
        )?;
        if cancel() {
            return Err(CANCELLED.into());
        }
        let warning = self.prepare_created_instance(&staged, None, cancel)?;
        let _mutation = self.library_mutation()?;
        if !instance.current()
            || self.instance(update.instance_id)? != *path
            || old != merge::snapshot(path, &cancel)?
            || instance.config != read_config(&path.join("instance.cfg"))?
            || Manifest::installed(path)?.hash != previous.hash
        {
            return Err("Local files changed during the update. Review the pack again.".into());
        }
        self.publish_updated_pack(update.operation_id)?;
        self.exchange_managed_instance(path, &staged)?;
        self.changed();
        Ok(InstalledInstance {
            id: update.instance_id.to_owned(),
            warning,
        })
    }

    fn import_cancelled(&self, operation_id: Option<&str>) -> bool {
        operation_id.is_some_and(|id| !id.is_empty() && self.import_was_cancelled(id))
    }
}

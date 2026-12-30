use crate::{
    Config, Engine, LogLevel, Reply,
    metadata::{array, files, text},
    read_config, safe_name, write_atomic, write_config,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};
use tempfile::NamedTempFile;
use url::Url;

mod atl;
mod ftb;
mod modrinth;
#[cfg(feature = "qa-fixtures")]
mod modrinth_artwork_fixture;
mod prompts;
mod technic;
mod updates;

use crate::{CreationOutcome, CreationSettings};
pub use updates::{
    ManagedPackCatalog, ManagedPackRelease, ManagedPackSnapshot, PackApplyRequest, PackPreview,
    PackPreviewRequest, PackUpdateRequest, PackVersionsRequest,
};

#[derive(Clone)]
pub struct CreateRequest {
    pub settings: CreationSettings,
    pub source: CreateSource,
    pub interactive: bool,
}

#[derive(Clone)]
pub enum CreateSource {
    Custom {
        version: String,
        loader: Option<(String, String)>,
    },
    Catalog {
        provider: String,
        project_id: String,
        version_id: String,
        offer_duplicate_update: bool,
    },
}

pub(crate) struct CatalogInstall<'a> {
    project_id: &'a str,
    version_id: &'a str,
    interactive: bool,
}

pub use modrinth::{ModrinthProjectType, PackOption, PackOptions};
use prompts::Answer;
pub use prompts::{PackAction, PackPrompt, PackPromptItem, PackPromptKind, PackResponse};
pub(crate) use updates::DuplicateSource;

fn plain_description(source: &str) -> String {
    use markdown::{ParseOptions, mdast::Node};
    fn append(node: &Node, output: &mut String) {
        let Some(children) = node.children() else {
            match node {
                Node::Image(image) => output.push_str(&image.alt),
                Node::ImageReference(image) => output.push_str(&image.alt),
                Node::Break(_) => output.push('\n'),
                Node::Text(text) => output.push_str(&text.value),
                _ => output.push_str(&node.to_string()),
            }
            return;
        };
        let separator = match node {
            Node::Root(_)
            | Node::List(_)
            | Node::ListItem(_)
            | Node::Blockquote(_)
            | Node::Table(_) => "\n",
            Node::TableRow(_) => "\t",
            _ => "",
        };
        for (index, child) in children.iter().enumerate() {
            if index > 0 {
                output.push_str(separator);
            }
            append(child, output);
        }
    }
    let mut options = ParseOptions::gfm();
    options.constructs.html_flow = false;
    options.constructs.html_text = false;
    let Ok(document) = markdown::to_mdast(source, &options) else {
        return source.to_owned();
    };
    let mut output = String::new();
    append(&document, &mut output);
    output.trim().to_owned()
}

#[derive(Default)]
pub(crate) struct PackState {
    ftb: Mutex<ftb::Catalog>,
    prompt: Mutex<Option<prompts::Pending>>,
    logos: Mutex<HashMap<String, String>>,
    active_logos: Mutex<HashMap<String, Arc<OnceLock<bool>>>>,
}

impl PackState {
    fn load_logo(&self, key: &str, fetch: impl FnOnce() -> bool) -> bool {
        let slot = {
            let mut active = self.active_logos.lock().unwrap();
            if let Some(slot) = active.get(key) {
                if Arc::strong_count(slot) > 16 {
                    return false;
                }
                slot.clone()
            } else {
                if active.len() >= 32 {
                    return false;
                }
                let slot = Arc::new(OnceLock::new());
                active.insert(key.into(), slot.clone());
                slot
            }
        };
        let result = *slot.get_or_init(fetch);
        let mut active = self.active_logos.lock().unwrap();
        if active
            .get(key)
            .is_some_and(|current| Arc::ptr_eq(current, &slot))
        {
            active.remove(key);
        }
        result
    }
}

const UNAVAILABLE: &str = "CurseForge packs can only be imported from a local CurseForge ZIP.";
const INVALID: &str = "Invalid modpack search or project.";
const CANCELLED: &str = "Aborted";
const MAX_FILE: u64 = 2 * 1024 * 1024 * 1024;
const MAX_LOGO: u64 = 8 * 1024 * 1024;
const PAGE: usize = 25;

fn https(raw: &str) -> Result<Url, String> {
    PackRequest::File.url(raw)
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum PackRequest {
    Api,
    Logo,
    File,
    EmptyFtbFile,
    TechnicManifest,
    TechnicArchive,
}

impl PackRequest {
    fn url(self, raw: &str) -> Result<Url, String> {
        let url = Url::parse(raw).map_err(|_| "Invalid download URL.")?;
        let technic = matches!(self, Self::TechnicManifest | Self::TechnicArchive);
        if raw.len() > 4096
            || !(url.scheme() == "https" || (technic && url.scheme() == "http"))
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || url.fragment().is_some()
        {
            if technic {
                return Err("Invalid Technic download URL.".into());
            }
            return Err("Expected a direct HTTPS download.".into());
        }
        Ok(url)
    }

    fn redirect(self, from: &Url, location: &str) -> Result<Url, String> {
        let joined = from
            .join(location)
            .map_err(|_| "Invalid download redirect.")?;
        let next = self.url(joined.as_str())?;
        if from.scheme() == "https" && next.scheme() != "https" {
            return Err("The pack server redirected to an insecure download.".into());
        }
        if matches!(self, Self::Api | Self::Logo | Self::TechnicManifest)
            && next.host() != from.host()
        {
            return Err("The pack request was redirected to another server.".into());
        }
        Ok(next)
    }
}

fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

fn valid_version(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && safe_name(id)
        && !id.contains("..")
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.- +".contains(&b))
}

pub struct PackCatalogRequest {
    pub provider: String,
    pub query: PackQuery,
    pub filters: PackFilters,
}

pub enum PackQuery {
    Search {
        query: String,
        sort: String,
        offset: usize,
    },
    Project(String),
}

#[derive(Clone, Default)]
pub struct PackFilters {
    pub versions: BTreeSet<String>,
    pub loaders: BTreeSet<String>,
    pub category_ids: BTreeSet<String>,
    pub releases: BTreeSet<String>,
    pub open_source: bool,
    pub exclude_disclosure_types: Option<BTreeSet<String>>,
}

#[derive(Default)]
pub struct PackCatalog {
    pub projects: Vec<PackProject>,
    pub next_offset: Option<usize>,
    pub versions: Vec<PackVersion>,
    pub description: String,
    pub links: BTreeMap<String, String>,
}

#[derive(Clone)]
pub struct PackProject {
    pub id: String,
    pub name: String,
    pub description: String,
    pub logo_key: Option<String>,
    pub links: BTreeMap<String, String>,
}

pub struct PackVersion {
    pub id: String,
    pub name: String,
    pub recommended: bool,
}

impl PackState {
    fn project(
        &self,
        id: &str,
        name: &str,
        description: &str,
        logo: &str,
        host: &str,
    ) -> PackProject {
        PackProject {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            logo_key: self.register_logo(logo, host),
            links: BTreeMap::new(),
        }
    }

    fn register_logo(&self, raw: &str, host: &str) -> Option<String> {
        let url = https(raw).ok().filter(|url| url.host_str() == Some(host))?;
        let key = hex::encode(Sha256::digest(url.as_str().as_bytes()));
        let mut logos = self.logos.lock().unwrap();
        if logos.len() >= 10256 {
            logos.clear();
        }
        logos.insert(key.clone(), url.into());
        Some(key)
    }
}

fn page<T>(
    items: Vec<T>,
    offset: usize,
    limit: usize,
    project: impl FnMut(T) -> PackProject,
) -> PackCatalog {
    let more = items.len() > offset.saturating_add(limit);
    PackCatalog {
        projects: items
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(project)
            .collect(),
        next_offset: more.then(|| offset + limit),
        ..Default::default()
    }
}

fn check_hash(file: &mut fs::File, hash: &str) -> Result<(), String> {
    fn digest<D: Digest + Default>(file: &mut fs::File) -> Result<String, String> {
        use std::io::Seek;
        file.rewind().map_err(|e| e.to_string())?;
        let mut hash = D::default();
        let mut buffer = [0u8; 65536];
        loop {
            let size = file.read(&mut buffer).map_err(|e| e.to_string())?;
            if size == 0 {
                break;
            }
            hash.update(&buffer[..size]);
        }
        Ok(hex::encode(hash.finalize()))
    }
    let computed = match hash.len() {
        0 => return Ok(()),
        32 => digest::<md5::Md5>(file)?,
        40 => digest::<sha1::Sha1>(file)?,
        64 => digest::<Sha256>(file)?,
        128 => digest::<sha2::Sha512>(file)?,
        _ => return Err("Invalid pack checksum.".into()),
    };
    if !computed.eq_ignore_ascii_case(hash) {
        return Err("Download checksum mismatch.".into());
    }
    Ok(())
}

fn stage_download(
    kind: PackRequest,
    mut reader: impl Read,
    hash: &str,
    limit: u64,
    folder: Option<&Path>,
    stop: &dyn Fn() -> bool,
) -> Result<NamedTempFile, String> {
    let mut file = match folder {
        Some(path) => NamedTempFile::new_in(path),
        None => NamedTempFile::new(),
    }
    .map_err(|e| e.to_string())?;
    let mut bytes = 0;
    let mut buffer = [0u8; 65536];
    loop {
        if stop() {
            return Err(CANCELLED.into());
        }
        let size = reader
            .read(&mut buffer)
            .map_err(|_| "The download was interrupted.")?;
        if size == 0 {
            break;
        }
        if kind == PackRequest::EmptyFtbFile {
            return Err("Expected an empty file in the FTB pack.".into());
        }
        bytes += size as u64;
        if bytes > limit {
            return Err("The download exceeds the file size limit.".into());
        }
        file.write_all(&buffer[..size]).map_err(|e| e.to_string())?;
    }
    if bytes == 0 && (kind != PackRequest::EmptyFtbFile || hash.len() != 40) {
        return Err("The downloaded file is empty.".into());
    }
    check_hash(file.as_file_mut(), hash)?;
    Ok(file)
}

pub(crate) fn install_jar_mod(
    root: &Path,
    source: &Path,
    components: &mut Vec<Value>,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    let id = uuid::Uuid::new_v4().to_string();
    let filename = format!("{id}.jar");
    let uid = format!("custom.jarmod.{id}");
    let name = source.file_stem().unwrap_or_default().to_string_lossy();
    let input = crate::library::read_file(source, MAX_FILE)?;
    let folder = root.join("jarmods");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut output = NamedTempFile::new_in(&folder).map_err(|e| e.to_string())?;
    crate::archive::fs::copy_regular(input, &mut output, cancel)?;
    if cancel() {
        return Err(CANCELLED.into());
    }
    output
        .persist_noclobber(folder.join(&filename))
        .map_err(|e| e.error.to_string())?;
    let patch = json!({"formatVersion":1,"uid":uid,"name":format!("{name} (jar mod)"),"jarMods":[{
        "name":format!("custom.jarmods:{id}:1"),"MMC-filename":filename,"MMC-displayname":name,"MMC-hint":"local"
    }]});
    let patches = root.join("patches");
    fs::create_dir_all(&patches).map_err(|e| e.to_string())?;
    write_atomic(
        &patches.join(format!("{uid}.json")),
        patch.to_string().as_bytes(),
    )?;
    components.push(json!({"uid":uid,"cachedName":patch["name"]}));
    Ok(())
}

fn write_profile(root: &Path, minecraft: &str, loader: Option<(&str, &str)>) -> Result<(), String> {
    if !valid_version(minecraft) {
        return Err("Invalid Minecraft version.".into());
    }
    let mut components = vec![json!({"uid":"net.minecraft","version":minecraft,"important":true})];
    if let Some((uid, v)) = loader {
        if !valid_version(v)
            || !array(&crate::metadata::loaders())
                .iter()
                .any(|item| item["uid"] == uid)
        {
            return Err("Unsupported mod loader or version.".into());
        }
        components.push(json!({"uid":uid,"version":v}));
    }
    write_atomic(
        &root.join("mmc-pack.json"),
        &serde_json::to_vec_pretty(&json!({"formatVersion":1,"components":components}))
            .map_err(|e| e.to_string())?,
    )
}

fn save_managed(
    root: &Path,
    kind: &str,
    project: &str,
    name: &str,
    id: &str,
    version: &str,
) -> Result<(), String> {
    let path = root.join("instance.cfg");
    let mut cfg = read_config(&path)?;
    for (key, value) in [
        ("ManagedPack", "true"),
        ("ManagedPackType", kind),
        ("ManagedPackID", project),
        ("ManagedPackName", name),
        ("ManagedPackVersionID", id),
        ("ManagedPackVersionName", version),
    ] {
        cfg.insert(key.to_owned(), value.to_owned());
    }
    write_config(&path, &cfg)
}

fn modrinth_api(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("api.modrinth.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path().starts_with("/v2/")
}

fn modrinth_rpc(url: &Url) -> bool {
    modrinth_api(url)
        && (url.path() == "/v2/search"
            || url
                .path()
                .strip_prefix("/v2/project/")
                .is_some_and(|project| !project.is_empty() && !project.contains('/')))
}

impl Engine {
    fn pack_response(
        &self,
        agent: &ureq::Agent,
        raw: &str,
        kind: PackRequest,
        stop: &dyn Fn() -> bool,
    ) -> Result<ureq::Body, String> {
        let mut url = kind.url(raw)?;
        let api = kind == PackRequest::Api;
        let rpc = api && modrinth_rpc(&url);
        for _ in 0..6 {
            if stop() {
                return Err(CANCELLED.into());
            }
            let send = || {
                let mut request = agent.get(url.as_str());
                if api
                    && modrinth_api(&url)
                    && let Some(token) = self
                        .global()?
                        .get("ModrinthToken")
                        .filter(|s| !s.is_empty())
                {
                    request = request.header("Authorization", token.as_str());
                }
                request
                    .call()
                    .map_err(|_| "Could not connect to the pack server.".to_owned())
            };
            let response = if rpc {
                crate::retry::send(
                    |message| self.log_at(LogLevel::Warning, message),
                    || {
                        if stop() {
                            Err(CANCELLED.into())
                        } else {
                            Ok(std::time::Duration::MAX)
                        }
                    },
                    |_| send(),
                )?
            } else {
                send()?
            };
            if response.status().is_success()
                && (kind != PackRequest::EmptyFtbFile || response.status() == 200)
            {
                return Ok(response.into_body());
            }
            if response.status().is_redirection()
                && let Some(location) = response
                    .headers()
                    .get("location")
                    .and_then(|h| h.to_str().ok())
            {
                url = kind.redirect(&url, location)?;
                continue;
            }
            return Err(format!(
                "The pack server returned HTTP {}.",
                response.status().as_u16()
            ));
        }
        Err("Too many redirects from the pack server.".into())
    }

    fn pack_json(&self, url: &str) -> Reply<Value> {
        self.read_pack_json(url, PackRequest::Api)
    }

    fn read_pack_json(&self, url: &str, kind: PackRequest) -> Reply<Value> {
        let agent = self.http()?;
        files::interruptible(&agent, &|| self.stopping(), |stop| {
            let body = self.pack_response(&agent, url, kind, stop)?;
            let mut bytes = vec![];
            body.into_reader()
                .take(32 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| "Could not read the pack server response.")?;
            if bytes.len() > 32 * 1024 * 1024 {
                return Err("The pack server response is too large.".into());
            }
            serde_json::from_slice(&bytes)
                .map_err(|_| "The pack server returned an invalid response.".into())
        })
    }

    pub(crate) fn modrinth_json(&self, path: &str, query: &[(&str, &str)]) -> Reply<Value> {
        #[cfg(feature = "qa-fixtures")]
        if modrinth_artwork_fixture::active(self)? {
            return modrinth_artwork_fixture::response(path);
        }
        let mut url = https(&format!("https://api.modrinth.com/v2/{path}"))?;
        if !url.path().starts_with("/v2/") {
            return Err("Invalid Modrinth path.".into());
        }
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        self.pack_json(url.as_str())
    }

    fn pack_file(&self, url: &str, hash: &str, limit: u64) -> Result<NamedTempFile, String> {
        #[cfg(feature = "qa-fixtures")]
        if modrinth_artwork_fixture::active(self)? {
            let bytes = modrinth_artwork_fixture::download(url)?;
            return stage_download(
                PackRequest::File,
                bytes.as_slice(),
                hash,
                limit,
                None,
                &|| self.stopping(),
            );
        }
        self.pack_file_cancellable(url, hash, limit, &|| self.stopping())
    }

    fn pack_file_cancellable(
        &self,
        url: &str,
        hash: &str,
        limit: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<NamedTempFile, String> {
        self.pack_file_in(url, hash, limit, None, cancelled)
    }

    fn pack_file_in(
        &self,
        url: &str,
        hash: &str,
        limit: u64,
        folder: Option<&Path>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<NamedTempFile, String> {
        self.download_pack_file(PackRequest::File, url, hash, limit, folder, cancelled)
    }

    fn download_pack_file(
        &self,
        kind: PackRequest,
        url: &str,
        hash: &str,
        limit: u64,
        folder: Option<&Path>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<NamedTempFile, String> {
        let agent = self.http()?;
        files::interruptible(&agent, cancelled, |stop| {
            let reader = self.pack_response(&agent, url, kind, stop)?.into_reader();
            stage_download(kind, reader, hash, limit, folder, stop)
        })
    }

    pub fn packs_catalog(&self, request: PackCatalogRequest) -> Reply<PackCatalog> {
        if matches!(request.provider.as_str(), "curseforge" | "flame") {
            return Err(UNAVAILABLE.into());
        }
        let invalid = match &request.query {
            PackQuery::Project(id) => id.trim().is_empty() || id.len() > 256,
            PackQuery::Search { query, offset, .. } => {
                *offset > 10000 || query.chars().count() > 256
            }
        };
        if invalid {
            return Err(INVALID.into());
        }
        match request.provider.as_str() {
            "modrinth" => self.modrinth_catalog(&request.query, &request.filters),
            "atlauncher" => self.atl_catalog(&request.query),
            "ftb" => self.ftb_catalog(&request.query),
            "technic" => self.technic_catalog(&request.query),
            _ => Err("Unknown modpack source.".into()),
        }
    }

    pub(crate) fn register_resource_logo(&self, raw: &str) -> Option<String> {
        self.packs.register_logo(raw, "cdn.modrinth.com")
    }

    pub fn packs_logo(&self, key: String) -> Reply<Option<PathBuf>> {
        let key = key.as_str();
        let Some(url) = self.packs.logos.lock().unwrap().get(key).cloned() else {
            return Ok(None);
        };
        let cache = self.data.join("cache");
        if cache.is_symlink() {
            return Ok(None);
        }
        let path = files::child(&cache, &format!("pack-logos/{key}"))?;
        let cached = || {
            path.symlink_metadata()
                .is_ok_and(|m| m.is_file() && (1..=MAX_LOGO).contains(&m.len()))
        };
        let download = || -> Result<(), String> {
            let file =
                self.download_pack_file(PackRequest::Logo, &url, "", MAX_LOGO, None, &|| {
                    self.stopping()
                })?;
            let bytes = fs::read(file.path()).map_err(|e| e.to_string())?;
            let (w, h) = image::ImageReader::new(std::io::Cursor::new(&bytes))
                .with_guessed_format()
                .map_err(|e| e.to_string())?
                .into_dimensions()
                .map_err(|e| e.to_string())?;
            if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16777216 {
                return Err("Invalid image dimensions.".into());
            }
            fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            write_atomic(&path, &bytes)
        };
        if cached() || (self.packs.load_logo(key, || cached() || download().is_ok()) && cached()) {
            Ok(Some(path))
        } else {
            Ok(None)
        }
    }

    pub fn instances_create(&self, request: CreateRequest) -> Reply<CreationOutcome> {
        let (provider, project_id, version_id, offer_duplicate_update) = match request.source {
            CreateSource::Custom { version, loader } => {
                let loader = loader
                    .as_ref()
                    .map(|(uid, version)| (uid.as_str(), version.as_str()));
                return self
                    .create_local(&request.settings, &version, loader)
                    .map(CreationOutcome::Created);
            }
            CreateSource::Catalog {
                provider,
                project_id,
                version_id,
                offer_duplicate_update,
            } => (provider, project_id, version_id, offer_duplicate_update),
        };
        let provider = provider.as_str();
        if matches!(provider, "flame" | "curseforge") {
            return Err(UNAVAILABLE.into());
        }
        if !matches!(provider, "modrinth" | "atlauncher" | "ftb" | "technic") {
            return Err("Unknown modpack source.".into());
        }
        if project_id.is_empty() || version_id.is_empty() {
            return Err("Choose a modpack and version.".into());
        }
        let install = CatalogInstall {
            project_id: &project_id,
            version_id: &version_id,
            interactive: request.interactive,
        };
        if provider == "modrinth"
            && offer_duplicate_update
            && request.interactive
            && let Some(result) =
                self.modrinth_duplicate(updates::DuplicateSource::Catalog(&install))?
        {
            return Ok(result);
        }
        if provider == "modrinth" {
            return self
                .stage_instance_with_icon(&request.settings, None, |root| {
                    self.install_modrinth(&install, root)
                })
                .map(CreationOutcome::Created);
        }
        self.stage_instance(&request.settings, None, |root| match provider {
            "atlauncher" => self.install_atl(&install, root),
            "ftb" => self.install_ftb(&install, root),
            "technic" => self.install_technic(&install, root),
            _ => unreachable!(),
        })
        .map(CreationOutcome::Created)
    }
}

#[test]
fn pack_catalog_rejects_invalid_requests_and_unknown_artwork_before_network_access() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let request = |provider: &str, query| {
        engine.packs_catalog(PackCatalogRequest {
            provider: provider.into(),
            query,
            filters: PackFilters::default(),
        })
    };
    for id in ["", " ", "../bad", "vanilla"] {
        assert!(request("technic", PackQuery::Project(id.into())).is_err());
    }
    for (query, offset) in [("a".repeat(257), 0), (String::new(), 10001)] {
        assert_eq!(
            request(
                "ftb",
                PackQuery::Search {
                    query,
                    offset,
                    sort: "catalog".into()
                }
            )
            .err()
            .unwrap(),
            INVALID
        );
    }
    assert_eq!(
        request("flame", PackQuery::Project(String::new()))
            .err()
            .unwrap(),
        UNAVAILABLE
    );
    assert_eq!(
        request("unknown", PackQuery::Project("1".into()))
            .err()
            .unwrap(),
        "Unknown modpack source."
    );
    let empty = request(
        "technic",
        PackQuery::Search {
            query: "#fixture".into(),
            offset: 1,
            sort: String::new(),
        },
    )
    .unwrap();
    assert!(empty.projects.is_empty() && empty.next_offset.is_none());
    for key in ["", "../bad", "unknown"] {
        assert_eq!(engine.packs_logo(key.into()).unwrap(), None);
    }
}

#[test]
fn pack_catalog_pages_register_only_visible_trusted_artwork() {
    let state = PackState::default();
    let projects = vec![
        "https://cdn.modrinth.com/one",
        "https://other.invalid/two",
        "https://cdn.modrinth.com/three",
    ];
    let page = page(projects, 1, 1, |url| {
        state.project("id", "name", "", url, "cdn.modrinth.com")
    });
    assert_eq!(page.next_offset, Some(2));
    assert!(page.projects[0].logo_key.is_none());
    assert!(state.logos.lock().unwrap().is_empty());
}

#[cfg(test)]
#[test]
fn concurrent_artwork_requests_share_success_and_failure_and_allow_a_retry() {
    use std::{
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };
    let state = PackState::default();
    for outcome in [true, false] {
        thread::scope(|scope| {
            let (started, ready) = mpsc::channel();
            let (resume, gate) = mpsc::channel();
            let loader = &state;
            let first = scope.spawn(move || {
                loader.load_logo("icon", || {
                    started.send(()).unwrap();
                    gate.recv_timeout(Duration::from_secs(5)).unwrap();
                    outcome
                })
            });
            ready.recv_timeout(Duration::from_secs(5)).unwrap();
            let second = scope.spawn(|| state.load_logo("icon", || panic!("Duplicate transfer")));
            let deadline = Instant::now() + Duration::from_secs(3);
            while Arc::strong_count(&state.active_logos.lock().unwrap()["icon"]) < 3 {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(5));
            }
            assert!(state.load_logo("other", || true));
            resume.send(()).unwrap();
            assert_eq!(first.join().unwrap(), outcome);
            assert_eq!(second.join().unwrap(), outcome);
            assert!(state.active_logos.lock().unwrap().is_empty());
        });
    }
    assert!(state.load_logo("icon", || true));
}

#[test]
fn artwork_limits_bound_distinct_downloads_and_waiters() {
    let state = PackState::default();
    let slot = Arc::new(OnceLock::new());
    let waiters = vec![slot.clone(); 15];
    {
        let mut active = state.active_logos.lock().unwrap();
        active.insert("current".into(), slot.clone());
        for index in 1..32 {
            active.insert(index.to_string(), Arc::default());
        }
    }
    assert!(!state.load_logo("current", || panic!("Too many waiters")));
    assert!(!state.load_logo("new", || panic!("Too many active transfers")));
    drop(waiters);
    assert!(state.load_logo("current", || true));
    assert!(state.load_logo("new", || true));
}

#[test]
fn api_credentials_are_restricted_to_the_modrinth_origin() {
    assert!(modrinth_api(
        &Url::parse("https://api.modrinth.com/v2/search").unwrap()
    ));
    for path in ["search", "project/synthetic"] {
        assert!(modrinth_rpc(
            &Url::parse(&format!("https://api.modrinth.com/v2/{path}")).unwrap()
        ));
    }
    for path in [
        "project/synthetic/version",
        "tag/category",
        "version_file/hash",
        "version/id",
    ] {
        assert!(!modrinth_rpc(
            &Url::parse(&format!("https://api.modrinth.com/v2/{path}")).unwrap()
        ));
    }
    for value in [
        "http://api.modrinth.com/v2/project",
        "https://api.modrinth.com:8443/v2/search",
        "https://cdn.modrinth.com/v2/search",
        "https://api.modrinth.com.invalid/v2/search",
        "https://user@api.modrinth.com/v2/search",
        "https://api.modrinth.com/files/data",
    ] {
        assert!(!modrinth_api(&Url::parse(value).unwrap()));
    }
}

#[cfg(test)]
#[test]
fn downloaded_file_is_verified_in_the_destination_directory_and_never_clobbers() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("libraries");
    fs::create_dir(&folder).unwrap();
    let data = b"fixture";
    let hash = hex::encode(Sha256::digest(data));
    let staged = stage_download(
        PackRequest::File,
        data.as_slice(),
        &hash,
        7,
        Some(&folder),
        &|| false,
    )
    .unwrap();
    assert_eq!(staged.path().parent(), Some(folder.as_path()));
    let target = folder.join("fixture.jar");
    fs::write(&target, b"existing").unwrap();
    assert!(staged.persist_noclobber(&target).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"existing");
    assert!(
        stage_download(
            PackRequest::File,
            data.as_slice(),
            &"0".repeat(64),
            7,
            Some(&folder),
            &|| { false }
        )
        .is_err()
    );
    assert!(
        stage_download(
            PackRequest::File,
            data.as_slice(),
            &hash,
            6,
            Some(&folder),
            &|| false
        )
        .is_err()
    );
    assert!(
        stage_download(
            PackRequest::File,
            data.as_slice(),
            &hash,
            7,
            Some(&folder),
            &|| true
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    let next = folder.join("new.jar");
    stage_download(
        PackRequest::File,
        data.as_slice(),
        &hash,
        7,
        Some(&folder),
        &|| false,
    )
    .unwrap()
    .persist_noclobber(&next)
    .unwrap();
    assert_eq!(fs::read(next).unwrap(), data);
}

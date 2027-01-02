use super::java::JAVA_BIN;
use super::{
    DownloadPhase, JavaBuild, JavaBuildRequest, JavaDownload, JavaDownloadRequest,
    JavaDownloadResult, known, safe_id,
};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{
    Engine, Reply,
    library::rename_exclusive,
    metadata::{array, document, files, text},
    order::natural_cmp,
};
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const MAX_RUNTIME_ENTRIES: usize = 200_000;

pub(super) enum AutomaticRuntime {
    Ready(PathBuf),
    DownloadFailed(String),
}

#[cfg(any(windows, test))]
fn publish_windows_runtime(
    mut publish: impl FnMut() -> std::io::Result<()>,
    mut wait_and_validate: impl FnMut(std::time::Duration) -> Result<(), String>,
) -> Result<(), String> {
    let start = std::time::Instant::now();
    let mut delay = 40;
    loop {
        match publish() {
            Ok(()) => return Ok(()),
            Err(error)
                if matches!(error.raw_os_error(), Some(5 | 32 | 33))
                    && start.elapsed() < std::time::Duration::from_secs(8) =>
            {
                wait_and_validate(std::time::Duration::from_millis(delay))?;
                delay = (delay * 2).min(400);
            }
            Err(error) => return Err(format!("Could not publish the Java runtime. {error}")),
        }
    }
}

struct RuntimeStage {
    root: PathBuf,
    root_id: (u64, u64),
    target: PathBuf,
    previous: Option<Arc<RuntimeTree>>,
    staging: tempfile::TempDir,
}

#[derive(Eq, PartialEq)]
pub(super) struct RuntimeEntry {
    identity: (u64, u64),
    mode: u32,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    link: Option<PathBuf>,
}

pub(super) type RuntimeTree = BTreeMap<PathBuf, RuntimeEntry>;

pub(super) fn runtime_tree(
    root: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<RuntimeTree, String> {
    let mut tree = RuntimeTree::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        if cancelled() {
            return Err("Aborted".into());
        }
        let path = root.join(&relative);
        let metadata = path.linked_snapshot().map_err(|e| e.to_string())?;
        if metadata.is_dir() {
            for entry in fs::read_dir(&path).map_err(|e| e.to_string())? {
                if cancelled() {
                    return Err("Aborted".into());
                }
                if pending.len() + tree.len() >= MAX_RUNTIME_ENTRIES {
                    return Err("Too many entries in the managed Java installation.".into());
                }
                pending.push(relative.join(entry.map_err(|e| e.to_string())?.file_name()));
            }
        }
        let link = if metadata.is_symlink() {
            Some(fs::read_link(&path).map_err(|e| e.to_string())?)
        } else {
            None
        };
        let changed = if relative.as_os_str().is_empty() {
            (0, 0)
        } else {
            (metadata.ctime(), metadata.ctime_nsec())
        };
        tree.insert(
            relative,
            RuntimeEntry {
                identity: (metadata.dev(), metadata.ino()),
                mode: metadata.mode(),
                size: metadata.len(),
                modified: (metadata.mtime(), metadata.mtime_nsec()),
                changed,
                link,
            },
        );
    }
    Ok(tree)
}

pub(super) fn platform() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "mac-os-arm64",
        ("macos", "x86_64") => "mac-os-x64",
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("windows", "x86") => "windows-x86",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        _ => "",
    }
}

fn platform_runtimes<'a>(list: &'a Value, host: &'a str) -> impl Iterator<Item = &'a Value> {
    array(&list["runtimes"]).iter().filter(move |r| {
        runtime_rank(host, text(&r["runtimeOS"])).is_some() && safe_id(text(&r["name"]))
    })
}

fn runtime_rank(host: &str, runtime: &str) -> Option<u8> {
    match (host, runtime) {
        ("", _) => None,
        ("windows-arm64", "windows-x64") => Some(1),
        _ if host == runtime => Some(0),
        _ => None,
    }
}

pub(super) fn automatic_build<'a>(list: &'a Value, name: &str, host: &'a str) -> Option<&'a Value> {
    platform_runtimes(list, host)
        .filter(|runtime| runtime["name"] == name)
        .min_by_key(|runtime| {
            (
                !supported_download(runtime),
                runtime_rank(host, text(&runtime["runtimeOS"])),
            )
        })
}

fn supported_download(runtime: &Value) -> bool {
    matches!(text(&runtime["downloadType"]), "archive" | "manifest")
}

fn runtimes(list: &Value) -> impl Iterator<Item = &Value> {
    platform_runtimes(list, platform()).filter(|runtime| supported_download(runtime))
}

fn valid_checksum(hash: &str) -> bool {
    matches!(hash.len(), 40 | 64) && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn automatic_hash(config: &crate::Config, name: &str) -> Option<String> {
    let hashes: Value = serde_json::from_str(&super::hashes::current(config)?).ok()?;
    let hash = hashes.get(name)?.as_str()?;
    valid_checksum(hash).then(|| hash.to_owned())
}

fn version_parts(runtime: &Value) -> [u64; 4] {
    ["major", "minor", "security", "build"]
        .map(|key| runtime["version"][key].as_u64().unwrap_or_default())
}

fn release_instant(runtime: &Value) -> Option<time::OffsetDateTime> {
    use time::{
        Date, OffsetDateTime, PrimitiveDateTime,
        format_description::well_known::{Iso8601, Rfc3339},
    };
    let date = text(&runtime["releaseTime"]);
    OffsetDateTime::parse(date, &Rfc3339)
        .ok()
        .or_else(|| {
            PrimitiveDateTime::parse(date, &Iso8601::DEFAULT)
                .ok()
                .map(PrimitiveDateTime::assume_utc)
        })
        .or_else(|| {
            Date::parse(date, &Iso8601::DEFAULT)
                .ok()
                .map(|d| d.midnight().assume_utc())
        })
}

fn compare_builds(a: &Value, b: &Value) -> std::cmp::Ordering {
    let key = |runtime: &Value| {
        let [major, minor, security, build] = version_parts(runtime);
        (major, minor, security, build == 0, build)
    };
    key(a)
        .cmp(&key(b))
        .then_with(|| release_instant(a).cmp(&release_instant(b)))
        .then_with(|| {
            natural_cmp(
                &text(&a["name"]).to_lowercase(),
                &text(&b["name"]).to_lowercase(),
            )
        })
}

fn version(runtime: &Value) -> String {
    let mut parts = version_parts(runtime).to_vec();
    while parts.len() > 1 && parts.last() == Some(&0) {
        parts.pop();
    }
    parts
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

fn id(runtime: &Value) -> String {
    let id = format!(
        "{}|{}|{}",
        text(&runtime["name"]),
        version(runtime),
        text(&runtime["packageType"])
    );
    if cfg!(windows) {
        format!("{id}|{}", text(&runtime["runtimeOS"]))
    } else {
        id
    }
}

#[cfg(windows)]
fn executable(path: &Path) -> Result<(), String> {
    if path.is_file() {
        Ok(())
    } else {
        Err("Missing Java runtime file.".into())
    }
}

#[cfg(unix)]
fn executable(path: &Path) -> Result<(), String> {
    let mode = path
        .metadata()
        .map_err(|e| e.to_string())?
        .permissions()
        .mode()
        | 0o111;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())
}

fn runtime_path(root: &Path, name: &str) -> Result<PathBuf, String> {
    if !name.split('/').all(crate::safe_name) {
        return Err("Invalid Java runtime path.".into());
    }
    files::child(root, name)
}

#[cfg(any(windows, test))]
fn copy_link(
    root: &Path,
    path: &Path,
    target: &str,
    remaining: &mut u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let mut source = path.parent().ok_or("Invalid Java link.")?.to_owned();
    for part in target.split('/') {
        match part {
            "." => (),
            ".." if source != root => {
                source.pop();
            }
            name if crate::safe_name(name) && !name.contains(':') => source.push(name),
            _ => return Err("Invalid Java link.".into()),
        }
    }
    let source = source.canonicalize().map_err(|e| e.to_string())?;
    if !source.starts_with(root) || !source.is_file() {
        return Err("Invalid Java link target.".into());
    }
    let mut input = fs::File::open(source).map_err(|e| e.to_string())?;
    let size = input.metadata().map_err(|e| e.to_string())?.len();
    *remaining = remaining
        .checked_sub(size)
        .ok_or("Java archive too large.")?;
    let entries = ArchiveEntries {
        dest: root,
        root: None,
        links: Vec::new(),
        total: 0,
        count: 0,
        cancelled,
    };
    entries.copy_file(path, &mut input, 0, size)
}

fn finish_links(
    root: &Path,
    links: Vec<(PathBuf, String)>,
    total: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    #[cfg(windows)]
    let mut remaining = (4u64 * 1024 * 1024 * 1024).saturating_sub(total);
    #[cfg(unix)]
    let _ = total;
    for (path, target) in &links {
        if cancelled() {
            return Err("Aborted".into());
        }
        #[cfg(windows)]
        copy_link(root, path, target, &mut remaining, cancelled)?;
        #[cfg(unix)]
        link(root, path, target)?;
    }
    for (path, _) in links {
        if !path
            .canonicalize()
            .is_ok_and(|resolved| resolved.starts_with(root))
        {
            return Err("Java link outside its installation.".into());
        }
    }
    Ok(())
}

#[cfg(unix)]
fn link(root: &Path, path: &Path, target: &str) -> Result<(), String> {
    if target.is_empty() || Path::new(target).is_absolute() || target.contains(['\\', '\0']) {
        return Err("Invalid Java link.".into());
    }
    let mut depth = path
        .parent()
        .unwrap()
        .strip_prefix(root)
        .map_err(|e| e.to_string())?
        .components()
        .count();
    for component in Path::new(target).components() {
        match component {
            std::path::Component::ParentDir => {
                depth = depth
                    .checked_sub(1)
                    .ok_or("Java link outside its installation.")?
            }
            std::path::Component::Normal(_) => depth += 1,
            _ => {}
        }
    }
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    symlink(target, path).map_err(|e| e.to_string())
}

fn manifest(
    download: &impl Fn(&str, &Path, &str) -> Reply<()>,
    file: &Path,
    dest: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let manifest = document(file)?;
    let files = manifest["files"]
        .as_object()
        .ok_or("Invalid Java download manifest.")?;
    if files.len() > MAX_RUNTIME_ENTRIES {
        return Err("Too many entries in the Java download manifest.".into());
    }
    let mut links = Vec::new();
    for (name, entry) in files {
        if cancelled() {
            return Err("Aborted".into());
        }
        let path = runtime_path(dest, name)?;
        match text(&entry["type"]) {
            "directory" => fs::create_dir_all(&path).map_err(|e| e.to_string())?,
            "link" => links.push((path, text(&entry["target"]).to_owned())),
            "file" => {
                let raw = &entry["downloads"]["raw"];
                let hash = text(&raw["sha1"]);
                if hash.len() != 40 || !valid_checksum(hash) {
                    return Err("Missing or invalid Java manifest file checksum.".into());
                }
                download(text(&raw["url"]), &path, hash)?;
                if entry["executable"] == true {
                    executable(&path)?;
                }
            }
            _ => return Err("Invalid Java download manifest entry.".into()),
        }
    }
    finish_links(dest, links, 0, cancelled)
}

fn archive(file: &Path, dest: &Path, cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    let mut input = fs::File::open(file).map_err(|e| e.to_string())?;
    let mut signature = [0; 2];
    input
        .read_exact(&mut signature)
        .map_err(|e| e.to_string())?;
    let input = fs::File::open(file).map_err(|e| e.to_string())?;
    let mut entries = ArchiveEntries {
        dest,
        root: None,
        links: Vec::new(),
        total: 0,
        count: 0,
        cancelled,
    };
    if signature == [0x1f, 0x8b] {
        let decoder = flate2::read::GzDecoder::new(input);
        let mut archive = tar::Archive::new(decoder);
        for item in archive.entries().map_err(|e| e.to_string())? {
            let mut entry = item.map_err(|e| e.to_string())?;
            let name = entry.path().map_err(|e| e.to_string())?.into_owned();
            let kind = entry.header().entry_type();
            let mode = entry.header().mode().map_err(|e| e.to_string())?;
            let size = entry.size();
            let Some(path) = entries.destination(&name, size)? else {
                continue;
            };
            if kind.is_dir() {
                fs::create_dir_all(path).map_err(|e| e.to_string())?;
            } else if kind.is_symlink() {
                let target = entry
                    .link_name()
                    .map_err(|e| e.to_string())?
                    .ok_or("Missing Java link target.")?;
                let target = target.to_str().ok_or("Invalid Java link target.")?;
                entries.links.push((path, target.to_owned()));
            } else if kind.is_file() {
                entries.copy_file(&path, &mut entry, mode, size)?;
            } else {
                return Err("Unsupported Java archive entry.".into());
            }
        }
    } else {
        let mut zip = zip::ZipArchive::new(input).map_err(|e| e.to_string())?;
        for index in 0..zip.len() {
            let mut entry =
                crate::zip_entry::by_index(&mut zip, index).map_err(|e| e.to_string())?;
            let name = entry.enclosed_name().ok_or("Unsafe Java archive path.")?;
            let size = entry.size();
            let Some(path) = entries.destination(&name, size)? else {
                continue;
            };
            let mode = entry.unix_mode().unwrap_or_default();
            if entry.is_dir() {
                fs::create_dir_all(path).map_err(|e| e.to_string())?;
            } else if mode & 0o170000 == 0o120000 {
                if size > 4096 {
                    return Err("Invalid Java link target.".into());
                }
                let mut target = String::new();
                entry
                    .read_to_string(&mut target)
                    .map_err(|e| e.to_string())?;
                entries.links.push((path, target));
            } else {
                entries.copy_file(&path, &mut entry, mode, size)?;
            }
        }
    }
    finish_links(dest, entries.links, entries.total, cancelled)
}

struct ArchiveEntries<'a> {
    dest: &'a Path,
    root: Option<std::ffi::OsString>,
    links: Vec<(PathBuf, String)>,
    total: u64,
    count: usize,
    cancelled: &'a dyn Fn() -> bool,
}

impl ArchiveEntries<'_> {
    fn destination(&mut self, name: &Path, size: u64) -> Result<Option<PathBuf>, String> {
        if (self.cancelled)() {
            return Err("Aborted".into());
        }
        self.count += 1;
        if self.count > MAX_RUNTIME_ENTRIES {
            return Err("Too many entries in the Java archive.".into());
        }
        let name = name.strip_prefix(".").unwrap_or(name);
        let Some(std::path::Component::Normal(prefix)) = name.components().next() else {
            return Err("Invalid Java archive root.".into());
        };
        if self.root.get_or_insert_with(|| prefix.to_owned()) != prefix {
            return Err("Invalid Java archive root.".into());
        }
        let relative = name.strip_prefix(prefix).map_err(|e| e.to_string())?;
        if relative.as_os_str().is_empty() {
            return Ok(None);
        }
        self.total = self
            .total
            .checked_add(size)
            .ok_or("Java archive too large.")?;
        if self.total > 4 * 1024 * 1024 * 1024 {
            return Err("Java archive too large.".into());
        }
        let parts = relative
            .components()
            .map(|part| match part {
                std::path::Component::Normal(name) => {
                    name.to_str().ok_or("Invalid Java archive filename.")
                }
                _ => Err("Invalid Java archive path."),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let path = runtime_path(self.dest, &parts.join("/"))?;
        Ok(Some(path))
    }

    fn copy_file(
        &self,
        path: &Path,
        entry: &mut impl Read,
        mode: u32,
        size: u64,
    ) -> Result<(), String> {
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut output = fs::File::create_new(path).map_err(|e| e.to_string())?;
        let mut remaining = size;
        let mut buffer = [0u8; 65536];
        loop {
            if (self.cancelled)() {
                return Err("Aborted".into());
            }
            let count = entry.read(&mut buffer).map_err(|e| e.to_string())?;
            if count == 0 {
                break;
            }
            remaining = remaining
                .checked_sub(count as u64)
                .ok_or("Invalid Java archive entry size.")?;
            output
                .write_all(&buffer[..count])
                .map_err(|e| e.to_string())?;
        }
        if remaining != 0 {
            return Err("Incomplete Java archive entry.".into());
        }
        if mode & 0o111 != 0 {
            executable(path)?;
        }
        Ok(())
    }
}

#[cfg(windows)]
fn bundle(dest: &Path) -> Result<(), String> {
    if dest.join(JAVA_BIN).is_file() {
        Ok(())
    } else {
        Err("Missing bin/java.exe in Java archive.".into())
    }
}

#[cfg(unix)]
fn bundle(dest: &Path) -> Result<(), String> {
    if dest.join(JAVA_BIN).is_file() {
        return Ok(());
    }
    let mut paths = vec![dest.to_owned()];
    for entry in fs::read_dir(dest).map_err(|e| e.to_string())?.flatten() {
        paths.push(entry.path());
    }
    let home = paths
        .into_iter()
        .map(|path| path.join("Contents/Home"))
        .find(|path| path.join(JAVA_BIN).is_file())
        .ok_or("Failed to find Java binary path")?;
    for entry in fs::read_dir(home).map_err(|e| e.to_string())?.flatten() {
        let target = entry.path();
        let relative = target.strip_prefix(dest).map_err(|e| e.to_string())?;
        symlink(relative, dest.join(entry.file_name())).map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl Engine {
    pub fn settings_java_downloads(&self, request: JavaBuildRequest) -> Reply<Vec<JavaBuild>> {
        let provider = request.provider.as_str();
        if !known(provider) {
            return Err("Select a supported Java download provider.".into());
        }
        let major = request.major;
        if major == 0 || major > i32::MAX as u32 {
            return Err("Refresh the Java versions before choosing a download.".into());
        }
        let version_id = format!("java{major}");
        let index =
            document(&self.data.join("meta").join(provider).join("index.json")).unwrap_or_default();
        if !array(&index["versions"])
            .iter()
            .any(|entry| entry["version"] == version_id)
        {
            return Err("Refresh the Java versions before choosing a download.".into());
        }
        let list = if request.refresh {
            self.refresh_metadata_version(provider, &version_id)?
        } else {
            self.metadata_version(provider, &version_id, false)?
        };
        let mut releases: Vec<_> = runtimes(&list).collect();
        releases.sort_by(|a, b| {
            runtime_rank(platform(), text(&a["runtimeOS"]))
                .cmp(&runtime_rank(platform(), text(&b["runtimeOS"])))
                .then_with(|| compare_builds(b, a))
        });
        Ok(releases
            .into_iter()
            .map(|runtime| JavaBuild {
                id: id(runtime),
                name: text(&runtime["name"]).to_owned(),
                version: version(runtime),
                package_type: if cfg!(windows) {
                    format!(
                        "{} ({})",
                        text(&runtime["packageType"]),
                        text(&runtime["runtimeOS"])
                    )
                } else {
                    text(&runtime["packageType"]).to_owned()
                },
                released: text(&runtime["releaseTime"])
                    .split('T')
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
            })
            .collect())
    }

    fn reserve_java_download(&self) -> Result<JavaDownload, String> {
        let mut active = self.runtime.active.lock().unwrap();
        if self.stopping() {
            return Err("The launcher is closing.".into());
        }
        if active.is_some() || self.any_running() {
            return Err("Finish active Java operations and stop instances first".into());
        }
        let download = JavaDownload(Arc::new(Mutex::new(DownloadPhase::Active)));
        *active = Some(download.clone());
        Ok(download)
    }

    pub fn queue_java_download(
        &self,
        params: JavaDownloadRequest,
    ) -> Result<(JavaDownload, async_channel::Receiver<JavaDownloadResult>), String> {
        let staging = self.begin_staging()?;
        let download = self.reserve_java_download()?;
        let handle = download.clone();
        let engine = self.clone();
        let (sender, receiver) = async_channel::bounded(1);
        blocking::unblock(move || {
            let _staging = staging;
            #[cfg(test)]
            drop(engine.runtime.queue_pause.lock().unwrap());
            let result = engine.run_java_download(params, &download);
            let _ = sender.try_send(result);
        })
        .detach();
        Ok((handle, receiver))
    }

    fn run_java_download(
        &self,
        params: JavaDownloadRequest,
        download: &JavaDownload,
    ) -> JavaDownloadResult {
        let result = self.download_java(&params, download);
        let mut active = self.runtime.active.lock().unwrap();
        let mut state = download.0.lock().unwrap();
        let cancelled = *state == DownloadPhase::Cancelled;
        *state = DownloadPhase::Complete;
        active.take();
        if cancelled {
            Ok(None)
        } else {
            result.map(Some)
        }
    }

    fn download_java(
        &self,
        params: &JavaDownloadRequest,
        download: &JavaDownload,
    ) -> Reply<PathBuf> {
        #[cfg(feature = "qa-fixtures")]
        self.hold_qa_work()?;
        let cancelled = || self.stopping() || download.cancelled();
        if cancelled() {
            return Err("Aborted".into());
        }
        let provider = params.provider.as_str();
        let major = params.major;
        let requested = params.id.as_str();
        if !known(provider) || major == 0 || major > i32::MAX as u32 || requested.is_empty() {
            return Err("Select an available Java download.".into());
        }
        let list = self
            .metadata_version_cancellable(provider, &format!("java{major}"), true, &cancelled)
            .map_err(|_| "Refresh the Java downloads before installing.")?;
        let runtime = runtimes(&list)
            .find(|r| id(r) == requested)
            .ok_or("The selected Java download is no longer available.")?;
        let _guard = self.runtime.installation.lock().unwrap();
        {
            let _config_guard = self.library_mutation()?;
            if cancelled() || self.any_running() {
                return Err("Aborted".into());
            }
        }
        let stage = self.runtime_stage(runtime, None, &cancelled)?;
        self.prepare_runtime(runtime, &stage, &cancelled)?;
        self.publish_runtime(stage, &cancelled, Some(download), || {
            self.save_runtime_hash(text(&runtime["name"]), None, None)
        })
    }

    pub(super) fn automatic_runtime(
        &self,
        runtime: &Value,
        present: bool,
        cancelled: &dyn Fn() -> bool,
        check: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Reply<AutomaticRuntime> {
        let name = text(&runtime["name"]);
        let target = files::child(&self.java_dir()?, name)?;
        let hash = text(&runtime["checksum"]["hash"]);
        let previous = automatic_hash(&self.global()?, name);
        if present
            && (previous
                .as_ref()
                .is_none_or(|saved| saved.eq_ignore_ascii_case(hash))
                || !target.join(".sheep-installed").is_file()
                || target.join(".sheep-installed").is_symlink())
        {
            return Ok(AutomaticRuntime::Ready(target.join(JAVA_BIN)));
        }
        if !supported_download(runtime) {
            return Ok(AutomaticRuntime::DownloadFailed(
                "Could not determine Java download type!".into(),
            ));
        }
        let _staging = self.begin_staging()?;
        let before = if present {
            if super::directory_identity(&target).is_none() {
                return Err("The managed Java installation changed.".into());
            }
            Some(Arc::new(runtime_tree(&target, cancelled)?))
        } else {
            None
        };
        let install = || {
            let stage = self.runtime_stage(runtime, before.clone(), cancelled)?;
            if stage.target != target {
                return Err("The managed Java directory changed during installation.".into());
            }
            self.prepare_runtime(runtime, &stage, cancelled)?;
            check(&stage.staging.path().join("runtime").join(JAVA_BIN))?;
            self.publish_runtime(stage, cancelled, None, || {
                self.save_runtime_hash(name, previous.as_deref(), Some(hash))
            })
        };
        match install() {
            Ok(path) => Ok(AutomaticRuntime::Ready(path)),
            Err(error) => {
                let unchanged = self.java_dir()?.join(name) == target
                    && match before {
                        Some(before) => {
                            super::directory_identity(&target).is_some()
                                && runtime_tree(&target, cancelled).is_ok_and(|now| now == *before)
                        }
                        None => target
                            .symlink_metadata()
                            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
                    };
                if !unchanged {
                    return Err(error);
                }
                if cancelled() || self.stopping() {
                    return Err("Aborted".into());
                }
                Ok(AutomaticRuntime::DownloadFailed(error))
            }
        }
    }

    pub(super) fn save_runtime_hash(
        &self,
        name: &str,
        previous: Option<&str>,
        hash: Option<&str>,
    ) -> Result<(), String> {
        let mut global = self.global()?;
        let mut hashes = super::hashes::current(&global)
            .as_deref()
            .and_then(|raw| serde_json::from_str::<serde_json::Map<String, Value>>(raw).ok())
            .unwrap_or_default();
        match hash {
            Some(hash) => {
                if automatic_hash(&global, name).as_deref() != previous {
                    return Err("The automatic Java selection changed during installation.".into());
                }
                hashes.insert(name.into(), Value::String(hash.into()));
            }
            None if hashes.remove(name).is_none() => return Ok(()),
            None => {}
        }
        super::hashes::save(&mut global, hashes)?;
        crate::write_config(&self.data.join("sheeplauncher.cfg"), &global)
    }

    fn runtime_stage(
        &self,
        runtime: &Value,
        previous: Option<Arc<RuntimeTree>>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<RuntimeStage, String> {
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        let root = self.java_dir()?;
        let name = text(&runtime["name"]);
        let target = files::child(&root, name)?;
        if target.exists() && previous.is_none() {
            return Err("A Java installation with this name already exists.".into());
        }
        fs::create_dir_all(&root).map_err(|_| "Could not create the managed Java directory.")?;
        let root_id =
            super::directory_identity(&root).ok_or("The managed Java directory is unsafe.")?;
        let staging = tempfile::Builder::new()
            .prefix(".sheep-java-")
            .tempdir_in(&root)
            .map_err(|_| "Could not create a temporary Java download directory.")?;
        Ok(RuntimeStage {
            root,
            root_id,
            target,
            previous,
            staging,
        })
    }

    fn prepare_runtime(
        &self,
        runtime: &Value,
        stage: &RuntimeStage,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let file = stage.staging.path().join("download");
        let dest = stage.staging.path().join("runtime");
        fs::create_dir(&dest).map_err(|e| e.to_string())?;
        #[cfg(windows)]
        let dest = {
            super::directory_identity(&dest).ok_or("The Java staging directory is unsafe.")?;
            dest.canonicalize().map_err(|e| e.to_string())?
        };
        let hash = text(&runtime["checksum"]["hash"]);
        if !valid_checksum(hash) {
            return Err("Missing Java download checksum.".into());
        }
        let agent = self.http()?;
        let download = |url: &str, path: &Path, hash: &str| {
            files::download(&agent, url, path, hash, cancelled)
                .inspect_err(|reason| self.record_launch_failure(url, reason))
        };
        download(text(&runtime["url"]), &file, hash)?;
        match text(&runtime["downloadType"]) {
            "manifest" => manifest(&download, &file, &dest, cancelled)?,
            "archive" => archive(&file, &dest, cancelled)?,
            _ => return Err("The selected Java download has an unsupported format.".into()),
        }
        bundle(&dest)?;
        let binary = dest.join(JAVA_BIN);
        if !super::java::executable(&binary)
            || !binary
                .canonicalize()
                .is_ok_and(|path| path.starts_with(&dest))
        {
            return Err("The download did not provide a Java executable.".into());
        }
        fs::File::create_new(dest.join(".sheep-installed")).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn publish_runtime(
        &self,
        stage: RuntimeStage,
        cancelled: &dyn Fn() -> bool,
        download: Option<&JavaDownload>,
        persist: impl FnOnce() -> Result<(), String>,
    ) -> Result<PathBuf, String> {
        self.publish_runtime_with_exchange(
            stage,
            cancelled,
            download,
            persist,
            crate::platform_fs::exchange,
        )
    }

    fn publish_runtime_with_exchange(
        &self,
        stage: RuntimeStage,
        cancelled: &dyn Fn() -> bool,
        download: Option<&JavaDownload>,
        persist: impl FnOnce() -> Result<(), String>,
        exchange: impl Fn(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<PathBuf, String> {
        let _config_guard = self.library_mutation()?;
        #[cfg(windows)]
        let mut config_guard_slot = Some(_config_guard);
        let RuntimeStage {
            root,
            root_id,
            target,
            previous,
            staging,
        } = stage;
        let dest = staging.path().join("runtime");
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        if self.java_dir()? != root || super::directory_identity(&root) != Some(root_id) {
            return Err("The managed Java directory changed during installation.".into());
        }
        if let Some(before) = previous.as_deref() {
            if self.game_process_active()
                || super::directory_identity(&target).is_none()
                || target.join(".sheep-installed").is_symlink()
                || !target.join(".sheep-installed").is_file()
                || runtime_tree(&target, cancelled)? != *before
            {
                return Err(
                    "The managed Java installation is in use or changed during installation."
                        .into(),
                );
            }
        } else if target.symlink_metadata().is_ok() {
            return Err("A Java installation with this name already exists.".into());
        }
        let installed = runtime_tree(&dest, cancelled)?;
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        if let Some(download) = download {
            download.begin_publication()?;
        }
        if previous.is_some() {
            exchange(&dest, &target).map_err(|error| {
                let message = "Could not exchange managed Java installations.";
                if cfg!(windows) {
                    format!("{message} {error}")
                } else {
                    message.to_owned()
                }
            })?;
        } else {
            #[cfg(windows)]
            if download.is_none() {
                publish_windows_runtime(
                    || crate::platform_fs::rename_exclusive(&dest, &target),
                    |delay| {
                        drop(config_guard_slot.take());
                        std::thread::sleep(delay);
                        if cancelled() || self.stopping() {
                            return Err("Aborted".into());
                        }
                        config_guard_slot = Some(self.library_mutation()?);
                        if self.java_dir()? != root
                            || super::directory_identity(&root) != Some(root_id)
                            || target.try_exists().map_err(|e| e.to_string())?
                            || runtime_tree(&dest, cancelled)? != installed
                        {
                            return Err("The Java installation changed during publication.".into());
                        }
                        Ok(())
                    },
                )?;
            } else {
                rename_exclusive(&dest, &target)?;
            }
            #[cfg(not(windows))]
            rename_exclusive(&dest, &target)?;
        }
        let result = previous
            .as_deref()
            .map_or(Ok(()), |before| {
                if runtime_tree(&dest, &|| false)? != *before {
                    return Err("The managed Java installation changed during publication.".into());
                }
                Ok(())
            })
            .and_then(|()| {
                if cancelled() || self.stopping() {
                    return Err("Aborted".into());
                }
                if self.java_dir()? != root || super::directory_identity(&root) != Some(root_id) {
                    return Err("The managed Java directory changed during installation.".into());
                }
                persist()
            });
        if let Err(error) = result {
            let restore =
                if !runtime_tree(&target, &|| false).is_ok_and(|current| current == installed) {
                    Err("The published Java installation changed.".into())
                } else if previous.is_some() {
                    exchange(&dest, &target).map_err(|error| error.to_string())
                } else {
                    rename_exclusive(&target, &dest)
                };
            if let Err(reason) = restore {
                let backup = staging.keep();
                let message = format!(
                    "Could not restore the previous Java installation. Preserved files in {}.",
                    backup.display()
                );
                return Err(if cfg!(windows) {
                    format!("{message} {reason}")
                } else {
                    message
                });
            }
            return Err(error);
        }
        Ok(target.join(JAVA_BIN))
    }
}

#[cfg(test)]
fn staged_fixture(replace: bool) -> (tempfile::TempDir, Engine, RuntimeStage) {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("data"), home).unwrap();
    let target = engine.java_dir().unwrap().join("fixture");
    if replace {
        fs::create_dir_all(target.join("bin")).unwrap();
        fs::write(target.join(".sheep-installed"), b"").unwrap();
        fs::write(target.join("bin/java"), b"original").unwrap();
    }
    let stage = engine
        .runtime_stage(
            &json!({"name":"fixture"}),
            replace.then(|| Arc::new(runtime_tree(&target, &|| false).unwrap())),
            &|| false,
        )
        .unwrap();
    let dest = stage.staging.path().join("runtime");
    fs::create_dir_all(dest.join("bin")).unwrap();
    fs::write(dest.join("bin/java"), b"replacement").unwrap();
    fs::write(dest.join(".sheep-installed"), b"").unwrap();
    (temp, engine, stage)
}

#[cfg(test)]
mod windows_runtime_tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn failed_exchange_and_reverse_rollback_report_the_preserved_paths() {
        for reverse in [false, true] {
            let (_temp, engine, stage) = staged_fixture(true);
            let staging = stage.staging.path().to_owned();
            let target = stage.target.clone();
            let moves = std::cell::Cell::new(0);
            let fail_at = if reverse { 5 } else { 2 };
            let exchange = |source: &Path, target: &Path| {
                crate::platform_fs::exchange_with(source, target, |from, to| {
                    moves.set(moves.get() + 1);
                    if moves.get() >= fail_at {
                        return Err(std::io::ErrorKind::PermissionDenied.into());
                    }
                    crate::platform_fs::rename_exclusive(from, to)
                })
            };
            let error = engine
                .publish_runtime_with_exchange(
                    stage,
                    &|| false,
                    None,
                    || Err("Could not save settings.".into()),
                    exchange,
                )
                .unwrap_err();

            let hold = fs::read_dir(target.parent().unwrap())
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with(".sheep-exchange-")
                })
                .unwrap();
            assert!(error.contains(&hold.display().to_string()));
            assert!(!target.exists());
            if reverse {
                assert!(error.contains(&staging.display().to_string()));
                assert_eq!(
                    fs::read(staging.join("runtime/bin/java")).unwrap(),
                    b"original"
                );
                assert_eq!(fs::read(hold.join("bin/java")).unwrap(), b"replacement");
            } else {
                assert!(!staging.exists());
                assert_eq!(fs::read(hold.join("bin/java")).unwrap(), b"original");
            }
        }
    }

    #[test]
    fn windows_runtime_rechecks_before_retrying_a_locked_move() {
        let mut attempts = 0;
        publish_windows_runtime(
            || {
                attempts += 1;
                if attempts == 1 {
                    Err(std::io::Error::from_raw_os_error(5))
                } else {
                    Ok(())
                }
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(attempts, 2);
        for code in [32, 33] {
            let mut calls = 0;
            let error = publish_windows_runtime(
                || {
                    calls += 1;
                    Err(std::io::Error::from_raw_os_error(code))
                },
                |_| Err("Aborted".into()),
            )
            .unwrap_err();
            assert_eq!(error, "Aborted");
            assert_eq!(calls, 1);
        }
        assert!(
            publish_windows_runtime(
                || Err(std::io::Error::from_raw_os_error(183)),
                |_| panic!("must not retry an occupied destination"),
            )
            .is_err()
        );
    }

    #[test]
    fn windows_runtime_prefers_native_arm_and_allows_x64_fallback() {
        assert_eq!(runtime_rank("windows-arm64", "windows-arm64"), Some(0));
        assert_eq!(runtime_rank("windows-arm64", "windows-x64"), Some(1));
        assert_eq!(runtime_rank("windows-x64", "windows-arm64"), None);
        assert_eq!(runtime_rank("windows-x64", "windows-x86"), None);
        for major in [8, 17, 21, 25] {
            let mut list = serde_json::json!({"runtimes": [
                {"runtimeOS":"windows-x64","name":"fixture","version":{"major":major},"downloadType":"manifest"},
                {"runtimeOS":"windows-arm64","name":"fixture","version":{"major":major},"downloadType":"archive"}
            ]});
            let select = |list: &Value, host: &str| {
                automatic_build(list, "fixture", host).unwrap()["runtimeOS"].clone()
            };
            assert_eq!(select(&list, "windows-arm64"), "windows-arm64");
            assert_eq!(select(&list, "windows-x64"), "windows-x64");
            list["runtimes"][1]["downloadType"] = serde_json::json!("unsupported");
            assert_eq!(select(&list, "windows-arm64"), "windows-x64");
            list["runtimes"].as_array_mut().unwrap().pop();
            assert_eq!(select(&list, "windows-arm64"), "windows-x64");
        }
    }

    #[test]
    fn windows_runtime_zip_extracts_nested_java_executable() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("jdk.zip");
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        writer.add_directory("jdk/bin/", options).unwrap();
        writer.start_file("jdk/bin/java.exe", options).unwrap();
        writer.write_all(b"fixture").unwrap();
        writer.finish().unwrap();
        let dest = temp.path().join("runtime");
        fs::create_dir(&dest).unwrap();
        archive(&path, &dest, &|| false).unwrap();
        assert_eq!(fs::read(dest.join("bin/java.exe")).unwrap(), b"fixture");
        #[cfg(windows)]
        bundle(&dest).unwrap();
    }

    #[test]
    fn windows_runtime_links_copy_only_bounded_internal_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let alias = root.join("bin/alias.exe");
        fs::write(root.join("java.exe"), b"fixture").unwrap();
        let mut remaining = 7;
        copy_link(&root, &alias, "../java.exe", &mut remaining, &|| false).unwrap();
        assert_eq!(fs::read(&alias).unwrap(), b"fixture");
        assert_eq!(remaining, 0);
        for target in ["../../outside", "C:/absolute", "/absolute", "../java.exe"] {
            assert!(
                copy_link(
                    &root,
                    &root.join("bin/unsafe"),
                    target,
                    &mut remaining,
                    &|| false
                )
                .is_err()
            );
        }
        assert!(!root.join("bin/unsafe").exists());
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn checked_java_manifest_rejects_unverified_files_before_fetch_or_chmod() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let manifest_file = root.join("manifest.json");
        let dest = root.join("runtime");
        let binary = dest.join("bin/java");
        fs::create_dir_all(binary.parent().unwrap()).unwrap();
        fs::write(&binary, b"cached file").unwrap();
        let agent = ureq::Agent::new_with_defaults();
        let download = |url: &str, path: &Path, hash: &str| {
            files::download(&agent, url, path, hash, &|| false)
        };
        let spec = |hash: Value| {
            json!({"files":{"bin/java":{"type":"file","executable":true,
                "downloads":{"raw":{"url":"invalid","sha1":hash}}}}})
        };
        for hash in [
            json!(null),
            json!(""),
            json!("a".repeat(39)),
            json!("g".repeat(40)),
            json!("a".repeat(64)),
        ] {
            fs::write(&manifest_file, spec(hash).to_string()).unwrap();
            assert_eq!(
                manifest(&download, &manifest_file, &dest, &|| false).unwrap_err(),
                "Missing or invalid Java manifest file checksum."
            );
            assert!(!super::super::java::executable(&binary));
            assert_eq!(fs::read(&binary).unwrap(), b"cached file");
            assert_eq!(
                manifest(&download, &manifest_file, &dest, &|| true).unwrap_err(),
                "Aborted"
            );
        }
        use sha1::{Digest, Sha1};
        let hash = hex::encode(Sha1::digest(b"cached file"));
        fs::write(&manifest_file, spec(json!(hash)).to_string()).unwrap();
        manifest(&download, &manifest_file, &dest, &|| false).unwrap();
        assert!(super::super::java::executable(&binary));
        assert_eq!(fs::read(&binary).unwrap(), b"cached file");
    }

    #[test]
    fn manual_reinstall_forgets_only_its_own_automatic_hash() {
        let (_temp, engine, _stage) = staged_fixture(false);
        let original = "a".repeat(40);
        let sibling = "b".repeat(64);
        engine
            .save_runtime_hash("fixture", None, Some(&original))
            .unwrap();
        engine
            .save_runtime_hash("other", None, Some(&sibling))
            .unwrap();
        assert!(
            engine
                .save_runtime_hash("fixture", Some(&sibling), Some(&sibling))
                .is_err()
        );
        assert_eq!(
            automatic_hash(&engine.global().unwrap(), "fixture"),
            Some(original)
        );
        engine.save_runtime_hash("fixture", None, None).unwrap();
        let global = engine.global().unwrap();
        assert_eq!(automatic_hash(&global, "fixture"), None);
        assert_eq!(automatic_hash(&global, "other"), Some(sibling));
        engine.save_runtime_hash("other", None, None).unwrap();
        assert!(!engine.global().unwrap().contains_key("AutomaticJavaHashes"));
    }

    #[test]
    fn automatic_hashes_follow_each_managed_folder_across_selection_and_reopen() {
        let (_temp, engine, _stage) = staged_fixture(false);
        let config = engine.data.join("sheeplauncher.cfg");
        let first = "a".repeat(40);
        let second = "b".repeat(64);
        let hashes = json!({"fixture":first}).to_string();
        crate::write_config(
            &config,
            &crate::Config::from([("AutomaticJavaHashes".into(), hashes)]),
        )
        .unwrap();
        let switch = |engine: &Engine, folder: &str| {
            engine
                .settings_update(crate::Config::from([("JavaDir".into(), folder.into())]))
                .unwrap();
            automatic_hash(&engine.global().unwrap(), "fixture")
        };
        assert_eq!(switch(&engine, "manual"), None);
        engine.save_runtime_hash("fixture", None, None).unwrap();
        assert_eq!(switch(&engine, "java"), Some(first.clone()));
        assert_eq!(switch(&engine, "second"), None);
        engine
            .save_runtime_hash("fixture", None, Some(&second))
            .unwrap();
        let (reopened, _) = Engine::open(engine.data.clone(), engine.home.clone()).unwrap();
        assert_eq!(switch(&reopened, "manual"), None);
        assert_eq!(switch(&reopened, "java"), Some(first.clone()));
        assert_eq!(switch(&reopened, "second"), Some(second.clone()));
        let mut edited = reopened.global().unwrap();
        edited.insert("JavaDir".into(), "manual".into());
        crate::write_config(&config, &edited).unwrap();
        assert_eq!(automatic_hash(&reopened.global().unwrap(), "fixture"), None);
        reopened.save_runtime_hash("fixture", None, None).unwrap();
        assert_eq!(switch(&reopened, "java"), Some(first));
        reopened.save_runtime_hash("fixture", None, None).unwrap();
        assert_eq!(switch(&reopened, "second"), Some(second));
        reopened.save_runtime_hash("fixture", None, None).unwrap();
        assert!(
            !reopened
                .global()
                .unwrap()
                .contains_key("AutomaticJavaHashFolders")
        );
    }

    #[test]
    fn automatic_update_rejects_concurrent_edits_without_losing_user_files() {
        for change in ["added", "edited", "replaced", "link"] {
            let (_temp, engine, stage) = staged_fixture(true);
            let target = stage.target.clone();
            let binary = target.join("bin/java");
            let user = target.join("bin/user");
            match change {
                "added" => fs::write(&user, b"keep").unwrap(),
                "edited" => fs::write(&binary, b"modified").unwrap(),
                "replaced" => {
                    fs::write(&user, b"original").unwrap();
                    fs::rename(&user, &binary).unwrap();
                }
                _ => symlink(&binary, &user).unwrap(),
            }
            assert!(
                engine
                    .publish_runtime(stage, &|| false, None, || panic!())
                    .is_err()
            );
            let expected = if change == "edited" {
                b"modified"
            } else {
                b"original"
            };
            assert_eq!(fs::read(binary).unwrap(), expected);
            if change == "added" {
                assert_eq!(fs::read(user).unwrap(), b"keep");
            } else if change == "link" {
                assert!(user.is_symlink());
            }
        }
    }

    #[test]
    fn automatic_publication_rolls_back_on_settings_failure_or_cancellation() {
        for replace in [true, false] {
            let (_temp, engine, stage) = staged_fixture(replace);
            let target = stage.target.clone();
            let original = super::super::directory_identity(&target);
            let result = engine.publish_runtime(stage, &|| false, None, || {
                assert_eq!(fs::read(target.join("bin/java")).unwrap(), b"replacement");
                crate::write_config(&target, &Default::default())
            });
            assert!(result.is_err());
            assert_eq!(super::super::directory_identity(&target), original);
            if replace {
                assert_eq!(fs::read(target.join("bin/java")).unwrap(), b"original");
            } else {
                assert!(!target.exists());
            }
            let (_temp, engine, stage) = staged_fixture(replace);
            let target = stage.target.clone();
            let original = super::super::directory_identity(&target);
            assert!(
                engine
                    .publish_runtime(stage, &|| true, None, || panic!())
                    .is_err()
            );
            assert_eq!(super::super::directory_identity(&target), original);
        }
    }

    #[test]
    fn cancellation_after_exchange_restores_the_old_runtime_before_saving_settings() {
        let (_temp, engine, stage) = staged_fixture(true);
        let target = stage.target.clone();
        let original = super::super::directory_identity(&target);
        let cancelled = || fs::read(target.join("bin/java")).unwrap() == b"replacement";
        let result = engine.publish_runtime(stage, &cancelled, None, || panic!());
        assert_eq!(result.unwrap_err(), "Aborted");
        assert_eq!(super::super::directory_identity(&target), original);
        assert_eq!(fs::read(target.join("bin/java")).unwrap(), b"original");
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn automatic_publication_commits_only_after_rechecking_the_old_tree() {
        let (_temp, engine, stage) = staged_fixture(true);
        let target = stage.target.clone();
        let path = engine
            .publish_runtime(stage, &|| false, None, || Ok(()))
            .unwrap();
        assert_eq!(path, target.join("bin/java"));
        assert_eq!(fs::read(path).unwrap(), b"replacement");
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn java_catalog_orders_build_numbers_before_release_dates() {
        let older = json!({"version":{"major":17,"minor":0,"security":9,"build":2},"releaseTime":"2025-01-01"});
        let newer = json!({"version":{"major":17,"minor":0,"security":10,"build":1},"releaseTime":"2024-01-01"});
        assert!(compare_builds(&older, &newer).is_lt());
        let stable = json!({"version":{"major":17,"minor":0,"security":10,"build":0}});
        assert!(compare_builds(&stable, &newer).is_gt());
        assert_eq!(version(&newer), "17.0.10.1");
    }

    #[test]
    fn compressed_java_tar_extracts_bundle_and_rejects_escaping_links() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let path = root.join("fixture.tar.gz");
        let data = b"fake binary";
        let archive_bytes = |target: &str| {
            let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            let mut builder = tar::Builder::new(encoder);
            let mut header = tar::Header::new_gnu();
            header.set_size(0);
            header.set_entry_type(tar::EntryType::Directory);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, "fixture/Contents/Home/bin/", &[][..])
                .unwrap();
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, "fixture/Contents/Home/bin/java", &data[..])
                .unwrap();
            let mut link = tar::Header::new_gnu();
            link.set_entry_type(tar::EntryType::Symlink);
            link.set_size(0);
            link.set_mode(0o777);
            builder
                .append_link(&mut link, "fixture/Contents/Home/bin/alias", target)
                .unwrap();
            builder.into_inner().unwrap().finish().unwrap()
        };
        fs::write(&path, archive_bytes("java")).unwrap();
        let dest = root.join("valid");
        fs::create_dir(&dest).unwrap();
        archive(&path, &dest, &|| false).unwrap();
        bundle(&dest).unwrap();
        assert_eq!(fs::read(dest.join("bin/alias")).unwrap(), data);
        assert!(super::super::java::executable(&dest.join("bin/java")));
        let rejected = root.join("invalid");
        fs::create_dir(&rejected).unwrap();
        fs::write(&path, archive_bytes("../../../../outside")).unwrap();
        assert!(archive(&path, &rejected, &|| false).is_err());
        assert!(!rejected.join("Contents/Home/bin/alias").is_symlink());
        assert!(!root.join("outside").exists());
    }

    #[test]
    fn java_archive_publishes_bundle_links_only_inside_the_installation() {
        let temp = tempfile::tempdir().unwrap();
        let dest = temp.path().join("runtime");
        fs::create_dir(&dest).unwrap();
        let path = temp.path().join("fixture.zip");
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        writer
            .start_file(
                "fixture/Contents/Home/bin/java",
                zip::write::SimpleFileOptions::default().unix_permissions(0o755),
            )
            .unwrap();
        writer.write_all(b"fixture").unwrap();
        writer.finish().unwrap();
        archive(&path, &dest, &|| false).unwrap();
        bundle(&dest).unwrap();
        assert!(super::super::java::executable(&dest.join("bin/java")));
        assert_eq!(fs::read(dest.join("bin/java")).unwrap(), b"fixture");
        assert!(link(&dest, &dest.join("unsafe"), "../outside").is_err());
        assert!(!dest.join("unsafe").is_symlink());
        assert!(archive(&path, &dest, &|| true).is_err());
    }
}

use super::*;
use crate::{
    LaunchProgress, LaunchSubtask, ProgressStatus,
    metadata::{Profile, files},
    runtime::Java,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::atomic::AtomicUsize,
};

pub(super) fn asset_index_id(profile: &Profile) -> &str {
    profile.minecraft["assetIndex"]["id"]
        .as_str()
        .or_else(|| profile.minecraft["assets"].as_str())
        .unwrap_or("legacy")
}

fn asset_index_path(assets: &Path, id: &str) -> Result<PathBuf, String> {
    if !crate::safe_name(id) {
        return Err("Invalid asset index.".into());
    }
    files::child(assets, &format!("indexes/{id}.json"))
}

fn map_to_resources(index: &Value) -> bool {
    index["virtual"] != true && index["map_to_resources"] == true
}

fn asset_directory(
    engine: &Engine,
    game: &Path,
    id: &str,
    index: Option<&Value>,
) -> Result<PathBuf, String> {
    if index.is_some_and(map_to_resources) {
        engine.game_path(game, "resources")
    } else {
        files::child(&engine.data.join("assets"), &format!("virtual/{id}"))
    }
}

pub(super) struct Artifacts {
    pub libraries: Vec<PathBuf>,
    pub natives: Vec<PathBuf>,
    pub agents: Vec<String>,
    pub jar_mods: Vec<PathBuf>,
    pub assets: PathBuf,
    pub traits: BTreeSet<String>,
    pub main_jar: PathBuf,
    downloads: Vec<Artifact>,
}

struct Artifact {
    always_stale: bool,
    path: PathBuf,
    url: String,
    check: files::FileCheck,
}

pub(crate) fn arch(java: &Java) -> &str {
    match java.arch.as_str() {
        "amd64" | "x64" => "x86_64",
        "aarch64" => "arm64",
        "i386" | "i486" | "i586" | "i686" => "x86",
        "arm" | "armhf" => "arm32",
        other => other,
    }
}

fn system_name() -> &'static str {
    crate::platform::OperatingSystem::current().minecraft_name()
}

fn native_classifier<'a>(lib: &'a Value, java: &Java) -> Option<&'a str> {
    let natives = lib["natives"].as_object()?;
    native_for(natives, system_name(), arch(java))
}

fn windows_native_arch(classifier: &str) -> Option<&'static str> {
    match classifier.strip_prefix("natives-windows-")? {
        "x64" | "amd64" | "x86_64" | "64" => Some("x86_64"),
        "x86" | "i386" | "i486" | "i586" | "i686" | "32" => Some("x86"),
        "arm64" | "aarch64" => Some("arm64"),
        _ => None,
    }
}

fn native_for<'a>(
    natives: &'a serde_json::Map<String, Value>,
    system: &str,
    arch: &str,
) -> Option<&'a str> {
    let aliases: &[&str] = match (system, arch) {
        ("windows", "x86_64") => &["windows-x64", "windows-amd64", "windows-64"],
        ("windows", "x86") => &[
            "windows-32",
            "windows-i386",
            "windows-i486",
            "windows-i586",
            "windows-i686",
        ],
        ("windows", "arm64") => &["windows-aarch64"],
        _ => &[],
    };
    let classifier = natives
        .get(&format!("{system}-{arch}"))
        .or_else(|| aliases.iter().find_map(|key| natives.get(*key)))
        .or_else(|| {
            matches!(arch, "x86_64" | "x86")
                .then(|| natives.get(system))
                .flatten()
        })
        .and_then(Value::as_str)?;
    if system == "windows"
        && windows_native_arch(classifier).is_some_and(|required| required != arch)
    {
        return None;
    }
    Some(classifier)
}

fn active(lib: &Value, java: &Java) -> bool {
    active_for(lib, system_name(), arch(java))
}

fn active_for(lib: &Value, system: &str, arch: &str) -> bool {
    if let Some(natives) = lib["natives"].as_object().filter(|map| !map.is_empty())
        && native_for(natives, system, arch).is_none()
    {
        return false;
    }
    if system == "windows" {
        let classifier = text(&lib["name"])
            .split('@')
            .next()
            .unwrap_or_default()
            .split(':')
            .nth(3);
        let compatible = match classifier {
            Some("natives-windows") => arch == "x86_64",
            Some(value) => windows_native_arch(value).is_none_or(|required| required == arch),
            None => true,
        };
        if !compatible {
            return false;
        }
    }
    let rules = array(&lib["rules"]);
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        let os = &rule["os"];
        let os_name = text(&os["name"]);
        let os_arch = text(&os["arch"]);
        if system == "windows" && !os_arch.is_empty() {
            let required = match os_arch {
                "amd64" | "x64" => "x86_64",
                "i386" | "i486" | "i586" | "i686" => "x86",
                "aarch64" => "arm64",
                other => other,
            };
            if required != arch {
                continue;
            }
        }
        let generic_windows = os_name == "windows" && system == "windows";
        if !os_name.is_empty()
            && os_name != format!("{system}-{arch}")
            && !(os_name == "windows-x64" && system == "windows" && arch == "x86_64")
            && !generic_windows
            && !(os_name == system && matches!(arch, "x86" | "x86_64"))
        {
            continue;
        }
        match text(&rule["action"]) {
            "allow" => allowed = true,
            "disallow" => allowed = false,
            _ => continue,
        }
    }
    allowed
}

pub(crate) fn requires_windows_x64(profile: &Profile, arch: &str) -> bool {
    if arch == "x86_64" {
        return false;
    }
    let mut x64 = BTreeSet::new();
    let mut available = BTreeSet::new();
    for component in &profile.components {
        for lib in array(&component["libraries"])
            .iter()
            .chain(array(&component["+libraries"]))
        {
            let Ok(name) = coordinates(lib) else {
                continue;
            };
            if !matches!(name.group, "org.lwjgl" | "org.lwjgl.lwjgl")
                || !(native(lib) || name.classifier.starts_with("natives-windows"))
            {
                continue;
            }
            if active_for(lib, "windows", "x86_64") {
                x64.insert(name.artifact);
            }
            if active_for(lib, "windows", arch) {
                available.insert(name.artifact);
            }
        }
    }
    !x64.is_subset(&available)
}

struct Coordinates<'a> {
    group: &'a str,
    artifact: &'a str,
    version: &'a str,
    classifier: &'a str,
    extension: &'a str,
}

fn coordinates(lib: &Value) -> Result<Coordinates<'_>, String> {
    let name = text(&lib["name"]);
    let (name, extension) = name.split_once('@').unwrap_or((name, "jar"));
    let parts: Vec<_> = name.split(':').collect();
    if !(3..=4).contains(&parts.len())
        || !parts.iter().all(|p| crate::safe_name(p))
        || !crate::safe_name(extension)
    {
        return Err(format!("Invalid library name {name}."));
    }
    Ok(Coordinates {
        group: parts[0],
        artifact: parts[1],
        version: parts[2],
        classifier: parts.get(3).copied().unwrap_or_default(),
        extension,
    })
}

fn native(lib: &Value) -> bool {
    lib["natives"]
        .as_object()
        .is_some_and(|map| !map.is_empty())
}

fn library(
    lib: &Value,
    java: &Java,
    root: &Path,
    local_path: impl FnOnce(&str) -> Result<PathBuf, String>,
) -> Result<Option<Artifact>, String> {
    if !active(lib, java) {
        return Ok(None);
    }
    let Coordinates {
        group,
        artifact,
        version,
        classifier,
        extension,
    } = coordinates(lib)?;
    let classifier = if let Some(value) = native_classifier(lib, java) {
        value.replace("${arch}", if java.is_64bit() { "64" } else { "32" })
    } else {
        classifier.to_owned()
    };
    let suffix = if classifier.is_empty() {
        String::new()
    } else {
        format!("-{classifier}")
    };
    let filename = lib["MMC-filename"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{artifact}-{version}{suffix}.{extension}"));
    if !crate::safe_name(&filename) || !crate::metadata::uid_ok(group) {
        return Err(format!("Invalid library filename {filename}."));
    }
    let relative = format!(
        "{}/{artifact}/{version}/{filename}",
        group.replace('.', "/")
    );
    if lib["MMC-hint"] == "local" {
        return Ok(Some(Artifact {
            always_stale: false,
            path: local_path(&filename)?,
            url: String::new(),
            check: files::FileCheck::Exists,
        }));
    }
    let info = if native(lib) {
        &lib["downloads"]["classifiers"][&classifier]
    } else {
        &lib["downloads"]["artifact"]
    };
    if lib["downloads"].is_object() && info.is_null() {
        return Ok(None);
    }
    let url = info["url"]
        .as_str()
        .or_else(|| lib["MMC-absoluteUrl"].as_str())
        .or_else(|| lib["MMC-absulute_url"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let base = lib["url"]
                .as_str()
                .unwrap_or("https://libraries.minecraft.net/");
            format!("{}/{relative}", base.trim_end_matches('/'))
        });
    Ok(Some(Artifact {
        always_stale: lib["MMC-hint"] == "always-stale",
        path: files::child(root, &relative)?,
        url,
        check: files::FileCheck::remote(text(&info["sha1"]), info["size"].as_u64()),
    }))
}

impl Artifacts {
    fn add_jar_mod(&mut self, artifact: Artifact) {
        self.jar_mods.push(artifact.path.clone());
        if !artifact.url.is_empty() || artifact.path.is_symlink() || !artifact.path.is_dir() {
            self.downloads.push(artifact);
        }
    }

    pub(super) fn new(
        engine: &Engine,
        path: &Path,
        profile: &Profile,
        java: &Java,
        offline: bool,
    ) -> Result<Self, String> {
        let mut out = Self {
            libraries: Vec::new(),
            natives: Vec::new(),
            agents: Vec::new(),
            jar_mods: Vec::new(),
            assets: engine.data.join("assets"),
            traits: BTreeSet::new(),
            main_jar: PathBuf::new(),
            downloads: Vec::new(),
        };
        let root = engine.data.join("libraries");
        let local = |filename: &str| engine.linked_path(path, &format!("libraries/{filename}"));
        let jar_mod = |filename: &str| engine.linked_path(path, &format!("jarmods/{filename}"));
        let mut libraries = Vec::<&Value>::new();
        let mut loaded = BTreeMap::<_, (usize, &str)>::new();
        let mut main = None;
        for component in &profile.components {
            out.traits.extend(
                array(&component["+traits"])
                    .iter()
                    .chain(array(&component["traits"]))
                    .filter_map(Value::as_str)
                    .map(str::to_owned),
            );
            if let Some(jar) = component.get("mainJar") {
                main = Some(jar);
            }
            for lib in array(&component["libraries"])
                .iter()
                .chain(array(&component["+libraries"]))
            {
                if !active(lib, java) {
                    continue;
                }
                let name = coordinates(lib)?;
                let key = (name.group, name.artifact, name.classifier, native(lib));
                if let Some((index, current)) = loaded.get_mut(&key) {
                    if Profile::compare_versions(name.version, current).is_gt() {
                        libraries[*index] = lib;
                        *current = name.version;
                    }
                } else {
                    loaded.insert(key, (libraries.len(), name.version));
                    libraries.push(lib);
                }
            }
            for key in ["mavenFiles", "+agents", "jarMods"] {
                if offline && key == "mavenFiles" {
                    continue;
                }
                for lib in array(&component[key]) {
                    if matches!(key, "mavenFiles" | "+agents") && native(lib) {
                        continue;
                    }
                    let local_path = |filename: &str| {
                        if key == "jarMods" {
                            jar_mod(filename)
                        } else {
                            local(filename)
                        }
                    };
                    if let Some(artifact) = library(lib, java, &root, local_path)? {
                        if key == "+agents" {
                            let arg = text(&lib["argument"]);
                            let suffix = if arg.is_empty() {
                                String::new()
                            } else {
                                format!("={arg}")
                            };
                            out.agents.push(format!(
                                "-javaagent:{}{suffix}",
                                crate::runtime::java::argument_path(&artifact.path).display()
                            ));
                        } else if key == "jarMods" {
                            out.add_jar_mod(artifact);
                            continue;
                        }
                        out.downloads.push(artifact);
                    }
                }
            }
            if component.get("jarMods").is_some() {
                continue;
            }
            for lib in array(&component["+jarMods"]) {
                let path = jar_mod(text(&lib["name"]))?;
                out.add_jar_mod(Artifact {
                    always_stale: false,
                    path,
                    url: String::new(),
                    check: files::FileCheck::Exists,
                });
            }
        }
        for lib in libraries {
            if let Some(artifact) = library(lib, java, &root, local)? {
                if native(lib) {
                    out.natives.push(artifact.path.clone());
                } else {
                    out.libraries.push(artifact.path.clone());
                }
                out.downloads.push(artifact);
            }
        }
        let default = json!({"name":format!("com.mojang:minecraft:{}:client",text(&profile.minecraft["version"])),"downloads":{"artifact":profile.minecraft["downloads"]["client"]}});
        if let Some(main) = library(main.unwrap_or(&default), java, &root, local)? {
            out.main_jar = main.path.clone();
            out.downloads.push(main);
        }
        Ok(out)
    }

    fn legacy(
        &self,
        engine: &Engine,
        game: &Path,
        profile: &Profile,
    ) -> Result<(Vec<Artifact>, Vec<PathBuf>), String> {
        if !self.traits.contains("legacyFML")
            || !profile
                .components
                .iter()
                .any(|entry| entry["uid"] == "net.minecraftforge")
        {
            return Ok((Vec::new(), Vec::new()));
        }
        let version = text(&profile.minecraft["version"]);
        let config = engine.global()?;
        let base = config
            .get("LegacyFMLLibsURLOverride")
            .filter(|s| !s.is_empty())
            .map(String::as_str)
            .unwrap_or("https://files.prismlauncher.org/fmllibs/");
        let mut files = match version {
            "1.3.2" | "1.4" | "1.4.1" | "1.4.2" | "1.4.3" | "1.4.4" | "1.4.5" | "1.4.6"
            | "1.4.7" => vec![
                ("argo-2.25.jar", "bb672829fde76cb163004752b86b0484bd0a7f4b"),
                (
                    "guava-12.0.1.jar",
                    "b8e78b9af7bf45900e14c6f958486b6ca682195f",
                ),
                (
                    "asm-all-4.0.jar",
                    "98308890597acb64047f7e896638e0d98753ae82",
                ),
            ],
            "1.5" | "1.5.1" | "1.5.2" => vec![
                (
                    "argo-small-3.2.jar",
                    "58912ea2858d168c50781f956fa5b59f0f7c6b51",
                ),
                (
                    "guava-14.0-rc3.jar",
                    "931ae21fa8014c3ce686aaa621eae565fefb1a6a",
                ),
                (
                    "asm-all-4.1.jar",
                    "054986e962b88d8660ae4566475658469595ef58",
                ),
                (
                    "bcprov-jdk15on-148.jar",
                    "960dea7c9181ba0b17e8bab0c06a43f0a5f04e65",
                ),
                (
                    "scala-library.jar",
                    "458d046151ad179c85429ed7420ffb1eaf6ddf85",
                ),
            ],
            _ => return Ok((Vec::new(), Vec::new())),
        };
        match version {
            "1.3.2" => {}
            "1.5" => files.push((
                "deobfuscation_data_1.5.zip",
                "5f7c142d53776f16304c0bbe10542014abad6af8",
            )),
            "1.5.1" => files.push((
                "deobfuscation_data_1.5.1.zip",
                "22e221a0d89516c1f721d6cab056a7e37471d0a6",
            )),
            "1.5.2" => files.push((
                "deobfuscation_data_1.5.2.zip",
                "446e55cd986582c70fcf12cb27bc00114c5adfd9",
            )),
            _ => files.push((
                "bcprov-jdk15on-147.jar",
                "b6f5d9926b0afbde9f4dbe3db88c5247be7794bb",
            )),
        }
        let mut downloads = Vec::new();
        let mut destinations = Vec::new();
        for (name, hash) in files {
            let dest = engine.game_path(game, &format!("lib/{name}"))?;
            if dest.is_file() {
                continue;
            }
            destinations.push(dest);
            let path = files::child(&engine.data, &format!("mods/minecraftforge/libs/{name}"))?;
            downloads.push(Artifact {
                always_stale: false,
                path,
                url: format!("{}/{name}", base.trim_end_matches('/')),
                check: files::FileCheck::Digest(hash.to_owned()),
            });
        }
        Ok((downloads, destinations))
    }
}

fn copy_if_missing(source: &Path, target: &Path) -> Result<(), String> {
    if target.exists() {
        return Ok(());
    }
    let parent = target.parent().ok_or("Missing destination folder.")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut output = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let mut input = File::open(source).map_err(|e| e.to_string())?;
    std::io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
    match output.persist_noclobber(target) {
        Ok(_) => Ok(()),
        Err(error)
            if error.error.kind() == std::io::ErrorKind::AlreadyExists
                && target.is_file()
                && !target.is_symlink() =>
        {
            Ok(())
        }
        Err(error) => Err(error.error.to_string()),
    }
}

pub(super) fn display_url(input: &str) -> String {
    let Ok(mut url) = url::Url::parse(input) else {
        return String::new();
    };
    if !matches!(url.scheme(), "https" | "http") || url.host().is_none() {
        return String::new();
    }
    if url.set_username("").is_err() || url.set_password(None).is_err() {
        return String::new();
    }
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}

fn download_error_code(reason: &str) -> &str {
    if let Some(code) = reason
        .strip_prefix("HTTP ")
        .and_then(|s| s.split_once(' '))
        .map(|v| v.0)
    {
        code
    } else if reason.starts_with("timeout: ") || reason.contains("timed out") {
        "TimeoutError"
    } else {
        "UnknownNetworkError"
    }
}

impl Engine {
    pub(crate) fn record_launch_failure(&self, url: &str, reason: &str) {
        let Some(slot) = &self.launch_failure else {
            return;
        };
        let code = download_error_code(reason);
        if !code.bytes().all(|b| b.is_ascii_digit()) && code != "TimeoutError" {
            return;
        }
        let url = display_url(url);
        if url.is_empty() {
            return;
        }
        let file = url.rsplit('/').next().unwrap_or_default().to_owned();
        *slot.lock().unwrap() = Some(DownloadFailure {
            file,
            url,
            reason: if code == "TimeoutError" {
                "The request timed out.".into()
            } else {
                reason.to_owned()
            },
            error_code: code.to_owned(),
        });
    }

    pub(crate) fn take_launch_failure(&self) -> Option<DownloadFailure> {
        self.launch_failure.as_ref()?.lock().unwrap().take()
    }
}

impl Job {
    pub(super) fn censor_download_failure(&self, failure: &mut DownloadFailure) {
        for field in [&mut failure.url, &mut failure.reason, &mut failure.file] {
            *field = self.censor(field);
        }
    }
}

enum Progress<'a> {
    Launch(&'a mut Job),
    Download(&'a Download, &'a File, GameDirectory),
    Creation(&'a (dyn Fn() -> bool + Sync)),
}

impl Progress<'_> {
    fn check_owner(&self, path: &Path) -> Result<(), String> {
        match self {
            Self::Launch(job) => job.current_config().map(|_| ()),
            Self::Download(_, lock, game) => game
                .verify(lock, path, "The instance was removed while downloading.")
                .map(|_| ()),
            Self::Creation(_) => Ok(()),
        }
    }

    fn cancelled(&self) -> bool {
        match self {
            Self::Launch(job) => job.cancelled(),
            Self::Download(download, _, _) => download.cancel.load(Ordering::Acquire),
            Self::Creation(cancelled) => cancelled(),
        }
    }

    fn status(
        &self,
        label: &str,
        current: usize,
        total: usize,
        active: &BTreeMap<usize, LaunchSubtask>,
    ) {
        if let Self::Launch(job) = self {
            job.event(LaunchState::Progress(LaunchProgress {
                status: ProgressStatus {
                    message: job.censor(label),
                    details: String::new(),
                    current: i64::try_from(current).ok(),
                    total: i64::try_from(total).ok(),
                },
                subtasks: active.values().cloned().collect(),
            }));
        }
    }

    fn transfer(&mut self, engine: &Engine, label: &str, files: &[Artifact]) -> Result<(), String> {
        let agent = engine.http()?;
        let mut requests: Vec<_> = files.iter().collect();
        let global = engine.effective_global()?;
        let concurrent = setting(&global, "NumberOfConcurrentDownloads")
            .parse::<usize>()
            .unwrap_or(6)
            .clamp(1, 99);
        let retries = setting(&global, "NetworkRetryLimit")
            .parse::<usize>()
            .unwrap_or(2)
            .min(99);
        loop {
            if self.cancelled() {
                return Err("Aborted".into());
            }
            let mut failed = Vec::new();
            let mut details = Vec::new();
            let mut last = Instant::now();
            let mut count = 0;
            let mut active = BTreeMap::new();
            self.status(label, 0, requests.len(), &active);
            let next = AtomicUsize::new(0);
            let (sender, receiver) = mpsc::channel();
            let progress = &*self;
            enum Transfer {
                Bytes(u64, Option<u64>),
                Finished(Result<(), String>),
            }
            std::thread::scope(|scope| {
                for _ in 0..concurrent.min(requests.len()) {
                    let sender = sender.clone();
                    let agent = &agent;
                    let requests = &requests;
                    let next = &next;
                    scope.spawn(move || {
                        while !progress.cancelled() {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            let Some(file) = requests.get(index) else {
                                break;
                            };
                            let mut attempt = 0;
                            let result = loop {
                                let result = files::download_progress(
                                    agent,
                                    &file.url,
                                    &file.path,
                                    &file.check,
                                    file.always_stale,
                                    &|| progress.cancelled(),
                                    &|bytes, total| {
                                        let _ = sender.send((index, Transfer::Bytes(bytes, total)));
                                    },
                                );
                                if file.always_stale
                                    && result.is_err()
                                    && !progress.cancelled()
                                    && file.check.matches(&file.path)
                                    && file.path.metadata().is_ok_and(|m| m.len() > 0)
                                {
                                    break Ok(());
                                }
                                if progress.cancelled()
                                    || attempt == retries
                                    || file.url.is_empty()
                                    || !result.as_ref().is_err_and(|e| !e.starts_with("HTTP 404 "))
                                {
                                    break result;
                                }
                                attempt += 1;
                            };
                            if sender.send((index, Transfer::Finished(result))).is_err() {
                                break;
                            }
                        }
                    });
                }
                drop(sender);
                loop {
                    if progress.cancelled() {
                        agent.clone().shutdown();
                        break;
                    }
                    let (index, update) = match receiver.recv_timeout(Duration::from_millis(80)) {
                        Ok(update) => update,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if !active.is_empty() {
                                progress.status(label, count, requests.len(), &active);
                            }
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    let file = requests[index];
                    let clean = display_url(&file.url);
                    let name = clean.rsplit('/').next().unwrap_or_default();
                    let result = match update {
                        Transfer::Bytes(current, total) => {
                            let message = format!("Requesting {name}");
                            let message = match progress {
                                Self::Launch(job) => job.censor(&message),
                                _ => message,
                            };
                            active.insert(
                                index,
                                LaunchSubtask {
                                    id: format!("download-{index}"),
                                    status: ProgressStatus {
                                        message,
                                        details: String::new(),
                                        current: i64::try_from(current).ok(),
                                        total: total.and_then(|value| i64::try_from(value).ok()),
                                    },
                                },
                            );
                            None
                        }
                        Transfer::Finished(result) => {
                            active.remove(&index);
                            count += 1;
                            Some(result)
                        }
                    };
                    if last.elapsed() >= Duration::from_millis(80)
                        || count == requests.len()
                        || (result.is_some() && !active.is_empty())
                    {
                        progress.status(label, count, requests.len(), &active);
                        last = Instant::now();
                    }
                    if let Some(Err(reason)) = result {
                        failed.push(file);
                        let error_code = download_error_code(&reason).to_owned();
                        let reason = reason.replace(&file.url, &clean);
                        details.push(DownloadFailure {
                            file: name.to_owned(),
                            url: clean,
                            reason,
                            error_code,
                        });
                    }
                }
            });
            if self.cancelled() {
                return Err("Aborted".into());
            }
            if failed.is_empty() {
                return Ok(());
            }
            if failed.iter().any(|v| v.url.is_empty()) {
                return Err("Some artifacts marked as 'local' are missing their files.".into());
            }
            details.sort_by(|a, b| a.file.cmp(&b.file));
            if let Self::Launch(job) = self {
                for detail in &mut details {
                    job.censor_download_failure(detail);
                }
                if job.params.interactive_downloads {
                    job.prompt(PromptKind::Download, |prompt_id| {
                        LaunchState::DownloadFailure {
                            prompt_id,
                            failures: details,
                        }
                    })?;
                    requests = failed;
                    continue;
                }
                job.failures = details;
            }
            return Err("Minecraft could not download all required files.".into());
        }
    }

    fn prepare(
        &mut self,
        engine: &Engine,
        path: &Path,
        profile: &Profile,
        java: &Java,
        offline: bool,
    ) -> Result<Artifacts, String> {
        self.check_owner(path)?;
        let game = match self {
            Self::Launch(job) => job.game.path.clone(),
            Self::Download(_, _, game) => game.path.clone(),
            Self::Creation(_) => crate::game_root(path),
        };
        let mut artifacts = Artifacts::new(engine, path, profile, java, offline)?;
        if artifacts.main_jar.as_os_str().is_empty() {
            return Err("Could not resolve the components needed to download Minecraft.".into());
        }
        let index = &profile.minecraft["assetIndex"];
        let id = asset_index_id(profile);
        if !offline {
            match self {
                Self::Launch(job) => job.game.create()?,
                Self::Download(_, _, game) => game.create()?,
                Self::Creation(_) => {}
            }
            self.check_owner(path)?;
            if let Self::Download(download, _, _) = self {
                *download.message.lock().unwrap() = "Downloading Minecraft files (1 of 4)…".into();
            }
            for dir in ["mods", "resourcepacks", "saves", "server-resource-packs"] {
                fs::create_dir_all(engine.game_path(&game, dir)?).map_err(|e| e.to_string())?;
            }
            if let Self::Download(download, _, _) = self {
                *download.message.lock().unwrap() = "Downloading Minecraft files (2 of 4)…".into();
            }
            self.transfer(
                engine,
                "Downloading required library files...",
                &artifacts.downloads,
            )?;
            if let Self::Download(download, _, _) = self {
                *download.message.lock().unwrap() = "Downloading Minecraft files (3 of 4)…".into();
            }
            self.check_owner(path)?;
            let (downloads, destinations) = artifacts.legacy(engine, &game, profile)?;
            self.transfer(engine, "Downloading FML libraries…", &downloads)?;
            self.check_owner(path)?;
            for (file, target) in downloads.iter().zip(destinations) {
                if self.cancelled() {
                    return Err("Aborted".into());
                }
                self.check_owner(path)?;
                copy_if_missing(&file.path, &target)?;
            }
        } else {
            let mut missing = false;
            for file in &artifacts.downloads {
                if self.cancelled() {
                    return Err("Aborted".into());
                }
                if file.check.matches(&file.path) {
                    continue;
                }
                if let Self::Launch(job) = self {
                    if !missing {
                        job.log("ERROR", "Missing libraries:");
                    }
                    job.log("ERROR", &format!("  {}", file.path.display()));
                }
                missing = true;
            }
            if missing {
                if let Self::Launch(job) = self {
                    job.log("FATAL", "This instance cannot be launched because some libraries are missing or have not been downloaded yet. Please try again in online mode with a working Internet connection");
                }
                return Err("Required libraries are missing".into());
            }
        }
        if id.is_empty() {
            return Ok(artifacts);
        }
        let assets = engine.data.join("assets");
        let index_path = asset_index_path(&assets, id)?;
        let hash = text(&index["sha1"]);
        let size = index["size"].as_u64();
        if !offline {
            if let Self::Download(download, _, _) = self {
                *download.message.lock().unwrap() = "Downloading Minecraft files (4 of 4)…".into();
            }
            self.transfer(
                engine,
                "Updating assets index…",
                &[Artifact {
                    always_stale: false,
                    path: index_path.clone(),
                    url: index["url"].as_str().map(str::to_owned).unwrap_or_else(|| {
                        if id == "legacy" {
                            "https://piston-meta.mojang.com/mc/assets/legacy/c0fd82e8ce9fbc93119e40d96d5a4e62cfa3f729/legacy.json".to_owned()
                        } else {
                            format!("https://s3.amazonaws.com/Minecraft.Download/indexes/{id}.json")
                        }
                    }),
                    check: files::FileCheck::AssetIndex {
                        hash: hash.to_owned(),
                        size,
                    },
                }],
            )?;
        }
        let Some(objects) = files::asset_index(&index_path, (!offline).then_some((hash, size)))?
        else {
            artifacts.assets = asset_directory(engine, &game, id, None)?;
            if let Self::Launch(job) = self {
                job.log("ERROR", "Failed to reconstruct Minecraft assets.");
            }
            return Ok(artifacts);
        };
        let entries = objects["objects"]
            .as_object()
            .ok_or("Failed to read the assets index!")?;
        let global = engine.global()?;
        let base = global
            .get("ResourceURLOverride")
            .filter(|v| !v.is_empty())
            .map(String::as_str)
            .unwrap_or("https://resources.download.minecraft.net/");
        let mut requests = BTreeMap::new();
        for item in entries.values() {
            let hash = text(&item["hash"]);
            let name = format!("{}/{hash}", &hash[..2]);
            let path = files::child(&assets, &format!("objects/{name}"))?;
            let url = format!("{}/{name}", base.trim_end_matches('/'));
            requests.insert(
                hash,
                Artifact {
                    always_stale: false,
                    path,
                    url,
                    check: files::FileCheck::Digest(hash.to_owned()),
                },
            );
        }
        let requests: Vec<_> = requests.into_values().collect();
        if !offline {
            self.transfer(engine, "Downloading assets…", &requests)?;
        }
        self.check_owner(path)?;
        let game_resources = map_to_resources(&objects);
        artifacts.assets = asset_directory(engine, &game, id, Some(&objects))?;
        if objects["virtual"] == true || objects["map_to_resources"] == true {
            for (name, item) in entries {
                if self.cancelled() {
                    return Err("Aborted".into());
                }
                let hash = text(&item["hash"]);
                let source = assets.join("objects").join(&hash[..2]).join(hash);
                let target = files::child(&artifacts.assets, name)?;
                if source.is_file() && !target.exists() {
                    if game_resources {
                        self.check_owner(path)?;
                    }
                    copy_if_missing(&source, &target)?;
                }
            }
        }
        Ok(artifacts)
    }
}

impl Job {
    pub(super) fn pre_launch_java_args(
        &self,
        profile: &Profile,
        java: &Java,
    ) -> Result<Vec<String>, String> {
        let mut artifacts = Artifacts::new(
            &self.engine,
            &self.path,
            profile,
            java,
            self.account.network_offline,
        )?;
        let id = asset_index_id(profile);
        if !id.is_empty()
            && profile
                .components
                .iter()
                .flat_map(|part| array(&part["+jvmArgs"]))
                .filter_map(Value::as_str)
                .any(|arg| arg.contains("${game_assets}"))
        {
            let path = asset_index_path(&self.engine.data.join("assets"), id)?;
            let cached = files::asset_index(&path, None)?;
            artifacts.assets = asset_directory(&self.engine, &self.game, id, cached.as_ref())?;
        }
        Ok(self.java_args(profile, java, &artifacts))
    }

    pub(super) fn prepare_files(
        &mut self,
        profile: &Profile,
        java: &Java,
    ) -> Result<Artifacts, String> {
        let engine = self.engine.clone();
        let path = self.path.clone();
        let offline = self.account.network_offline;
        let mut progress = Progress::Launch(self);
        let result = progress.prepare(&engine, &path, profile, java, offline);
        progress.check_owner(&path)?;
        result
    }
}

impl Engine {
    pub(crate) fn prepare_created_instance(
        &self,
        path: &Path,
        mut notice: Option<String>,
        cancel: impl Fn() -> bool + Sync,
    ) -> Reply<Option<String>> {
        let cancelled = || self.stopping() || cancel();
        if cancelled() {
            return Err("Aborted".into());
        }
        if flag(
            &self.effective_global()?,
            "DownloadGameFilesDuringInstanceCreation",
        ) && self
            .download_profile(path, &mut Progress::Creation(&cancelled))
            .is_err()
        {
            let warning =
                "Some game files could not be downloaded. The launcher will retry at launch.";
            notice = Some(match notice.as_deref().unwrap_or_default().trim() {
                "" => warning.to_owned(),
                prior => format!("{prior}\n\n{warning}"),
            });
        }
        if cancelled() {
            return Err("Aborted".into());
        }
        Ok(notice)
    }

    fn download_profile(&self, path: &Path, progress: &mut Progress<'_>) -> Result<(), String> {
        let settings = self.effective_settings(path)?;
        let profile = self
            .profile_cancellable(path, false, &|| progress.cancelled())
            .map_err(|error| {
                if error.starts_with("Could not read the instance’s component profile.") {
                    "Could not reload the instance’s component profile.".to_owned()
                } else {
                    error
                }
            })?;
        let java = Java {
            path: PathBuf::new(),
            version: setting(&settings, "JavaVersion").to_owned(),
            arch: settings
                .get("JavaRealArchitecture")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| std::env::consts::ARCH.to_owned()),
            vendor: String::new(),
            runtime_home: None,
            warnings: String::new(),
        };
        progress.prepare(self, path, &profile, &java, false)?;
        Ok(())
    }

    fn download_version_files(&self, id: &str, download: &Download) -> Result<(), String> {
        let _worker = self.begin_staging()?;
        #[cfg(feature = "qa-fixtures")]
        self.hold_qa_work()?;
        if self.stopping() || download.cancel.load(Ordering::Acquire) {
            return Err("Aborted".into());
        }
        if !self
            .account_snapshot()?
            .accounts
            .iter()
            .any(|entry| entry.owns_minecraft && !entry.offline)
        {
            return Err(
                "Add a Microsoft account that owns Minecraft to download its files.".into(),
            );
        }
        let path = self.instance(id)?;
        let lock = self.lock_instance(id)?;
        let config = crate::read_config(&path.join("instance.cfg"))?;
        let game = GameDirectory::selected(&path, setting(&config, "uuid").to_owned())?;
        let mut progress = Progress::Download(download, &lock, game);
        progress.check_owner(&path)?;
        let result = self.download_profile(&path, &mut progress);
        progress.check_owner(&path)?;
        result
    }

    pub fn queue_version_download(
        &self,
        id: &str,
    ) -> Result<
        (
            VersionDownload,
            async_channel::Receiver<VersionDownloadResult>,
        ),
        String,
    > {
        let download = Arc::new(Download {
            cancel: AtomicBool::new(false),
            message: Mutex::new("Resolving components…".into()),
        });
        let id = id.to_owned();
        {
            let mut downloads = self.launches.downloads.lock().unwrap();
            if self.stopping() {
                return Err("The launcher is closing.".into());
            }
            if downloads.contains_key(&id) {
                return Err("Minecraft files are already downloading for this instance.".into());
            }
            downloads.insert(id.clone(), download.clone());
        }
        let handle = VersionDownload(download.clone());
        let (sender, receiver) = async_channel::bounded(1);
        let engine = self.clone();
        blocking::unblock(move || {
            #[cfg(test)]
            drop(engine.launches.queue_pause.lock().unwrap());
            let result = engine.download_version_files(&id, &download);
            engine.launches.downloads.lock().unwrap().remove(&id);
            let result = if download.cancel.load(Ordering::Acquire) {
                Ok(VersionDownloadOutcome::Cancelled)
            } else {
                result.map(|()| VersionDownloadOutcome::Complete)
            };
            let _ = sender.try_send(result);
        })
        .detach();
        Ok((handle, receiver))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_error_codes_distinguish_timeouts_from_http_and_file_errors() {
        for phase in [
            ureq::Timeout::PerRead,
            ureq::Timeout::PerWrite,
            ureq::Timeout::Connect,
            ureq::Timeout::Resolve,
        ] {
            let reason = ureq::Error::Timeout(phase).to_string();
            assert_eq!(download_error_code(&reason), "TimeoutError", "{reason}");
        }
        assert_eq!(
            download_error_code("io: Operation timed out (os error 60)"),
            "TimeoutError"
        );
        assert_eq!(download_error_code("HTTP 504 Gateway Timeout"), "504");
        assert_eq!(download_error_code("HTTP 408 Request Timeout"), "408");
        for reason in [
            "Invalid download URL: https://example.invalid/timeout.jar",
            "Missing required file timeout: per read.jar",
        ] {
            assert_eq!(download_error_code(reason), "UnknownNetworkError");
        }
    }

    fn java() -> Java {
        Java {
            path: PathBuf::from("/bin/false"),
            version: "17.0.1".into(),
            arch: "aarch64".into(),
            vendor: "fixture".into(),
            runtime_home: None,
            warnings: String::new(),
        }
    }

    #[test]
    fn changed_game_directory_and_uuid_reject_download_and_launch() {
        for change in ["replacement", "switch", "uuid"] {
            let (_temp, job, _) = super::super::tests::fixture();
            let download = Download {
                cancel: AtomicBool::new(false),
                message: Mutex::new(String::new()),
            };
            let progress = Progress::Download(
                &download,
                &job.lock,
                GameDirectory::selected(&job.path, String::new()).unwrap(),
            );
            progress.check_owner(&job.path).unwrap();
            job.current_config().unwrap();
            match change {
                "replacement" => {
                    fs::rename(&job.game, job.path.join("parked")).unwrap();
                    fs::create_dir(&job.game).unwrap();
                }
                "switch" => fs::create_dir(job.path.join("minecraft")).unwrap(),
                "uuid" => fs::write(
                    job.path.join("instance.cfg"),
                    "name=Seed\nInstanceType=OneSix\nuuid=11111111111141118111111111111111\n",
                )
                .unwrap(),
                _ => unreachable!(),
            }
            assert_eq!(
                progress.check_owner(&job.path).unwrap_err(),
                "The instance was removed while downloading."
            );
            assert_eq!(
                job.current_config().unwrap_err(),
                "The Minecraft instance changed during launch."
            );
        }
    }

    #[test]
    fn first_game_creation_binds_the_new_directory_and_rejects_unexpected_appearance() {
        let (_temp, mut job, _) = super::super::tests::fixture();
        fs::remove_dir(&job.game).unwrap();
        job.game = GameDirectory::selected(&job.path, String::new()).unwrap();
        job.current_config().unwrap();
        assert_eq!(job.game.path, job.path.join("minecraft"));
        job.game.create().unwrap();
        job.current_config().unwrap();
        fs::rename(&job.game, job.path.join("parked")).unwrap();
        fs::create_dir(&job.game).unwrap();
        assert!(job.current_config().is_err());

        fs::remove_dir(&job.game).unwrap();
        job.game = GameDirectory::selected(&job.path, String::new()).unwrap();
        fs::create_dir(&job.game).unwrap();
        assert!(job.current_config().is_err());
        assert!(job.game.create().is_err());
    }

    #[test]
    fn replaced_instance_rejects_download_and_launch_before_game_writes() {
        let (_temp, mut job, _) = super::super::tests::fixture();
        let mc = json!({"uid":"net.minecraft","version":"1.5.2","mainJar":{"name":"qa:client:1","MMC-hint":"local"}});
        let profile = Profile {
            components: vec![mc.clone()],
            minecraft: mc,
            majors: vec![8],
            java_name: String::new(),
        };
        let download = Download {
            cancel: AtomicBool::new(false),
            message: Mutex::new(String::new()),
        };
        let mut progress = Progress::Download(
            &download,
            &job.lock,
            GameDirectory::selected(&job.path, String::new()).unwrap(),
        );
        progress.check_owner(&job.path).unwrap();
        fs::rename(&job.path, job.path.with_file_name("Parked")).unwrap();
        fs::create_dir(&job.path).unwrap();
        fs::write(
            job.path.join("instance.cfg"),
            "name=Seed\nInstanceType=OneSix\n",
        )
        .unwrap();
        assert!(matches!(
            progress.prepare(&job.engine, &job.path, &profile, &java(), false),
            Err(message) if message == "The instance was removed while downloading."
        ));
        assert!(matches!(
            job.prepare_files(&profile, &java()),
            Err(message) if message == "The Minecraft instance changed during launch."
        ));
        assert!(!job.path.join("minecraft").exists());
        assert!(!job.path.join(".minecraft").exists());
    }

    #[test]
    fn forge_legacy_cache_preserves_existing_game_files() {
        let (_temp, job, _) = super::super::tests::fixture();
        let mc = json!({"uid":"net.minecraft","version":"1.5.2","mainJar":{"name":"qa:client:1","MMC-hint":"local"}});
        let mut profile = Profile {
            components: vec![mc.clone()],
            minecraft: mc,
            majors: vec![8],
            java_name: String::new(),
        };
        let forge = json!({"uid":"net.minecraftforge","version":"fixture","+traits":["legacyFML"]});
        profile.components.push(forge);
        let artifacts = Artifacts::new(&job.engine, &job.path, &profile, &java(), false).unwrap();
        let lib = job.game.join("lib/scala-library.jar");
        fs::create_dir_all(lib.parent().unwrap()).unwrap();
        fs::write(&lib, b"existing").unwrap();
        let (downloads, targets) = artifacts.legacy(&job.engine, &job.game, &profile).unwrap();
        assert_eq!(downloads.len(), 5);
        assert!(!targets.contains(&lib));
        assert!(downloads.iter().all(|file| {
            file.path
                .starts_with(job.engine.data.join("mods/minecraftforge/libs"))
        }));
        assert!(
            targets
                .iter()
                .all(|path| path.starts_with(job.game.join("lib")))
        );
        let file = &downloads[0].path;
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"fixture").unwrap();
        copy_if_missing(file, &targets[0]).unwrap();
        assert_eq!(fs::read(&targets[0]).unwrap(), b"fixture");
        copy_if_missing(file, &lib).unwrap();
        assert_eq!(fs::read(lib).unwrap(), b"existing");
        profile.components.pop();
        assert!(
            artifacts
                .legacy(&job.engine, &job.game, &profile)
                .unwrap()
                .0
                .is_empty()
        );
    }

    #[test]
    #[cfg(unix)]
    fn offline_launch_accepts_missing_or_malformed_assets_but_requires_libraries_and_safe_paths() {
        let (_temp, mut job, events) = super::super::tests::fixture();
        job.account.network_offline = true;
        let mc = json!({
            "uid":"net.minecraft","version":"1.5.2","assets":"legacy",
            "mainClass":"net.minecraft.client.Minecraft",
            "mainJar":{"name":"qa:client:1","MMC-hint":"local"},
            "minecraftArguments":"--assetsDir ${game_assets} --root ${assets_root}",
            "+jvmArgs":["-Dassets=${game_assets}"]
        });
        let profile = Profile {
            components: vec![mc.clone()],
            minecraft: mc,
            majors: vec![8],
            java_name: String::new(),
        };
        let assets = job.engine.data.join("assets");
        let index = assets.join("indexes/legacy.json");
        fs::create_dir_all(index.parent().unwrap()).unwrap();
        assert_eq!(
            job.prepare_files(&profile, &java()).err().as_deref(),
            Some("Required libraries are missing")
        );
        let expected = job.path.join("libraries/client-1.jar");
        for (level, text) in [
            (LogLevel::Error, "Missing libraries:".into()),
            (LogLevel::Error, format!("  {}", expected.display())),
            (
                LogLevel::Fatal,
                "This instance cannot be launched because some libraries are missing".into(),
            ),
        ] {
            let crate::Event::Launch(event) = events.try_recv().unwrap() else {
                panic!()
            };
            assert!(
                matches!(event.state, LaunchState::Log {level: actual, message} if actual == level && message.starts_with(&text))
            );
        }
        let file = job.path.join("libraries/client-1.jar");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"fixture").unwrap();
        for contents in [
            None,
            Some("{"),
            Some("{}"),
            Some(r#"{"objects":{"sound":{"hash":"invalid"}}}"#),
        ] {
            if let Some(contents) = contents {
                fs::write(&index, contents).unwrap();
            }
            let prepared = job.prepare_files(&profile, &java()).unwrap();
            let fallback = assets.join("virtual/legacy");
            assert_eq!(prepared.assets, fallback);
            let script = job.launch_script(&profile, &prepared).unwrap();
            assert!(script.contains(&format!(
                "param --assetsDir\nparam {}\nparam --root\nparam {}\n",
                fallback.display(),
                assets.display()
            )));
            let expected = format!("-Dassets={}", fallback.display());
            assert!(
                job.java_args(&profile, &java(), &prepared)
                    .contains(&expected)
            );
            assert!(
                job.pre_launch_java_args(&profile, &java())
                    .unwrap()
                    .contains(&expected)
            );
            assert!(!fallback.exists());
            let crate::Event::Launch(event) = events.try_recv().unwrap() else {
                panic!()
            };
            assert!(
                matches!(event.state, LaunchState::Log {level, message} if level==crate::LogLevel::Error && message=="Failed to reconstruct Minecraft assets.")
            );
        }
        fs::remove_file(&index).unwrap();
        std::os::unix::fs::symlink(&file, &index).unwrap();
        assert!(job.pre_launch_java_args(&profile, &java()).is_err());
        assert!(job.prepare_files(&profile, &java()).is_err());
        fs::remove_file(&index).unwrap();
        fs::write(
            &index,
            json!({"virtual":true, "objects":{"../outside":{"hash":"1".repeat(40)}}}).to_string(),
        )
        .unwrap();
        assert!(job.prepare_files(&profile, &java()).is_err());
    }

    #[test]
    fn cached_launch_ignores_download_only_maven_files_but_checks_the_classpath() {
        let (_temp, mut job, events) = super::super::tests::fixture();
        job.account.network_offline = true;
        let mc = json!({
            "uid":"net.minecraft", "version":"1.20.1",
            "mainJar":{"name":"qa:client:1","MMC-hint":"local"},
            "libraries":[{"name":"qa:required:1","MMC-hint":"local"}],
            "mavenFiles":[{"name":"qa:installer:1@zip","MMC-hint":"local"}]
        });
        let profile = Profile {
            components: vec![mc.clone()],
            minecraft: mc,
            majors: vec![17],
            java_name: String::new(),
        };
        let root = job.path.join("libraries");
        fs::create_dir_all(&root).unwrap();
        let online = Artifacts::new(&job.engine, &job.path, &profile, &java(), false).unwrap();
        assert!(
            online
                .downloads
                .iter()
                .any(|file| file.path == root.join("installer-1.zip"))
        );
        assert!(job.prepare_files(&profile, &java()).is_err());
        let messages: Vec<_> = std::iter::from_fn(|| events.try_recv().ok())
            .filter_map(|event| {
                if let crate::Event::Launch(event) = event
                    && let LaunchState::Log {
                        level: LogLevel::Error,
                        message,
                    } = event.state
                {
                    Some(message)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            messages,
            [
                "Missing libraries:".to_string(),
                format!("  {}", root.join("required-1.jar").display()),
                format!("  {}", root.join("client-1.jar").display()),
            ]
        );
        fs::write(root.join("client-1.jar"), b"client").unwrap();
        fs::write(root.join("required-1.jar"), b"library").unwrap();
        let ready = job.prepare_files(&profile, &java()).unwrap();
        assert_eq!(ready.libraries, [root.join("required-1.jar")]);
        assert!(!root.join("installer-1.zip").exists());
    }

    #[test]
    fn absent_asset_metadata_selects_legacy_even_with_an_unrelated_component_index() {
        let (_temp, job, _) = super::super::tests::fixture();
        let mc = json!({
            "uid":"net.minecraft", "version":"1.5.2", "mainClass":"net.minecraft.client.Minecraft",
            "mainJar":{"name":"qa:client:1","MMC-hint":"local"},
            "minecraftArguments":"--index ${assets_index_name} --assets ${game_assets}"
        });
        let profile = Profile {
            components: vec![
                mc.clone(),
                json!({
                    "uid":"addon", "assetIndex":{"id":"addon"},
                    "+jvmArgs":["-Dassets=${game_assets}"]
                }),
            ],
            minecraft: mc,
            majors: vec![8],
            java_name: String::new(),
        };
        assert_eq!(asset_index_id(&profile), "legacy");
        let assets = job.engine.data.join("assets");
        let path = assets.join("virtual/legacy");
        let args = job.pre_launch_java_args(&profile, &java()).unwrap();
        assert!(args.contains(&format!("-Dassets={}", path.display())));
        let mut prepared =
            Artifacts::new(&job.engine, &job.path, &profile, &java(), false).unwrap();
        prepared.assets =
            asset_directory(&job.engine, &job.game, asset_index_id(&profile), None).unwrap();
        let script = job.launch_script(&profile, &prepared).unwrap();
        assert!(script.contains(&format!(
            "param --index\nparam legacy\nparam --assets\nparam {}\n",
            path.display()
        )));
        assert!(!path.exists());
    }

    #[test]
    #[cfg(unix)]
    fn bounded_asset_indexes_allow_regular_links_and_reject_special_files() {
        use crate::metadata::MAX_METADATA;
        use std::io::Write;

        let temp = tempfile::tempdir().unwrap();
        let index = temp.path().join("index.json");
        let alias = temp.path().join("shared.json");
        let data = json!({"objects":{}, "map_to_resources":true});
        fs::write(&index, data.to_string()).unwrap();
        fs::hard_link(&index, &alias).unwrap();
        assert_eq!(
            files::asset_index(&alias, Some(("", None))).unwrap(),
            Some(data)
        );
        let mut file = fs::OpenOptions::new().append(true).open(&index).unwrap();
        let padding = vec![b' '; 1024 * 1024];
        for _ in 0..MAX_METADATA / padding.len() as u64 {
            file.write_all(&padding).unwrap();
        }
        drop(file);
        assert_eq!(files::asset_index(&alias, None).unwrap(), None);
        assert!(files::asset_index(&alias, Some(("", None))).is_err());
        fs::remove_file(&alias).unwrap();
        std::os::unix::fs::symlink(&index, &alias).unwrap();
        assert!(files::asset_index(&alias, None).is_err());
        fs::remove_file(&alias).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&alias)
                .status()
                .unwrap()
                .success()
        );
        assert!(files::asset_index(&alias, None).is_err());
    }

    #[test]
    #[cfg(unix)]
    fn pre_launch_arguments_select_cached_assets_and_follow_replaced_indexes() {
        let (_temp, job, _) = super::super::tests::fixture();
        let mc = json!({
            "uid":"net.minecraft","version":"1.7.2","assets":"old",
            "assetIndex":{"id":"custom"},
            "mainClass":"net.minecraft.client.main.Main",
            "mainJar":{"name":"qa:client:1","MMC-hint":"local"}
        });
        let mut profile = Profile {
            components: vec![
                mc.clone(),
                json!({
                    "uid":"extra","+jvmArgs":["-Dassets=${game_assets}", "-Dindex=${assets_index_name}"]
                }),
            ],
            minecraft: mc,
            majors: vec![8],
            java_name: String::new(),
        };
        let assets = job.engine.data.join("assets");
        let index = assets.join("indexes/custom.json");
        fs::create_dir_all(index.parent().unwrap()).unwrap();
        let virtual_dir = assets.join("virtual/custom");
        let resources = job.game.join("resources");
        for (flags, expected) in [
            (None, &virtual_dir),
            (
                Some(json!({"map_to_resources":true, "objects":{}})),
                &resources,
            ),
            (
                Some(json!({"virtual":true,"map_to_resources":true, "objects":{}})),
                &virtual_dir,
            ),
            (Some(json!({"objects":{}})), &virtual_dir),
        ] {
            if let Some(data) = flags {
                fs::write(&index, data.to_string()).unwrap();
            }
            let args = job.pre_launch_java_args(&profile, &java()).unwrap();
            assert!(args.contains(&format!("-Dassets={}", expected.display())));
            assert!(args.contains(&"-Dindex=custom".to_owned()));
            assert!(!resources.exists() && !virtual_dir.exists());
        }
        std::os::unix::fs::symlink(&job.path, assets.join("virtual")).unwrap();
        assert!(job.pre_launch_java_args(&profile, &java()).is_err());
        fs::remove_file(assets.join("virtual")).unwrap();
        profile.minecraft["assetIndex"]["id"] = json!("../invalid");
        assert!(job.pre_launch_java_args(&profile, &java()).is_err());
    }

    #[test]
    fn legacy_assets_reconstruct_without_overwriting_user_resources() {
        let (_temp, mut job, _) = super::super::tests::fixture();
        job.account.network_offline = true;
        job.settings.insert("LaunchMaximized".into(), "true".into());
        let mc = json!({"uid":"net.minecraft","version":"1.5.2","assets":"legacy","mainClass":"net.minecraft.client.Minecraft","mainJar":{"name":"qa:client:1","MMC-hint":"local"},"+traits":["legacyLaunch"],"+jvmArgs":["-Dassets=${game_assets}"],"minecraftArguments":"--assetIndex ${assets_index_name} --gameAssets ${game_assets}"});
        let profile = Profile {
            components: vec![mc.clone()],
            minecraft: mc,
            majors: vec![8],
            java_name: String::new(),
        };
        let assets = job.engine.data.join("assets");
        let hash = "0123456789abcdef0123456789abcdef01234567";
        let src = assets.join("objects/01").join(hash);
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::create_dir_all(assets.join("indexes")).unwrap();
        fs::write(src, b"original").unwrap();
        fs::write(assets.join("indexes/legacy.json"),json!({"map_to_resources":true,"objects":{"sounds/known":{"hash":hash,"size":8},"sounds/new":{"hash":hash,"size":8}}}).to_string()).unwrap();
        let file = job.path.join("libraries/client-1.jar");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"fixture").unwrap();
        let resources = job.game.join("resources");
        fs::create_dir_all(resources.join("sounds")).unwrap();
        fs::write(resources.join("sounds/known"), b"custom").unwrap();
        let args = job.pre_launch_java_args(&profile, &java()).unwrap();
        assert!(args.contains(&format!("-Dassets={}", resources.display())));
        assert!(!resources.join("sounds/new").exists());
        let artifacts = job.prepare_files(&profile, &java()).unwrap();
        assert_eq!(artifacts.assets, resources);
        assert_eq!(args, job.java_args(&profile, &java(), &artifacts));
        assert_eq!(fs::read(resources.join("sounds/known")).unwrap(), b"custom");
        assert_eq!(fs::read(resources.join("sounds/new")).unwrap(), b"original");
        let script = job.launch_script(&profile, &artifacts).unwrap();
        assert!(script.contains("windowParams maximized\n"));
        assert!(script.contains("param legacy\n"));
        assert!(script.contains(&format!("param {}\n", resources.display())));
        job.params.window_size = Some([802, 576]);
        let embedded = job.launch_script(&profile, &artifacts).unwrap();
        assert!(embedded.contains("windowParams 802x576\n"));
        assert!(!embedded.contains("windowParams maximized"));
    }

    #[test]
    #[cfg(unix)]
    fn linked_launch_files_must_match_the_same_location_in_the_source_instance() {
        let (_temp, job, _) = super::super::tests::fixture();
        let base = job.engine.data.join("instances/Source");
        for instance in [&base, &job.path] {
            for folder in ["libraries", "jarmods"] {
                fs::create_dir_all(instance.join(folder)).unwrap();
            }
        }
        fs::write(base.join("instance.cfg"), "InstanceType=OneSix\n").unwrap();
        let cfg = job.path.join("instance.cfg");
        let mut settings = crate::read_config(&cfg).unwrap();
        settings.insert("linkedInstances".into(), json!(["Source"]).to_string());
        crate::write_config(&cfg, &settings).unwrap();
        let files = [
            "libraries/client.jar",
            "libraries/app.jar",
            "libraries/hook.jar",
            "jarmods/addition.jar",
            "jarmods/old.jar",
        ];
        for name in files {
            fs::write(base.join(name), name).unwrap();
            std::os::unix::fs::symlink(base.join(name), job.path.join(name)).unwrap();
        }
        let local = |filename: &str| json!({"name":"qa:probe:1","MMC-hint":"local","MMC-filename":filename});
        let mc = json!({"uid":"net.minecraft","version":"1.5.2","mainJar":local("client.jar")});
        let patch = json!({"uid":"qa.patch","libraries":[local("app.jar")],"+agents":[local("hook.jar")],"jarMods":[local("addition.jar")]});
        let old = json!({"uid":"qa.legacy","+jarMods":[{"name":"old.jar"}]});
        let profile = Profile {
            components: vec![mc.clone(), patch, old],
            minecraft: mc,
            majors: vec![8],
            java_name: String::new(),
        };
        let prepare = |offline| Artifacts::new(&job.engine, &job.path, &profile, &java(), offline);
        for offline in [false, true] {
            let artifacts = prepare(offline).unwrap();
            assert_eq!(artifacts.main_jar, base.join("libraries/client.jar"));
            assert_eq!(artifacts.libraries, [base.join("libraries/app.jar")]);
            assert_eq!(
                artifacts.agents,
                [format!(
                    "-javaagent:{}",
                    base.join("libraries/hook.jar").display()
                )]
            );
            assert_eq!(
                artifacts.jar_mods,
                [
                    base.join("jarmods/addition.jar"),
                    base.join("jarmods/old.jar")
                ]
            );
            assert_eq!(artifacts.downloads.len(), files.len());
            assert!(artifacts.downloads.iter().all(|item| item.url.is_empty()
                && item.path.starts_with(&base)
                && !item.path.is_symlink()));
        }
        let unrelated = job.engine.data.join("other.jar");
        fs::write(&unrelated, b"unrelated").unwrap();
        for name in files {
            let link = job.path.join(name);
            fs::remove_file(&link).unwrap();
            for invalid in [base.join("instance.cfg"), unrelated.clone()] {
                std::os::unix::fs::symlink(invalid, &link).unwrap();
                assert!(prepare(true).is_err());
                fs::remove_file(&link).unwrap();
            }
            std::os::unix::fs::symlink(base.join(name), &link).unwrap();
            assert!(prepare(true).is_ok());
        }
        assert_eq!(fs::read(&unrelated).unwrap(), b"unrelated");
    }

    #[test]
    fn mixed_local_jar_mods_keep_regular_libraries_and_validate_only_file_artifacts() {
        let (_temp, job, _) = super::super::tests::fixture();
        let java = java();
        let folder = job.path.join("jarmods");
        fs::create_dir_all(folder.join("package")).unwrap();
        fs::write(folder.join("patch.class"), b"fixture").unwrap();
        let mc = json!({"uid":"net.minecraft","version":"1.5.2","mainJar":{"name":"qa:client:1","MMC-hint":"local"}});
        let patch = json!({"uid":"qa.patch","version":"1","libraries":[{"name":"qa:library:1"}],"jarMods":[{"name":"qa:folder:1","MMC-hint":"local","MMC-filename":"package"},{"name":"qa:class:1","MMC-hint":"local","MMC-filename":"patch.class"}],"+jarMods":[{"name":"ignored.zip"}]});
        let legacy = json!({"uid":"qa.legacy","version":"1","+jarMods":[{"name":"package"}]});
        let profile = Profile {
            components: vec![mc.clone(), patch, legacy],
            minecraft: mc,
            majors: vec![8],
            java_name: String::new(),
        };
        let artifacts = Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
        assert_eq!(
            artifacts.jar_mods,
            [
                folder.join("package"),
                folder.join("patch.class"),
                folder.join("package")
            ]
        );
        assert_eq!(artifacts.libraries.len(), 1);
        assert!(artifacts.libraries[0].ends_with("library-1.jar"));
        assert!(
            artifacts
                .downloads
                .iter()
                .any(|file| file.path == folder.join("patch.class"))
        );
        assert!(
            !artifacts
                .downloads
                .iter()
                .any(|file| file.path == folder.join("package"))
        );
    }

    #[test]
    fn windows_arm64_requires_native_coverage_for_every_lwjgl_module() {
        let mut profile = Profile {
            components: vec![json!({"libraries":[
                {"name":"org.lwjgl:lwjgl:3.2.2"},
                {"name":"org.lwjgl:lwjgl:3.2.2:natives-windows"},
                {"name":"org.lwjgl:lwjgl-glfw:3.2.2","natives":{"windows":"natives-windows"}}
            ]})],
            minecraft: json!({}),
            majors: vec![17],
            java_name: "fixture".into(),
        };
        assert!(requires_windows_x64(&profile, "arm64"));
        profile.components[0]["+libraries"] = json!([
            {"name":"org.lwjgl:lwjgl:3.2.2:natives-windows-arm64"}
        ]);
        assert!(requires_windows_x64(&profile, "arm64"));
        profile.components[0]["libraries"][2]["natives"]["windows-arm64"] =
            json!("natives-windows-arm64");
        assert!(!requires_windows_x64(&profile, "arm64"));
        profile.components[0]["+libraries"][0]["rules"] =
            json!([{"action":"allow","os":{"name":"linux"}}]);
        assert!(requires_windows_x64(&profile, "arm64"));
        profile.components.clear();
        assert!(!requires_windows_x64(&profile, "arm64"));
    }

    #[test]
    fn windows_x86_requires_coverage_for_each_native_module() {
        let mut profile = Profile {
            components: vec![json!({"libraries":[
                {"name":"org.lwjgl:lwjgl:3.3.3:natives-windows"},
                {"name":"org.lwjgl:lwjgl-glfw:3.3.3:natives-windows"},
                {"name":"org.lwjgl:lwjgl:3.3.3:natives-windows-x86"}
            ]})],
            minecraft: json!({}),
            majors: vec![17],
            java_name: "fixture".into(),
        };
        assert!(requires_windows_x64(&profile, "x86"));
        profile.components[0]["+libraries"] = json!([
            {"name":"org.lwjgl:lwjgl-glfw:3.3.3:natives-windows-32"}
        ]);
        assert!(!requires_windows_x64(&profile, "x86"));
        profile.components[0]["+libraries"][0]["rules"] =
            json!([{"action":"allow","os":{"name":"windows","arch":"amd64"}}]);
        assert!(requires_windows_x64(&profile, "x86"));
        profile.components[0] = json!({"libraries":[
            {"name":"org.lwjgl.lwjgl:lwjgl-platform:2.9.4","natives":{"windows":"natives-windows-${arch}"}}
        ]});
        assert!(!requires_windows_x64(&profile, "x86"));
        assert!(requires_windows_x64(&profile, "arm64"));
    }

    #[test]
    fn windows_native_maps_validate_architecture_before_selection() {
        for (suffix, arch) in [
            ("x64", "x86_64"),
            ("amd64", "x86_64"),
            ("x86_64", "x86_64"),
            ("64", "x86_64"),
            ("x86", "x86"),
            ("32", "x86"),
            ("i686", "x86"),
        ] {
            let lib = json!({"natives":{"windows":format!("natives-windows-{suffix}")}});
            for candidate in ["x86", "x86_64"] {
                assert_eq!(active_for(&lib, "windows", candidate), candidate == arch);
            }
        }
        let mixed = json!({"natives":{"windows":"natives-windows-x64",
            "windows-i386":"natives-windows-32","windows-aarch64":"natives-windows-arm64"}});
        for arch in ["x86", "x86_64", "arm64"] {
            assert!(active_for(&mixed, "windows", arch));
        }
        for alias in ["i486", "i586"] {
            let restricted =
                json!({"rules":[{"action":"allow","os":{"name":"windows","arch":alias}}]});
            assert!(active_for(&restricted, "windows", "x86"));
            assert!(!active_for(&restricted, "windows", "x86_64"));
        }
        let wrong = json!({"natives":{"windows-x64":"natives-windows-x86"}});
        assert!(!active_for(&wrong, "windows", "x86_64"));
        for value in ["natives-windows", "natives-windows-${arch}"] {
            let legacy =
                json!({"name":"org.lwjgl.lwjgl:lwjgl-platform:2.9.4","natives":{"windows":value}});
            assert!(active_for(&legacy, "windows", "x86"));
            assert!(active_for(&legacy, "windows", "x86_64"));
        }
    }

    #[test]
    fn windows_native_selection_handles_legacy_and_loader_classifiers() {
        let legacy =
            json!({"natives":{"windows":"natives-windows-${arch}","windows-arm64":"native-arm"}});
        let natives = legacy["natives"].as_object().unwrap();
        assert_eq!(native_for(natives, "windows", "arm64"), Some("native-arm"));
        assert_eq!(
            native_for(natives, "windows", "x86_64"),
            Some("natives-windows-${arch}")
        );
        let mut java = java();
        for (jvm, expected) in [
            ("amd64", "64"),
            ("x64", "64"),
            ("i386", "32"),
            ("i586", "32"),
        ] {
            java.arch = jvm.into();
            let classifier = native_for(natives, "windows", arch(&java)).unwrap();
            assert_eq!(
                classifier.replace("${arch}", if java.is_64bit() { "64" } else { "32" }),
                format!("natives-windows-{expected}")
            );
        }
        for (classifier, expected) in [
            ("natives-windows", "x86_64"),
            ("natives-windows-arm64", "arm64"),
            ("natives-windows-x86", "x86"),
        ] {
            let lib = json!({"name":format!("org.lwjgl:lwjgl:3.3.3:{classifier}"),"rules":[{"action":"allow","os":{"name":"windows"}}]});
            for arch in ["arm64", "x86_64", "x86"] {
                assert_eq!(active_for(&lib, "windows", arch), arch == expected);
            }
        }
        let mut mapped = legacy.clone();
        mapped["rules"] = json!([{"action":"allow","os":{"name":"windows"}}]);
        assert!(active_for(&mapped, "windows", "arm64"));
        mapped["rules"][0]["action"] = json!("disallow");
        mapped["rules"]
            .as_array_mut()
            .unwrap()
            .insert(0, json!({"action":"allow"}));
        assert!(!active_for(&mapped, "windows", "arm64"));
        let rule = json!({"rules":[{"action":"allow","os":{"name":"windows","arch":"aarch64"}}]});
        assert!(active_for(&rule, "windows", "arm64"));
        assert!(!active_for(&rule, "windows", "x86_64"));
    }

    #[test]
    fn native_selection_uses_the_host_os_and_selected_jvm_architecture() {
        let mut java = java();
        let lib = json!({"natives":{
            "windows-arm64":"win-arm", "osx-arm64":"mac-arm", "linux-arm64":"linux-arm",
            "windows":"win-x86", "osx":"mac-x86", "linux":"linux-x86"
        }});
        let os = if cfg!(windows) {
            "win"
        } else if cfg!(target_os = "macos") {
            "mac"
        } else {
            "linux"
        };
        assert_eq!(
            native_classifier(&lib, &java),
            Some(format!("{os}-arm").as_str())
        );
        java.arch = "amd64".into();
        assert_eq!(
            native_classifier(&lib, &java),
            Some(format!("{os}-x86").as_str())
        );
        assert_eq!(
            active(
                &json!({"rules":[{"action":"allow","os":{"name":"windows"}}]}),
                &java
            ),
            cfg!(windows)
        );
    }

    #[test]
    fn library_resolution_prefers_releases_and_separates_classifiers_and_natives() {
        let (_temp, job, _) = super::super::tests::fixture();
        let mc = json!({"uid":"net.minecraft","version":"1.21.1",
            "downloads":{"client":{"url":"https://example.invalid/client"}}});
        for reverse in [false, true] {
            let mut libraries = vec![
                json!({"name":"qa:lib:2.0-rc12"}),
                json!({"name":"qa:lib:2.0"}),
                json!({"name":"qa:lib:2.0:extra@zip"}),
                json!({"name":"qa:lib:2.0-rc12:extra"}),
                json!({"name":"qa:lib:1.0","natives":{"osx-arm64":"native","linux-arm64":"native","windows-arm64":"native","windows":"other"}}),
                json!({"name":"qa:lib:1.1","natives":{"osx-arm64":"native","linux-arm64":"native","windows-arm64":"native"}}),
                json!({"name":"qa:lib:1.9","natives":{"osx":"legacy","linux":"legacy","windows":"legacy"}}),
                json!({"name":"qa:lib:2.0","natives":{"other":"other"}}),
            ];
            if reverse {
                libraries.reverse();
            }
            libraries.extend([
                json!({"name":"qa:equal:1.0+1"}),
                json!({"name":"qa:equal:1.0+999"}),
            ]);
            let unused = json!({"name":"qa:unused:2","natives":{
                "linux-arm64":"a","osx-arm64":"a","windows-arm64":"a","linux":"b","osx":"b","windows":"b"}});
            let patch = json!({
                "libraries":libraries,
                "mavenFiles":[unused],
                "+agents":[unused],
                "mods":[{"name":"qa:unused:3"}]
            });
            let profile = Profile {
                components: vec![mc.clone(), patch],
                minecraft: mc.clone(),
                majors: vec![17],
                java_name: String::new(),
            };
            let result = Artifacts::new(&job.engine, &job.path, &profile, &java(), false).unwrap();
            assert!(result.agents.is_empty());
            assert_eq!(result.natives.len(), 1);
            assert!(result.natives[0].ends_with("lib-1.1-native.jar"));

            assert_eq!(result.libraries.len(), 3);
            for file in ["lib-2.0.jar", "lib-2.0-extra.zip", "equal-1.0+1.jar"] {
                assert!(result.libraries.iter().any(|path| path.ends_with(file)));
            }
            assert_eq!(result.downloads.len(), 5);
            let mut intel = java();
            intel.arch = "amd64".into();
            let result = Artifacts::new(&job.engine, &job.path, &profile, &intel, false).unwrap();
            assert!(result.agents.is_empty());
            assert_eq!(result.natives.len(), 1);
            assert!(result.natives[0].ends_with("lib-1.9-legacy.jar"));
            assert_eq!(result.downloads.len(), 5);
        }
    }

    #[test]
    fn modern_loader_uses_selected_architecture_and_keeps_nonclass_path_files_separate() {
        let (_temp, job, _) = super::super::tests::fixture();
        let mut java = java();
        let mc = json!({"uid":"net.minecraft","version":"1.21.1","downloads":{"client":{"url":"https://example.invalid/client","sha1":"1".repeat(40)}},"libraries":[{"name":"org.example:common:1.0.0"},{"name":"org.example:native:1.0.0","natives":{"osx-arm64":"natives-macos-arm64","osx":"natives-macos"},"downloads":{"classifiers":{"natives-macos-arm64":{"url":"https://example.invalid/arm"},"natives-macos":{"url":"https://example.invalid/x64"}}}}]});
        let loader = json!({"uid":"net.neoforged","version":"fixture","mainClass":"fixture.Main","+libraries":[{"name":"org.example:common:2.0.0"},{"name":"org.example:common:2.0.0:extra"}],"mavenFiles":[{"name":"org.example:data:2@zip"}],"+agents":[{"name":"org.example:agent:3","argument":"fixture"}]});
        let profile = Profile {
            components: vec![mc.clone(), loader],
            minecraft: mc,
            majors: vec![17],
            java_name: String::new(),
        };
        let artifacts = Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
        assert_eq!(artifacts.libraries.len(), 2);
        assert!(artifacts.libraries[0].ends_with("common-2.0.0.jar"));
        assert!(artifacts.libraries[1].ends_with("common-2.0.0-extra.jar"));
        assert!(artifacts.main_jar.ends_with("minecraft-1.21.1-client.jar"));
        assert!(
            artifacts
                .downloads
                .iter()
                .any(|file| file.path.ends_with("data-2.zip"))
        );
        assert!(artifacts.agents[0].ends_with("agent-3.jar=fixture"));
        if cfg!(target_os = "macos") {
            assert!(artifacts.natives[0].ends_with("native-1.0.0-natives-macos-arm64.jar"));
            java.arch = "amd64".into();
            let artifacts = Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
            assert!(artifacts.natives[0].ends_with("native-1.0.0-natives-macos.jar"));
        }
    }
}

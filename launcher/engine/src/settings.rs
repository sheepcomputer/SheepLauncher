use crate::{
    Config, Engine, Reply, read_config,
    storage::{ROOT_ERROR, ensure_instance_roots},
    write_config,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use url::Url;

mod instance;
pub(crate) use instance::canonical_account;
pub use instance::{InstanceCapabilities, InstanceSettings, ProfileChoice, SettingsValues};

const SECRET: &[&str] = &["ProxyPass", "FlameKeyOverride", "ModrinthToken"];
const MASK: &str = "••••••••";
const RANGES: &[(&str, i32, i32)] = &[
    ("NumberOfConcurrentTasks", 1, 99),
    ("NumberOfConcurrentDownloads", 1, 99),
    ("NetworkRetryLimit", 0, 99),
    ("RequestTimeout", 0, 99),
    ("ConsoleMaxLines", 10000, 1000000),
    ("MinecraftWinWidth", 1, 65536),
    ("MinecraftWinHeight", 1, 65536),
    ("MinMemAlloc", 8, 1048576),
    ("MaxMemAlloc", 8, 1048576),
    ("ProxyPort", 0, 65535),
    ("JProfilerPort", 1, 65535),
    ("ActiveInstanceFPS", 0, 1000),
    ("InactiveInstanceFPS", 1, 1000),
    ("HiddenInstanceFPS", 1, 1000),
];

const GLOBAL: &[(&str, &str)] = &[
    ("NumberOfConcurrentTasks", "10"),
    ("NumberOfConcurrentDownloads", "6"),
    ("NetworkRetryLimit", "2"),
    ("RequestTimeout", "15"),
    ("InstanceDir", "instances"),
    ("AdditionalInstanceDirs", "[]"),
    ("CentralModsDir", "mods"),
    ("IconsDir", "icons"),
    ("DownloadsDir", ""),
    ("SkinsDir", "skins"),
    ("JavaDir", "java"),
    ("TemplateDir", "instance-template"),
    ("DownloadsDirWatchRecursive", "false"),
    ("MoveModsFromDownloadsDir", "false"),
    ("InstSortMode", "Name"),
    ("InstRenamingMode", "AskEverytime"),
    ("EditInstanceOnDoubleClick", "false"),
    ("ModMetadataDisabled", "false"),
    ("ModDependenciesDisabled", "false"),
    ("ShowModIncompat", "false"),
    ("SkipModpackUpdatePrompt", "false"),
    ("DownloadGameFilesDuringInstanceCreation", "true"),
    ("ModUpdateReleaseTypes", "[]"),
    ("UseSystemLocale", "false"),
    ("ConsoleMaxLines", "100000"),
    ("ConsoleOverflowStop", "true"),
    ("ShowConsole", "false"),
    ("AutoCloseConsole", "false"),
    ("ShowConsoleOnError", "true"),
    ("LogPrePostOutput", "true"),
    ("LaunchMaximized", "false"),
    ("MinecraftWinWidth", "854"),
    ("MinecraftWinHeight", "480"),
    ("ResourceManagement", "true"),
    ("ActiveInstanceFPS", "0"),
    ("InactiveInstanceFPS", "30"),
    ("HiddenInstanceFPS", "5"),
    ("MuteBackgroundInstances", "true"),
    ("CloseAfterLaunch", "false"),
    ("QuitAfterGameStop", "false"),
    ("OnlineFixes", "false"),
    ("UseNativeGLFW", "false"),
    ("UseNativeOpenAL", "false"),
    ("UseNativeSDL", "false"),
    ("CustomGLFWPath", ""),
    ("CustomOpenALPath", ""),
    ("CustomSDLPath", ""),
    ("PreLoadCommand", ""),
    ("PreLaunchCommand", ""),
    ("WrapperCommand", ""),
    ("PostExitCommand", ""),
    ("Env", "{}"),
    ("IgnoreJavaCompatibility", "false"),
    ("IgnoreJavaWizard", "false"),
    ("AutomaticJavaSwitch", "true"),
    ("AutomaticJavaDownload", "true"),
    ("AutomaticJavaUpdate", "true"),
    ("LowMemWarning", "true"),
    ("MinMemAlloc", "512"),
    ("MaxMemAlloc", "4096"),
    ("JvmArgs", ""),
    ("PinnedJavaPaths", "{}"),
    ("PastebinCustomAPIBase", ""),
    ("FallbackMRBlockedMods", "true"),
    ("MetaURLOverride", ""),
    ("ResourceURLOverride", ""),
    ("LegacyFMLLibsURLOverride", ""),
    ("UserAgentOverride", ""),
    ("MSAClientIDOverride", ""),
    ("FlameKeyOverride", ""),
    ("ModrinthToken", ""),
    ("TechnicClientID", ""),
    ("JsonEditor", ""),
    ("JProfilerPath", ""),
    ("JProfilerPort", "42042"),
    ("JVisualVMPath", ""),
    ("WorldTools", "{}"),
    ("ProxyType", "None"),
    ("ProxyAddr", "127.0.0.1"),
    ("ProxyPort", "8080"),
    ("ProxyUser", ""),
    ("ProxyPass", ""),
];

pub(crate) fn flag(config: &Config, key: &str) -> bool {
    config
        .get(key)
        .is_some_and(|value| value.eq_ignore_ascii_case("true") || value == "1")
}

pub(crate) fn automatic_java_defaults(raw: &Config) -> [(&'static str, bool); 3] {
    let automatic = raw.get("JavaPath").is_none_or(String::is_empty);
    let download = if raw.contains_key("AutomaticJavaDownload") {
        flag(raw, "AutomaticJavaDownload")
    } else {
        automatic
    };
    [
        ("AutomaticJavaSwitch", automatic),
        ("AutomaticJavaDownload", automatic),
        ("AutomaticJavaUpdate", download),
    ]
}

pub(crate) fn number(config: &Config, key: &str) -> u64 {
    config
        .get(key)
        .and_then(|v| v.parse().ok())
        .unwrap_or_default()
}

pub(crate) fn system_memory() -> u64 {
    #[cfg(target_os = "macos")]
    let bytes = {
        let mut size = std::mem::size_of::<u64>();
        let mut value = 0_u64;
        let result = unsafe {
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                (&mut value as *mut u64).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if result == 0 { value } else { 0 }
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let bytes = {
        let pages = unsafe { libc::sysconf(libc::_SC_PHYS_PAGES) };
        let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        pages.max(0) as u64 * size.max(0) as u64
    };
    #[cfg(windows)]
    let bytes = {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // The structure includes its size for the system call.
        if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
            status.ullTotalPhys
        } else {
            0
        }
    };
    bytes / 1_048_576
}

fn executable(path: &Path) -> bool {
    crate::platform_fs::executable(path)
}

pub(crate) fn jvm_args(text: &str) -> Result<String, String> {
    let args = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
    crate::runtime::java::validate_args(&args)?;
    Ok(args)
}

fn server_url(text: &str) -> Option<Url> {
    let (scheme, rest) = text.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || authority.is_empty()
        || authority.contains('\\')
        || authority.chars().any(char::is_whitespace)
        || authority.matches('@').count() > 1
    {
        return None;
    }
    let url = Url::parse(text).ok()?;
    if let Some(domain) = url.domain() {
        let domain = domain.strip_suffix('.').unwrap_or(domain);
        if domain.split('.').any(|part| {
            part.is_empty() || part.len() > 63 || part.starts_with('-') || part.ends_with('-')
        }) {
            return None;
        }
    }
    url.has_host().then_some(url)
}

fn reset_retired_paste(config: &mut Config) {
    if config
        .get("PastebinType")
        .is_some_and(|value| value.trim().parse::<i32>() != Ok(3))
    {
        config.remove("PastebinType");
        config.remove("PastebinCustomAPIBase");
    }
}

pub(super) fn repair_services(config: &mut Config) {
    reset_retired_paste(config);
    for key in [
        "MetaURLOverride",
        "ResourceURLOverride",
        "LegacyFMLLibsURLOverride",
    ] {
        if config
            .get(key)
            .is_some_and(|value| !value.is_empty() && server_url(value).is_none())
        {
            config.remove(key);
        }
    }
}

fn normalize_url(key: &str, text: &str) -> Result<String, String> {
    let error = || format!("Enter an HTTP or HTTPS URL for {key}.");
    let mut url = server_url(text).ok_or_else(error)?;
    if !url.path().ends_with('/') {
        url.set_path(&format!("{}/", url.path()));
    }
    if url.scheme() == "http"
        && !matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
    {
        let explicit_http_port = text.split_once("://").is_some_and(|(_, rest)| {
            rest.split(['/', '?', '#'])
                .next()
                .is_some_and(|host| host.ends_with(":80"))
        });
        url.set_scheme("https").map_err(|_| error())?;
        if explicit_http_port {
            url.set_port(Some(80)).map_err(|_| error())?;
        }
    }
    Ok(url.to_string())
}

fn environment_text(value: &str) -> String {
    let Ok(Value::Object(mut variables)) = serde_json::from_str::<Value>(value) else {
        return value.to_owned();
    };
    if variables.values().all(Value::is_string) {
        return value.to_owned();
    }
    for variable in variables.values_mut() {
        *variable = match variable {
            Value::String(_) => continue,
            Value::Bool(_) | Value::Number(_) => Value::String(variable.to_string()),
            _ => Value::String(String::new()),
        };
    }
    Value::Object(variables).to_string()
}

pub(crate) fn save_settings(
    path: &Path,
    original: &Config,
    updated: &Config,
) -> Result<(), String> {
    if read_config(path)? != *original {
        return Err("Settings changed on disk. Reopen the settings and try again.".into());
    }
    if updated != original {
        write_config(path, updated)?;
    }
    Ok(())
}

fn validate_global(key: &str, text: &str) -> Result<String, String> {
    let default = GLOBAL
        .iter()
        .find(|(field, _)| *field == key)
        .ok_or("Unsupported global setting or value type.")?
        .1;
    if text.contains('\0') || text.encode_utf16().count() > 131072 {
        return Err(format!("Invalid value for {key}."));
    }
    if let Some((_, min, max)) = RANGES.iter().find(|(field, _, _)| *field == key) {
        return text
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|v| (*min..=*max).contains(v))
            .map(|n| n.to_string())
            .ok_or_else(|| format!("{key} must be between {min} and {max}."));
    }
    if matches!(default, "true" | "false") && !matches!(text, "true" | "false") {
        return Err(format!("Choose on or off for {key}."));
    }
    let valid = match key {
        "ProxyType" => matches!(text, "None" | "Default" | "HTTP" | "SOCKS5"),
        "InstSortMode" => matches!(text, "Name" | "LastLaunch" | "Playtime"),
        "InstRenamingMode" => matches!(text, "AskEverytime" | "PhysicalDir" | "MetadataOnly"),
        "Env" => {
            let env = serde_json::from_str::<Value>(text)
                .map_err(|_| "Invalid configuration for Env.")?;
            instance::validate_environment(&env)?;
            true
        }
        "PinnedJavaPaths" | "WorldTools" => {
            if !serde_json::from_str::<Value>(text).is_ok_and(|v| v.is_object()) {
                return Err(format!("Invalid configuration for {key}."));
            }
            true
        }
        "ModUpdateReleaseTypes" => {
            if !serde_json::from_str::<Value>(text).is_ok_and(|v| v.is_array()) {
                return Err("Invalid release types.".into());
            }
            true
        }
        "JvmArgs" => return jvm_args(text),
        _ if key.ends_with("URLOverride") && !text.is_empty() => return normalize_url(key, text),
        _ => true,
    };
    if !valid {
        return Err(format!("Unknown choice for {key}."));
    }
    Ok(text.into())
}

pub struct GlobalSettings {
    pub values: Config,
    pub input_defaults: Config,
    pub java_downloader: bool,
    pub pinned_java_resolved: Option<BTreeMap<String, bool>>,
    pub system_memory_mib: u64,
}

impl Engine {
    pub(crate) fn resolve_executable(&self, text: &str) -> Option<PathBuf> {
        if text.is_empty() || text.contains('\0') {
            return None;
        }
        let candidate = Path::new(text);
        #[cfg(windows)]
        let candidate = if candidate.extension().is_none() {
            candidate.with_extension("exe")
        } else {
            candidate.to_owned()
        };
        #[cfg(windows)]
        let candidate = candidate.as_path();
        if text.contains('/') || cfg!(windows) && text.contains('\\') {
            let path = self.data.join(candidate);
            return executable(&path).then(|| path.components().collect());
        }
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|dir| self.data.join(dir).join(candidate))
            .find(|candidate| executable(candidate))
    }

    pub(crate) fn effective_global(&self) -> Result<Config, String> {
        Ok(self.global_values(&self.global()?))
    }

    fn global_values(&self, raw: &Config) -> Config {
        let mut defaults =
            Config::from_iter(GLOBAL.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        defaults.insert(
            "DownloadsDir".into(),
            self.home.join("Downloads").to_string_lossy().into_owned(),
        );
        defaults.insert("JavaPath".into(), String::new());
        defaults.insert(
            "MaxMemAlloc".into(),
            (system_memory() * 2 / 3).clamp(512, 4096).to_string(),
        );
        if let Some(exe) = self
            .resolve_executable("jvisualvm")
            .or_else(|| self.resolve_executable("visualvm"))
        {
            defaults.insert("JVisualVMPath".into(), exe.to_string_lossy().into_owned());
        }
        for (key, enabled) in automatic_java_defaults(raw) {
            defaults.insert(key.into(), enabled.to_string());
        }
        let mut saved = raw.clone();
        reset_retired_paste(&mut saved);
        defaults.extend(saved);
        defaults.insert("Env".into(), environment_text(&defaults["Env"]));
        defaults
    }

    pub(crate) fn global_snapshot(&self, check_pins: bool) -> Reply<GlobalSettings> {
        let config = self.effective_global()?;
        let mut values = Config::from([("JavaPath".into(), config["JavaPath"].clone())]);
        for &(key, default) in GLOBAL {
            let value = &config[key];
            let display = if SECRET.contains(&key) && !value.is_empty() {
                MASK.to_owned()
            } else if matches!(default, "true" | "false") {
                flag(&config, key).to_string()
            } else {
                value.clone()
            };
            values.insert(key.to_owned(), display);
        }
        let input_defaults = Config::from([
            ("UserAgentOverride".into(), crate::USER_AGENT.into()),
            (
                "MetaURLOverride".into(),
                "https://meta.prismlauncher.org/v1/".into(),
            ),
            (
                "ResourceURLOverride".into(),
                "https://resources.download.minecraft.net/".into(),
            ),
            (
                "LegacyFMLLibsURLOverride".into(),
                "https://files.prismlauncher.org/fmllibs/".into(),
            ),
        ]);
        let pinned_java_resolved = check_pins.then(|| {
            let pins =
                serde_json::from_str::<Value>(&config["PinnedJavaPaths"]).unwrap_or_default();
            pins.as_object()
                .into_iter()
                .flatten()
                .filter_map(|(key, value)| {
                    let path = value.as_str().filter(|s| !s.is_empty())?;
                    Some((key.clone(), self.resolve_java(path).is_some()))
                })
                .collect()
        });
        Ok(GlobalSettings {
            values,
            input_defaults,
            java_downloader: true,
            system_memory_mib: system_memory(),
            pinned_java_resolved,
        })
    }

    pub async fn settings(&self) -> Reply<GlobalSettings> {
        self.background(|engine| engine.global_snapshot(false))
            .await
    }

    pub fn settings_update(&self, changes: Config) -> Reply<GlobalSettings> {
        let _guard = self.library_mutation()?;

        let original = self.global()?;
        let mut raw = original.clone();
        reset_retired_paste(&mut raw);
        let mut effective = self.global_values(&original);
        #[cfg(target_os = "macos")]
        let mut bookmarks = crate::storage::bookmarks::Changes::default();
        let update_roots =
            changes.contains_key("InstanceDir") || changes.contains_key("AdditionalInstanceDirs");
        let busy = self.busy();
        if busy && changes.contains_key("JavaDir") {
            return Err("Finish active launches, instance operations and Java downloads before changing the Java folder.".into());
        }
        if busy && changes.contains_key("TemplateDir") {
            return Err(
                "Finish instance operations before changing the template directory.".into(),
            );
        }
        if busy && update_roots {
            return Err("Stop active games and finish instance operations before changing instance folders.".into());
        }
        for (key, value) in &changes {
            if SECRET.contains(&key.as_str()) && value == MASK {
                continue;
            }
            let value = validate_global(key, value)?;
            if crate::storage::has_directory_bookmark(key) && effective.get(key) != Some(&value) {
                raw.remove(&format!("{key}Bookmark"));
                #[cfg(target_os = "macos")]
                bookmarks.prepare(&self.data, &self.home, key, &value, &mut raw);
            }
            raw.insert(key.clone(), value.clone());
            effective.insert(key.clone(), value);
        }
        if changes.contains_key("JavaDir") {
            crate::runtime::hashes::switch_folder(&original, &mut raw)?;
        }
        if (changes.contains_key("MaxMemAlloc") || changes.contains_key("MinMemAlloc"))
            && number(&effective, "MinMemAlloc") > number(&effective, "MaxMemAlloc")
        {
            return Err("Minimum memory cannot exceed maximum memory.".into());
        }
        if update_roots
            && !ensure_instance_roots(
                &self.data,
                &self.home,
                &effective,
                crate::storage::RootSource::Edited,
            )?
        {
            return Err(ROOT_ERROR.into());
        }
        save_settings(&self.data.join("sheeplauncher.cfg"), &original, &raw)?;
        #[cfg(target_os = "macos")]
        self.bookmarks.apply(bookmarks);
        if [
            "ResourceManagement",
            "ActiveInstanceFPS",
            "InactiveInstanceFPS",
            "HiddenInstanceFPS",
            "MuteBackgroundInstances",
        ]
        .iter()
        .any(|key| changes.contains_key(*key))
        {
            self.publish_resource_settings()?;
        }
        self.changed();
        self.global_snapshot(changes.contains_key("PinnedJavaPaths"))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profiler {
    Disabled,
    JProfiler,
    VisualVm,
}

impl Profiler {
    fn key(self) -> &'static str {
        match self {
            Self::Disabled => "",
            Self::JProfiler => "jprofiler",
            Self::VisualVm => "jvisualvm",
        }
    }

    fn parse(key: &str) -> Option<Self> {
        [Self::Disabled, Self::JProfiler, Self::VisualVm]
            .into_iter()
            .find(|profiler| profiler.key() == key)
    }

    fn setting(self) -> Option<&'static str> {
        match self {
            Self::Disabled => None,
            Self::JProfiler => Some("JProfilerPath"),
            Self::VisualVm => Some("JVisualVMPath"),
        }
    }
}

pub struct ProfilerPath {
    pub profiler: Profiler,
    pub path: String,
    pub browse: bool,
}

#[derive(Debug)]
pub struct ProfilerOptions {
    pub selected: Option<Profiler>,
    jprofiler: bool,
    visual_vm: bool,
}

impl ProfilerOptions {
    pub fn available(&self, profiler: Profiler) -> bool {
        match profiler {
            Profiler::Disabled => true,
            Profiler::JProfiler => self.jprofiler,
            Profiler::VisualVm => self.visual_vm,
        }
    }

    pub fn both_unavailable(&self) -> bool {
        !self.jprofiler && !self.visual_vm
    }
}

fn check_profiler(profiler: Profiler, path: &Path, port: Option<u64>) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("Empty path".into());
    }
    match profiler {
        Profiler::JProfiler => {
            if !path.is_dir() {
                return Err("Path does not exist".into());
            }
            let bin = path.join("bin");
            if !(bin.join("jprofiler").exists() || bin.join("jprofiler.exe").exists())
                || !bin.join("agent.jar").exists()
            {
                return Err("Invalid JProfiler install".into());
            }
            if let Some(port) = port {
                if !(1..=65535).contains(&port) {
                    return Err("Enter a JProfiler port between 1 and 65535 in Settings.".into());
                }
                if !executable(&bin.join("jpenable")) {
                    return Err(
                        "JProfiler's attachment helper is missing or is not executable.".into(),
                    );
                }
            }
        }
        Profiler::VisualVm => {
            if !path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().contains("visualvm"))
                || !executable(path)
            {
                return Err("Invalid path to VisualVM".into());
            }
            if port.is_some() && !path.is_file() {
                return Err("Choose the VisualVM executable file in Settings.".into());
            }
        }
        Profiler::Disabled => return Err("Invalid profiler check".into()),
    }
    Ok(())
}

impl Engine {
    pub fn settings_profiler_check(&self, request: ProfilerPath) -> Reply<String> {
        if request.path.contains('\0') {
            return Err("Invalid profiler check".into());
        }
        if request.path.is_empty() {
            return Err("Empty path".into());
        }
        let path = Path::new(&request.path);
        let candidate = if request.browse {
            path.strip_prefix(&self.data).unwrap_or(path)
        } else {
            path
        };
        check_profiler(request.profiler, &self.data.join(candidate), None)?;
        Ok(candidate.to_string_lossy().into_owned())
    }

    pub fn instances_profiler(&self, choice: Option<Profiler>) -> Reply<ProfilerOptions> {
        let id = self.editor_id()?;
        let _guard = self.library_mutation()?;
        let instance = choice.map(|_| self.locked_instance(id)).transpose()?;
        let mut config = if let Some(instance) = &instance {
            instance.config.clone()
        } else {
            let path = self.instance(id)?;
            let config = read_config(&path.join("instance.cfg"))?;
            self.check_editor(id, &path, &config)?;
            config
        };
        if !config.contains_key("uuid") {
            return Err("The requested instance has changed.".into());
        }
        let global = self.effective_global()?;
        let check = |profiler: Profiler| -> Reply<()> {
            let Some(field) = profiler.setting() else {
                return Ok(());
            };
            let text = &global[field];
            if text.is_empty() {
                return Err("Empty path".into());
            }
            check_profiler(
                profiler,
                &self.data.join(text),
                Some(number(&global, "JProfilerPort")),
            )
        };
        if let (Some(profiler), Some(instance)) = (choice, instance) {
            check(profiler)?;
            config.insert("Profiler".into(), profiler.key().into());
            if !instance.current() {
                return Err("The instance directory is no longer available.".into());
            }
            save_settings(
                &instance.path.join("instance.cfg"),
                &instance.config,
                &config,
            )?;
            self.changed();
        }
        Ok(ProfilerOptions {
            selected: Profiler::parse(
                config
                    .get("Profiler")
                    .map(String::as_str)
                    .unwrap_or_default(),
            ),
            jprofiler: check(Profiler::JProfiler).is_ok(),
            visual_vm: check(Profiler::VisualVm).is_ok(),
        })
    }

    pub(crate) fn profiler_command(&self, key: &str, pid: u32) -> Result<Vec<String>, String> {
        let global = self.effective_global()?;
        let profiler = Profiler::parse(key).ok_or("Invalid profiler choice.")?;
        let field = profiler.setting().ok_or("Invalid profiler choice.")?;
        if global[field].is_empty() {
            return Err("Empty path".into());
        }
        let path = self.data.join(&global[field]);
        let port = number(&global, "JProfilerPort");
        check_profiler(profiler, &path, Some(port))?;
        if profiler == Profiler::JProfiler {
            Ok(vec![
                path.join("bin/jpenable").to_string_lossy().into_owned(),
                "-d".into(),
                pid.to_string(),
                "--gui".into(),
                "-p".into(),
                port.to_string(),
            ])
        } else {
            Ok(vec![
                path.to_string_lossy().into_owned(),
                "--openpid".into(),
                pid.to_string(),
            ])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn fixture() -> (tempfile::TempDir, Engine, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let instance = engine.data.join("instances/Seed");
        fs::create_dir_all(instance.join(".minecraft")).unwrap();
        fs::write(
            instance.join("instance.cfg"),
            "ConfigVersion=1.3\nInstanceType=OneSix\nname=Seed\n",
        )
        .unwrap();
        (temp, engine, instance)
    }

    fn open_with_services(source: &str) -> (tempfile::TempDir, Engine) {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let data = home.join("data");
        fs::create_dir(&data).unwrap();
        fs::write(data.join("sheeplauncher.cfg"), source).unwrap();
        let (engine, _) = Engine::open(data, home).unwrap();
        (temp, engine)
    }

    #[test]
    fn startup_discards_retired_paste_providers_and_their_custom_bases() {
        for provider in ["0", "1", "2", "4", "-1", "", "invalid", "3.5"] {
            let source = format!(
                "[General]\nPastebinType={provider}\nPastebinCustomAPIBase=https://retired.invalid\nRequestTimeout=7\n"
            );
            let (_temp, engine) = open_with_services(&source);
            let saved = engine.global().unwrap();
            assert!(!saved.contains_key("PastebinType"));
            assert!(!saved.contains_key("PastebinCustomAPIBase"));
            assert_eq!(saved["RequestTimeout"], "7");
            assert_eq!(
                engine.effective_global().unwrap()["PastebinCustomAPIBase"],
                ""
            );
        }
    }

    #[test]
    fn startup_preserves_supported_services_and_alias_priority_without_rewriting() {
        for provider in ["", "PastebinType=3\n"] {
            for resources in [
                "ResourceURL=https://assets.invalid",
                "ResourceURLOverride=https://assets.invalid\nResourceURL=https://old.invalid",
                "ResourceURLOverride=\nResourceURL=https://old.invalid",
            ] {
                let source = format!(
                    "[General]\n{provider}PastebinCustomAPIBase=https://paste.invalid/api\n\
                     MetaURLOverride=http://metadata.invalid/v1 with spaces\n{resources}\n\
                     LegacyFMLLibsURLOverride=http://[::1]:8080/legacy\n"
                );
                let (_temp, engine) = open_with_services(&source);
                let saved = engine.effective_global().unwrap();
                assert_eq!(saved["PastebinCustomAPIBase"], "https://paste.invalid/api");
                assert_eq!(
                    saved["MetaURLOverride"],
                    "http://metadata.invalid/v1 with spaces"
                );
                assert_eq!(
                    saved["LegacyFMLLibsURLOverride"],
                    "http://[::1]:8080/legacy"
                );
                let expected = if resources.starts_with("ResourceURLOverride=\n") {
                    ""
                } else {
                    "https://assets.invalid"
                };
                assert_eq!(saved["ResourceURLOverride"], expected);
                assert_eq!(
                    fs::read_to_string(engine.data.join("sheeplauncher.cfg")).unwrap(),
                    source
                );
            }
        }
    }

    #[test]
    fn startup_removes_invalid_server_overrides_and_all_resource_synonyms() {
        for resources in [
            "ResourceURL=file:///unusable",
            "ResourceURL=http://in valid",
            "ResourceURL=https://a..b.invalid/",
            "ResourceURL=https://one@@two.invalid/",
            "ResourceURLOverride=https:///missing-host\nResourceURL=https://old.invalid",
        ] {
            let source = format!(
                "[General]\nMetaURLOverride=invalid\n{resources}\n\
                 LegacyFMLLibsURLOverride=https://bad.invalid:65536\n\
                 PastebinCustomAPIBase=https://paste.invalid\n[Other]\nResourceURL=keep\n"
            );
            let (_temp, engine) = open_with_services(&source);
            let saved = engine.global().unwrap();
            for key in [
                "MetaURLOverride",
                "ResourceURLOverride",
                "LegacyFMLLibsURLOverride",
            ] {
                assert!(!saved.contains_key(key));
            }
            assert_eq!(saved["PastebinCustomAPIBase"], "https://paste.invalid");
            assert_eq!(saved["Other/ResourceURL"], "keep");
            let disk = fs::read_to_string(engine.data.join("sheeplauncher.cfg")).unwrap();
            assert!(!disk.contains("https://old.invalid"));
            assert!(!disk.contains("file:///unusable"));
        }
    }

    #[test]
    fn failed_service_repair_cannot_enable_a_retired_upload_endpoint() {
        let (_temp, engine, _) = fixture();
        let path = engine.data.join("sheeplauncher.cfg");
        let source = "[General]\nPastebinType=1\nPastebinCustomAPIBase=https://retired.invalid\nOther[Key]=keep\n";
        fs::write(&path, source).unwrap();
        assert!(Engine::open(engine.data.clone(), engine.home.clone()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        assert_eq!(
            engine.effective_global().unwrap()["PastebinCustomAPIBase"],
            ""
        );
    }

    #[test]
    fn folder_bookmarks_preserve_qt_types_until_the_associated_path_changes() {
        let (_temp, engine, _) = fixture();
        let cfg = engine.data.join("sheeplauncher.cfg");
        let original = r#"[General]
ConfigVersion=1.3
DownloadsDir=Downloads
DownloadsDirBookmark="@ByteArray(\0\xff\x9a\x62,;=)"
IconsDirBookmark=@@ByteArray(literal)
SkinsDirBookmark=@ByteArray(\x91\\x)
"#;
        fs::write(&cfg, original).unwrap();
        let update = |key: &str, value: &str| {
            engine.settings_update(Config::from([(key.into(), value.into())]))
        };
        let state = update("ShowConsole", "false").unwrap();
        assert!(!state.values.keys().any(|key| key.ends_with("DirBookmark")));
        update("DownloadsDir", "Downloads").unwrap();
        let saved = fs::read_to_string(&cfg).unwrap();
        for line in original.lines().filter(|line| line.contains("Bookmark=")) {
            assert!(saved.lines().any(|s| s == line));
        }
        assert!(update("DownloadsDirBookmark", "untrusted").is_err());
        assert_eq!(fs::read_to_string(&cfg).unwrap(), saved);
        update("DownloadsDir", "Alternate").unwrap();
        let updated = fs::read_to_string(&cfg).unwrap();
        assert!(!updated.contains("DownloadsDirBookmark="));
        assert!(updated.contains("DownloadsDir=Alternate"));
        for key in ["IconsDirBookmark", "SkinsDirBookmark"] {
            assert!(updated.contains(original.lines().find(|line| line.starts_with(key)).unwrap()));
        }
        let mut malformed = read_config(&cfg).unwrap();
        malformed.insert("IconsDirBookmark".into(), "x\nOther=true".into());
        assert!(write_config(&cfg, &malformed).is_err());
        assert_eq!(fs::read_to_string(&cfg).unwrap(), updated);
    }

    #[test]
    fn masked_service_preferences_survive_partial_edits_rejection_and_restart() {
        let (temp, engine, _) = fixture();
        let key = "ModrinthToken";
        let synthetic = "example fixture only";
        let snapshot = engine
            .settings_update(Config::from([(key.into(), synthetic.into())]))
            .unwrap();
        assert_eq!(snapshot.values[key], MASK);
        assert!(!snapshot.values.values().any(|value| value == synthetic));
        drop(engine);

        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let masked = engine.global_snapshot(false).unwrap().values;
        assert_eq!(masked[key], MASK);
        let snapshot = engine
            .settings_update(Config::from([
                (key.into(), masked[key].clone()),
                ("JsonEditor".into(), "/usr/bin/true".into()),
            ]))
            .unwrap();
        assert_eq!(snapshot.values[key], MASK);
        assert_eq!(snapshot.values["JsonEditor"], "/usr/bin/true");
        assert!(engine.global().unwrap()[key] == synthetic);
        assert!(
            engine
                .settings_update(Config::from([
                    (key.into(), "edited".into()),
                    ("ProxyPort".into(), "70000".into())
                ]))
                .is_err()
        );
        assert!(engine.global().unwrap()[key] == synthetic);
        let cleared = engine
            .settings_update(Config::from([(key.into(), String::new())]))
            .unwrap();
        assert!(cleared.values[key].is_empty());
        assert!(engine.global().unwrap()[key].is_empty());
    }

    #[test]
    fn mixed_case_resource_switches_match_the_saved_preferences() {
        let (_temp, engine, _) = fixture();
        let file = engine.data.join("sheeplauncher.cfg");
        let policy = engine.publish_resource_settings().unwrap();
        assert_eq!(fs::read_to_string(&policy).unwrap(), "1 0 30 5 1\n");
        for (active, mute, expected) in [
            ("False", "TRUE", "0 0 30 5 1\n"),
            ("1", "fAlSe", "1 0 30 5 0\n"),
            ("TRUE", "0", "1 0 30 5 0\n"),
        ] {
            let config = Config::from([
                ("ResourceManagement".into(), active.into()),
                ("MuteBackgroundInstances".into(), mute.into()),
                ("InactiveInstanceFPS".into(), "0030".into()),
            ]);
            write_config(&file, &config).unwrap();
            assert_eq!(engine.publish_resource_settings().unwrap(), policy);
            assert_eq!(fs::read_to_string(&policy).unwrap(), expected);
        }
    }

    #[test]
    fn live_resource_limits_republish_after_boundary_values_and_reopen() {
        let (temp, engine, _) = fixture();
        let path = engine.data.join("sheeplauncher.cfg");
        let policy = engine.publish_resource_settings().unwrap();
        let mut values = engine.global_snapshot(false).unwrap().values;
        let update = |key: &str, value: &str| {
            engine
                .queue(
                    Engine::settings_update,
                    Config::from([(key.into(), value.into())]),
                )
                .unwrap()
                .recv_blocking()
                .unwrap()
        };
        for (key, minimum, target) in [
            ("ActiveInstanceFPS", "0", "120"),
            ("InactiveInstanceFPS", "1", "24"),
            ("HiddenInstanceFPS", "1", "3"),
        ] {
            let original = engine.global().unwrap();
            let live = fs::read(&policy).unwrap();
            assert!(update(key, "1001").is_err());
            assert_eq!(engine.global().unwrap(), original);
            assert_eq!(fs::read(&policy).unwrap(), live);
            for input in [minimum, "1000", target] {
                values.insert(key.into(), input.into());
                assert_eq!(update(key, input).unwrap().values[key], input);
                assert_eq!(read_config(&path).unwrap()[key], input);
                assert_eq!(
                    fs::read_to_string(&policy).unwrap(),
                    format!(
                        "1 {} {} {} 1\n",
                        values["ActiveInstanceFPS"],
                        values["InactiveInstanceFPS"],
                        values["HiddenInstanceFPS"]
                    )
                );
            }
        }
        update("MuteBackgroundInstances", "false").unwrap();
        update("ResourceManagement", "false").unwrap();
        assert_eq!(fs::read_to_string(&policy).unwrap(), "0 120 24 3 0\n");
        drop(engine);
        let home = temp.path().canonicalize().unwrap();
        let (reopened, _) = Engine::open(home.join("data"), home).unwrap();
        assert_eq!(
            fs::read_to_string(reopened.publish_resource_settings().unwrap()).unwrap(),
            "0 120 24 3 0\n"
        );
    }

    #[test]
    fn global_and_instance_environment_values_are_consistently_typed() {
        let (_temp, engine, instance) = fixture();
        let path = engine.data.join("sheeplauncher.cfg");
        let editor = engine.for_editor(&engine.load_library().unwrap().instances[0]);
        let mixed = json!({"TEST":"literal", "COUNT":42, "BOOL":false, "EMPTY":null});
        let expected = json!({"TEST":"literal", "COUNT":"42", "BOOL":"false", "EMPTY":""});
        let mut global = engine.global().unwrap();
        global.insert("Env".into(), mixed.to_string());
        write_config(&path, &global).unwrap();
        let before = fs::read(&path).unwrap();
        let parsed = engine.global_snapshot(false).unwrap();
        assert_eq!(parsed.values["Env"], expected.to_string());
        let local = editor.instances_settings(()).unwrap();
        assert_eq!(local.values["Env"], expected);
        assert_eq!(
            engine.effective_settings(&instance).unwrap()["Env"],
            expected.to_string()
        );
        assert_eq!(fs::read(&path).unwrap(), before);

        let mut raw = read_config(&instance.join("instance.cfg")).unwrap();
        raw.insert("OverrideEnv".into(), "true".into());
        raw.insert("Env".into(), json!({"COUNT":9,"OTHER":"value"}).to_string());
        write_config(&instance.join("instance.cfg"), &raw).unwrap();
        let local = editor.instances_settings(()).unwrap();
        assert_eq!(local.values["Env"], json!({"COUNT":"9","OTHER":"value"}));
        assert_eq!(local.defaults["Env"], expected);
        let settings = engine.effective_settings(&instance).unwrap();
        assert_eq!(settings["Env"], local.values["Env"].to_string());
        let changes = SettingsValues::from_iter([("OverrideEnv".into(), Value::Bool(false))]);
        let preview = editor.instance_settings_preview(&changes).unwrap();
        assert_eq!(preview.values["Env"], expected);
        assert_eq!(read_config(&instance.join("instance.cfg")).unwrap(), raw);
        editor.instances_settings_update(changes).unwrap();
        assert_eq!(
            engine.effective_settings(&instance).unwrap()["Env"],
            expected.to_string()
        );
        assert!(
            !read_config(&instance.join("instance.cfg"))
                .unwrap()
                .contains_key("Env")
        );
    }

    #[test]
    fn invalid_global_environment_never_partially_commits_unrelated_edits() {
        let (_temp, engine, _) = fixture();
        let path = engine.data.join("sheeplauncher.cfg");
        let valid = json!({"NAME":"value","MULTI":"line one\nline two","EMPTY":""}).to_string();
        engine
            .settings_update(crate::Config::from([("Env".into(), valid.clone())]))
            .unwrap();
        let initial = fs::read(&path).unwrap();
        for invalid in [
            json!({"A":"ok","B":17}),
            json!({"BAD=NAME":"x"}),
            json!({"BAD":"\0"}),
            json!({"":"x"}),
            json!({"A\nB":"x"}),
            json!({"A":"z".repeat(65536)}),
        ] {
            assert!(
                engine
                    .settings_update(crate::Config::from([
                        ("Env".into(), invalid.to_string()),
                        ("ShowConsole".into(), "true".into())
                    ]))
                    .is_err()
            );
            assert_eq!(fs::read(&path).unwrap(), initial);
        }
        assert_eq!(engine.global().unwrap()["Env"], valid);
    }

    #[test]
    fn java_metadata_inherits_only_when_the_instance_location_is_disabled() {
        let (_temp, engine, instance) = fixture();
        let mut global = engine.global().unwrap();
        global.insert("JavaVersion".into(), "21".into());
        global.insert("JavaRealArchitecture".into(), "aarch64".into());
        global.insert("EditInstanceOnDoubleClick".into(), "true".into());
        write_config(&engine.data.join("sheeplauncher.cfg"), &global).unwrap();
        let path = instance.join("instance.cfg");
        let mut raw = read_config(&path).unwrap();
        raw.insert("JavaVersion".into(), "8".into());
        raw.insert("JavaRealArchitecture".into(), "x86_64".into());
        raw.insert("EditInstanceOnDoubleClick".into(), "false".into());
        raw.insert("CustomField".into(), "preserve".into());
        write_config(&path, &raw).unwrap();
        let inherited = engine.effective_settings(&instance).unwrap();
        assert_eq!(inherited["JavaVersion"], "21");
        assert_eq!(inherited["JavaRealArchitecture"], "aarch64");
        assert_eq!(inherited["EditInstanceOnDoubleClick"], "true");
        assert_eq!(inherited["CustomField"], "preserve");
        raw.insert("OverrideJavaLocation".into(), "true".into());
        write_config(&path, &raw).unwrap();
        let local = engine.effective_settings(&instance).unwrap();
        assert_eq!(local["JavaVersion"], "8");
        assert_eq!(local["JavaRealArchitecture"], "x86_64");
        assert_eq!(local["EditInstanceOnDoubleClick"], "true");
        assert_eq!(read_config(&path).unwrap(), raw);
    }

    #[test]
    fn unchanged_and_stale_settings_preserve_external_data() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("fixture.cfg");
        let initial = b"[General]\n# Keep this comment\nUnrelated=preserve\n";
        fs::write(&path, initial).unwrap();
        let original = read_config(&path).unwrap();
        save_settings(&path, &original, &original).unwrap();
        assert_eq!(fs::read(&path).unwrap(), initial);
        let mut changed = original.clone();
        changed.insert("ShowConsole".into(), "true".into());
        for replacement in [Some(b"Unrelated=modified\n".as_slice()), None] {
            if let Some(bytes) = replacement {
                fs::write(&path, bytes).unwrap();
            } else {
                fs::remove_file(&path).unwrap();
            }
            assert!(save_settings(&path, &original, &changed).is_err());
            assert_eq!(fs::read(&path).ok().as_deref(), replacement);
        }
        fs::write(&path, initial).unwrap();
        save_settings(&path, &original, &changed).unwrap();
        assert_eq!(read_config(&path).unwrap()["Unrelated"], "preserve");
    }
}

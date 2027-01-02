#[cfg(unix)]
use std::os::unix::process::CommandExt;

#[cfg(windows)]
mod registry;

pub(super) const JAVA_BIN: &str = if cfg!(windows) {
    "bin/java.exe"
} else {
    "bin/java"
};
const JAVA_EXE: &str = if cfg!(windows) { "java.exe" } else { "java" };
use super::{MOJANG, flag, install::AutomaticRuntime, pins, setting};
use crate::{Config, Engine, metadata::Profile, order::natural_cmp};
use regex::Regex;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, VecDeque},
    ffi::OsString,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{LazyLock, Mutex, mpsc},
    time::{Duration, Instant},
};

pub(crate) struct Java {
    pub(crate) path: PathBuf,
    pub(crate) runtime_home: Option<PathBuf>,
    pub(crate) version: String,
    pub(crate) arch: String,
    pub(crate) vendor: String,
    pub(crate) warnings: String,
}

pub(crate) struct Selection<'a> {
    pub override_path: &'a str,
    pub preferred_path: Option<&'a Path>,
    pub offline: bool,
    pub report: &'a dyn Fn(&str, &str),
}

pub(crate) fn validate_args(args: &str) -> Result<(), String> {
    if [
        "-XX:PermSize=",
        "-Xms",
        "-Xmx",
        "-XX-MaxHeapSize",
        "-XX:InitialHeapSize",
    ]
    .iter()
    .any(|key| args.contains(key))
    {
        return Err("You tried to manually set a JVM memory option (using \"-XX:PermSize\", \"-XX-MaxHeapSize\", \"-XX:InitialHeapSize\", \"-Xmx\" or \"-Xms\").\nThere are dedicated boxes for these in the settings (Java tab, in the Memory group at the top).\nThis message will be displayed until you remove them from the JVM arguments.".into());
    }
    if args.contains("-version:") {
        return Err("You tried to pass required Java version argument to the JVM (using \"-version:xxx\"). This is not safe and will not be allowed.\nThis message will be displayed until you remove this from the JVM arguments.".into());
    }
    Ok(())
}

pub(crate) fn preferred_path<'a>(
    settings: &Config,
    candidate: Option<&'a Path>,
) -> Option<&'a Path> {
    let manual = flag(settings, "OverrideJavaLocation") && !flag(settings, "AutomaticJava");
    candidate.filter(|path| !manual && path.is_absolute() && executable(path))
}

pub(crate) fn executable(path: &Path) -> bool {
    let Ok(real) = path.canonicalize() else {
        return false;
    };
    if cfg!(target_os = "macos")
        && (real == Path::new("/usr/bin/java")
            || real.starts_with("/System/Library/Frameworks/JavaVM.framework"))
    {
        return false;
    }
    crate::platform_fs::executable(&real)
}

pub(crate) fn argument_path(path: &Path) -> &Path {
    #[cfg(windows)]
    return dunce::simplified(path);
    #[cfg(not(windows))]
    path
}

pub(crate) fn jar(name: &str) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("Missing executable directory.")?;
    find_jar(dir, name)
}

fn find_jar(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let bundled = dir.parent().filter(|_| dir.ends_with("Contents/MacOS"));
    bundled
        .map(|contents| contents.join("Resources/jars"))
        .into_iter()
        .chain([dir.join("jars"), dir.to_owned()])
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| format!("The {name} library is missing from this installation."))
}

pub(crate) fn clean_environment() -> BTreeMap<OsString, OsString> {
    strip_launcher_environment(std::env::vars_os().collect())
}

fn strip_launcher_environment(
    mut vars: BTreeMap<OsString, OsString>,
) -> BTreeMap<OsString, OsString> {
    #[cfg(windows)]
    {
        vars = vars
            .into_iter()
            .map(|(mut name, value)| {
                name.make_ascii_uppercase();
                (name, value)
            })
            .collect();
    }
    for key in [
        "JAVA_ARGS",
        "JAVA_OPTIONS",
        "LD_LIBRARY_PATH",
        "CLASSPATH",
        "CONFIGPATH",
        "JAVA_HOME",
        "JRE_HOME",
        "JDK_HOME",
        "JAVA_TOOL_OPTIONS",
        "_JAVA_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "LD_PRELOAD",
        "DYLD_INSERT_LIBRARIES",
    ] {
        vars.remove(std::ffi::OsStr::new(key));
    }
    for key in ["QT_PLUGIN_PATH", "QT_FONTPATH"] {
        let Some(paths) = vars.get(std::ffi::OsStr::new(key)) else {
            continue;
        };
        let mut paths: Vec<_> = std::env::split_paths(paths).collect();
        let stripped = vars.get(std::ffi::OsStr::new(&format!("LAUNCHER_{key}")));
        for path in
            std::env::split_paths(stripped.map_or(std::ffi::OsStr::new(""), |s| s.as_os_str()))
        {
            if let Some(index) = paths.iter().position(|p| p == &path) {
                paths.remove(index);
            }
        }
        if let Ok(value) = std::env::join_paths(paths) {
            vars.insert(key.into(), value);
        }
    }
    vars.retain(|key, _| !key.as_encoded_bytes().starts_with(b"LAUNCHER_"));
    vars
}

fn output(mut reader: impl Read) -> String {
    let mut result = Vec::new();
    let mut buffer = [0_u8; 4096];
    while let Ok(size) = reader.read(&mut buffer) {
        if size == 0 {
            break;
        }
        let remaining = 65536usize.saturating_sub(result.len());
        result.extend_from_slice(&buffer[..size.min(remaining)]);
    }
    String::from_utf8_lossy(&result).replace('\r', "")
}

pub(super) fn check(
    engine: &Engine,
    path: &Path,
    args: &[String],
    cancelled: &dyn Fn() -> bool,
) -> Result<Java, String> {
    let mut cmd = Command::new(path);
    cmd.current_dir(&engine.data);
    cmd.env_clear().envs(clean_environment());
    cmd.env("SHEEP_CHECK_JAVA_HOME", "1");
    cmd.args(args)
        .arg("-jar")
        .arg(argument_path(&jar("JavaCheck.jar")?));
    #[cfg(unix)]
    cmd.process_group(0);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (status, stdout, stderr) = run_checker(engine, cmd, cancelled)?;
    let stderr = stderr
        .chars()
        .take(4096)
        .collect::<String>()
        .trim()
        .to_owned();
    if !status.success() {
        return Err(stderr);
    }
    let values: BTreeMap<_, _> = stdout
        .lines()
        .filter(|line| !line.contains("/bedrock/strata"))
        .filter_map(|line| line.trim().split_once('='))
        .filter(|(key, value)| {
            !key.is_empty() && !value.is_empty() && (*key == "java.home" || !value.contains('='))
        })
        .collect();
    let get = |key: &str| {
        values
            .get(key)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .ok_or("The Java checker returned invalid data.")
    };
    Ok(Java {
        path: path.to_owned(),
        runtime_home: values
            .get("java.home")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute()),
        version: get("java.version")?,
        arch: get("os.arch")?,
        vendor: get("java.vendor")?,
        warnings: stderr,
    })
}

fn run_checker(
    engine: &Engine,
    mut cmd: Command,
    cancelled: &dyn Fn() -> bool,
) -> Result<(std::process::ExitStatus, String, String), String> {
    let _worker = engine.begin_staging()?;
    let cancelled = || engine.stopping() || cancelled();
    if cancelled() {
        return Err("Aborted".into());
    }
    #[cfg(windows)]
    let group = crate::launch::ProcessGroup::new(&mut cmd)?;
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    group.assign(&mut child)?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (send, out) = mpsc::channel();
    let (errors, err) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(output(stdout));
    });
    std::thread::spawn(move || {
        let _ = errors.send(output(stderr));
    });
    let start = Instant::now();
    let mut status = None;
    let mut stdout = None;
    let mut stderr = None;
    loop {
        if cancelled() || start.elapsed() >= Duration::from_secs(15) {
            #[cfg(windows)]
            if !group.terminate() {
                let _ = child.kill();
            }
            #[cfg(unix)]
            let _ = rustix::process::kill_process_group(
                rustix::process::Pid::from_raw(child.id() as i32).unwrap(),
                rustix::process::Signal::KILL,
            );
            let _ = child.wait();
            return Err(if cancelled() {
                "Aborted"
            } else {
                "The Java checker timed out."
            }
            .into());
        }
        if status.is_none() {
            status = child.try_wait().map_err(|e| e.to_string())?;
        }
        if stdout.is_none() {
            stdout = out.try_recv().ok();
        }
        if stderr.is_none() {
            stderr = err.try_recv().ok();
        }
        if let Some(status) = status
            && stdout.is_some()
            && stderr.is_some()
        {
            return Ok((status, stdout.take().unwrap(), stderr.take().unwrap()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn version_parts(version: &str) -> Option<([u64; 3], &str)> {
    static LEGACY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"1\.([0-9]+)(?:\.([0-9]+))?(?:_([0-9]+)?)?(?:-([a-zA-Z0-9]+))?").unwrap()
    });
    static MODERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"([0-9]+)(?:\.([0-9]+))?(?:\.([0-9]+))?(?:-([a-zA-Z0-9]+))?").unwrap()
    });
    let pattern = if version.starts_with("1.") {
        &LEGACY
    } else {
        &MODERN
    };
    let matched = pattern.captures(version)?;
    let parts = std::array::from_fn(|i| {
        matched
            .get(i + 1)
            .and_then(|v| v.as_str().parse::<i32>().ok())
            .unwrap_or_default() as u64
    });
    Some((parts, matched.get(4).map_or("", |v| v.as_str())))
}

fn compare_versions(left: &str, right: &str) -> Ordering {
    match (version_parts(left), version_parts(right)) {
        (Some((a, pre_a)), Some((b, pre_b))) => a
            .cmp(&b)
            .then_with(|| pre_a.is_empty().cmp(&pre_b.is_empty()))
            .then_with(|| natural_cmp(pre_a, pre_b)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => natural_cmp(left, right),
    }
}

fn sort_detected(versions: &mut [Java]) {
    versions.sort_by(|a, b| {
        natural_cmp(&a.arch.to_lowercase(), &b.arch.to_lowercase())
            .then_with(|| compare_versions(&a.version, &b.version))
            .then_with(|| {
                natural_cmp(
                    &a.path.to_string_lossy().to_lowercase(),
                    &b.path.to_string_lossy().to_lowercase(),
                )
            })
            .then_with(|| a.path.cmp(&b.path))
    });
}

fn runtime_target(profile: &Profile) -> (std::borrow::Cow<'_, str>, &'static str) {
    let platform = super::install::platform();
    if platform == "windows-arm64" && crate::launch::requires_windows_x64(profile, "arm64") {
        return (
            format!("{}-windows-x64", profile.java_name).into(),
            "windows-x64",
        );
    }
    (profile.java_name.as_str().into(), platform)
}

impl Java {
    fn supports_natives(&self, profile: &Profile) -> bool {
        !cfg!(windows)
            || !crate::launch::requires_windows_x64(profile, crate::launch::java_arch(self))
    }

    pub(crate) fn major(&self) -> u64 {
        version_parts(&self.version).map_or(0, |(parts, _)| parts[0])
    }
    pub(crate) fn is_64bit(&self) -> bool {
        matches!(
            self.arch.as_str(),
            "x86_64" | "amd64" | "x64" | "aarch64" | "arm64" | "riscv64" | "ppc64le" | "ppc64"
        )
    }
    fn verify(
        &self,
        settings: &Config,
        profile: &Profile,
        report: &dyn Fn(&str, &str),
    ) -> Result<(), String> {
        if !self.supports_natives(profile) {
            return Err(format!(
                "This instance lacks Windows {} LWJGL natives. Select an x64 Java executable or enable automatic Java selection and download.",
                crate::launch::java_arch(self)
            ));
        }
        if !self.is_64bit() && crate::settings::number(settings, "MaxMemAlloc") > 2048 {
            report(
                "ERROR",
                "Max memory allocation exceeds the supported value.\nThe selected installation of Java is 32-bit and doesn't support more than 2048MiB of RAM.\nThe instance may not start due to this.",
            );
        }
        if !profile.majors.is_empty() && !profile.majors.contains(&self.major()) {
            if flag(settings, "IgnoreJavaCompatibility") {
                report(
                    "WARNING",
                    "Java major version is incompatible. Things might break.",
                );
                return Ok(());
            }
            return Err(format!(
                "Incompatible Java major version. This instance is not compatible with Java version {}. Please switch to one of the following Java versions for this instance: {}.",
                self.major(),
                profile
                    .majors
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        Ok(())
    }
}

#[cfg(any(unix, test))]
fn manager_root(home: &Path, fallback: &str, configured: Option<std::ffi::OsString>) -> PathBuf {
    configured
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(fallback))
}

fn find_in(root: &Path, relative: &[&str], paths: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            paths.extend(relative.iter().map(|name| entry.path().join(name)));
        }
    }
}

fn minecraft_candidates(
    root: &Path,
    paths: &mut Vec<PathBuf>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let Ok(root) = root.canonicalize() else {
        return Ok(());
    };
    let mut seen = BTreeSet::from([root.clone()]);
    let mut pending = VecDeque::from([root.clone()]);
    while let Some(dir) = pending.pop_front() {
        if cancelled() {
            return Err("Aborted".into());
        }
        let bin = dir.join("bin");
        if bin.is_dir() {
            paths.push(bin.join(JAVA_EXE));
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if cancelled() {
                return Err("Aborted".into());
            }
            if seen.len() >= 16384 {
                break;
            }
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            if let Ok(path) = entry.path().canonicalize()
                && path.starts_with(&root)
                && path.is_dir()
                && seen.insert(path.clone())
            {
                pending.push_back(path);
            }
        }
    }
    Ok(())
}

pub(super) fn managed_candidates(root: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    #[cfg(unix)]
    find_in(root, &["jre/bin/java", JAVA_BIN, JAVA_EXE], &mut paths);
    #[cfg(windows)]
    find_in(root, &["jre/bin/java.exe", JAVA_BIN, JAVA_EXE], &mut paths);
    prioritize_managed_candidates(root, paths)
}

pub(super) fn prioritize_managed_candidates(root: &Path, paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut installations = Vec::new();
    let mut aliases = Vec::new();
    for path in paths {
        if !executable(&path) {
            continue;
        }
        let Some(id) = Engine::java_id(root, &path) else {
            continue;
        };
        if path.starts_with(root.join(id)) {
            installations.push(path);
        } else {
            aliases.push(path);
        }
    }
    installations.extend(aliases);
    installations
}

fn probe_candidates(
    candidates: Vec<PathBuf>,
    concurrency: usize,
    cancelled: &(dyn Fn() -> bool + Sync),
    probe: impl Fn(&Path, &dyn Fn() -> bool) -> Result<Java, String> + Sync,
) -> Result<Vec<Java>, String> {
    let count = concurrency.min(candidates.len());
    let queue = Mutex::new(candidates.into_iter());
    let mut versions = std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 0..count {
            workers.push(scope.spawn(|| {
                let mut found = Vec::new();
                while !cancelled() {
                    let Some(path) = queue.lock().unwrap().next() else {
                        break;
                    };
                    if let Ok(java) = probe(&path, cancelled) {
                        found.push(java);
                    }
                }
                found
            }));
        }
        let mut versions = Vec::new();
        for worker in workers {
            versions.extend(worker.join().map_err(|_| "Java detection failed.")?);
        }
        Ok::<_, String>(versions)
    })?;
    if cancelled() {
        return Err("Aborted".into());
    }
    sort_detected(&mut versions);
    Ok(versions)
}

impl Engine {
    pub(crate) fn resolve_java(&self, text: &str) -> Option<PathBuf> {
        self.resolve_executable(text)
            .filter(|path| executable(path))
    }

    pub(super) fn java_candidates(
        &self,
        managed: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<PathBuf>, String> {
        let mut paths = Vec::new();
        if !managed {
            let settings = self.global()?;
            paths.extend(self.resolve_java(setting(&settings, "JavaPath")));
            paths.extend(self.resolve_java(JAVA_EXE));
            #[cfg(windows)]
            let homes = ["JAVA_HOME", "JDK_HOME", "JRE_HOME"];
            #[cfg(unix)]
            let homes = ["JAVA_HOME"];
            for variable in homes {
                if let Some(home) = std::env::var_os(variable).filter(|home| !home.is_empty()) {
                    paths.push(self.data.join(home).join(JAVA_BIN));
                }
            }
            #[cfg(windows)]
            {
                registry::discover(&mut paths, &|| self.stopping() || cancelled())?;
                if let Some(path) = std::env::var_os("PATH") {
                    paths.extend(
                        std::env::split_paths(&path)
                            .filter(|dir| dir.is_absolute())
                            .map(|dir| dir.join(JAVA_EXE)),
                    );
                }
                for root in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
                    .into_iter()
                    .filter_map(std::env::var_os)
                    .map(PathBuf::from)
                    .filter(|root| root.is_absolute())
                {
                    for vendor in [
                        "Java",
                        "Microsoft",
                        "Eclipse Adoptium",
                        "AdoptOpenJDK",
                        "Semeru",
                        "IBM",
                        "Zulu",
                        "BellSoft",
                        "Amazon Corretto",
                    ] {
                        find_in(
                            &root.join(vendor),
                            &[JAVA_BIN, "jre/bin/java.exe"],
                            &mut paths,
                        );
                    }
                }
                find_in(&self.home.join(".jdks"), &[JAVA_BIN], &mut paths);
                if let Some(roaming) = std::env::var_os("APPDATA") {
                    minecraft_candidates(
                        &PathBuf::from(roaming).join(".minecraft/runtime"),
                        &mut paths,
                        &|| self.stopping() || cancelled(),
                    )?;
                }
            }
            #[cfg(unix)]
            {
                if cfg!(target_os = "macos") {
                    paths.extend([
                    PathBuf::from("/Applications/Xcode.app/Contents/Applications/Application Loader.app/Contents/MacOS/itms/java/bin/java"),
                    PathBuf::from("/Library/Internet Plug-Ins/JavaAppletPlugin.plugin/Contents/Home/bin/java"),
                ]);
                }
                for dir in [
                    PathBuf::from("/Library/Java/JavaVirtualMachines"),
                    PathBuf::from("/System/Library/Java/JavaVirtualMachines"),
                    self.home.join("Library/Java/JavaVirtualMachines"),
                ] {
                    find_in(
                        &dir,
                        &[
                            "Contents/Home/bin/java",
                            "Contents/Home/jre/bin/java",
                            "Contents/Commands/java",
                        ],
                        &mut paths,
                    );
                }
                for dir in [
                    manager_root(&self.home, ".sdkman", std::env::var_os("SDKMAN_DIR"))
                        .join("candidates/java"),
                    manager_root(&self.home, ".asdf", std::env::var_os("ASDF_DATA_DIR"))
                        .join("installs/java"),
                    self.home.join(".jdks"),
                    PathBuf::from("/usr/lib/jvm"),
                ] {
                    find_in(&dir, &["bin/java", "jre/bin/java"], &mut paths);
                }
                for prefix in ["/opt/homebrew/opt", "/usr/local/opt"] {
                    find_in(
                        Path::new(prefix),
                        &["libexec/openjdk.jdk/Contents/Home/bin/java"],
                        &mut paths,
                    );
                }
                for dir in [
                    self.home
                        .join("Library/Application Support/minecraft/runtime"),
                    self.home.join(".minecraft/runtime"),
                ] {
                    minecraft_candidates(&dir, &mut paths, &|| self.stopping() || cancelled())?;
                }
            }
        }
        paths.extend(managed_candidates(&self.java_dir()?));
        if !managed && let Some(extra) = std::env::var_os("SHEEP_JAVA_PATHS") {
            paths.extend(
                std::env::split_paths(&extra).filter_map(|p| self.resolve_java(p.to_str()?)),
            );
        }
        let mut seen = BTreeSet::new();
        paths.retain(|path| executable(path) && path.canonicalize().is_ok_and(|p| seen.insert(p)));
        Ok(paths)
    }

    pub(super) fn probe_java(
        &self,
        managed: bool,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Vec<Java>, String> {
        jar("JavaCheck.jar")?;
        let candidates = self.java_candidates(managed, cancelled)?;
        let count = crate::settings::number(&self.effective_global()?, "NumberOfConcurrentTasks")
            .clamp(1, 8) as usize;
        probe_candidates(
            candidates,
            count,
            &|| self.stopping() || cancelled(),
            |path, cancelled| check(self, path, &[], cancelled),
        )
    }

    fn pinned_java(
        &self,
        global: &Config,
        majors: &[u64],
        report: &dyn Fn(&str, &str),
    ) -> Option<PathBuf> {
        let pins = pins(global);
        for major in majors {
            let path = pins[major.to_string()].as_str().unwrap_or_default();
            if !path.is_empty() {
                if let Some(path) = self.resolve_java(path) {
                    return Some(path);
                }
                report(
                    "WARNING",
                    &format!("The Java {major} path pinned in the settings does not exist."),
                );
            }
        }
        None
    }

    pub(crate) fn launch_java(
        &self,
        settings: &Config,
        profile: &Profile,
        selection: Selection<'_>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Java, String> {
        self.select_java(settings, profile, selection, cancelled, |path| {
            check(self, path, &[], cancelled).map_err(|e| format!("Could not start java! {e}"))
        })
    }

    pub(super) fn launch_runtime(
        &self,
        profile: &Profile,
        update: bool,
        offline: bool,
        cancelled: &dyn Fn() -> bool,
        report: &dyn Fn(&str, &str),
        mut install: impl FnMut(&serde_json::Value, bool) -> Result<AutomaticRuntime, String>,
    ) -> Result<Option<PathBuf>, String> {
        let _guard = loop {
            if cancelled() || self.stopping() {
                return Err("Aborted".into());
            }
            if let Ok(guard) = self.runtime.installation.try_lock() {
                break guard;
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        let (name, platform) = runtime_target(profile);
        let path = self.java_dir()?.join(name.as_ref()).join(JAVA_BIN);
        let present = executable(&path);
        if offline || (present && (!update || self.game_process_active())) {
            return Ok(present.then_some(path));
        }
        if profile.majors.is_empty() || platform.is_empty() {
            return Ok(present.then_some(path));
        }
        let refresh = self.stale_metadata_list(MOJANG);
        let available = match self.metadata_list_cancellable(MOJANG, refresh, cancelled) {
            Ok(index) => super::majors(&index),
            Err(_) if cancelled() || self.stopping() => return Err("Aborted".into()),
            Err(error) if present => {
                self.take_launch_failure();
                report(
                    "WARNING",
                    &format!("Unable to check for Java updates. {error}"),
                );
                return Ok(Some(path));
            }
            Err(error) => return Err(format!("Could not load the Java runtime list. {error}")),
        };
        let mut failure = None;
        let mut lookup_failure = None;
        for major in &profile.majors {
            if cancelled() || self.stopping() {
                return Err("Aborted".into());
            }
            if !available.contains(major) {
                continue;
            }
            let list = match self.metadata_version_cancellable(
                MOJANG,
                &format!("java{major}"),
                false,
                cancelled,
            ) {
                Ok(list) if list["runtimes"].is_array() => list,
                _ => {
                    self.take_launch_failure();
                    lookup_failure.get_or_insert(*major);
                    continue;
                }
            };
            if let Some(runtime) =
                super::install::automatic_build(&list, &profile.java_name, platform)
            {
                let mut runtime = std::borrow::Cow::Borrowed(runtime);
                if name != profile.java_name {
                    runtime.to_mut()["name"] = name.as_ref().into();
                }
                match install(&runtime, present)? {
                    AutomaticRuntime::Ready(path) => return Ok(Some(path)),
                    AutomaticRuntime::DownloadFailed(reason) => {
                        let details = self.take_launch_failure();
                        failure.get_or_insert((reason, details));
                    }
                }
            }
        }
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        if let Some((error, details)) = failure {
            if !present {
                if let Some(slot) = &self.launch_failure {
                    *slot.lock().unwrap() = details;
                }
                return Err(format!("Could not download Java. {error}"));
            }
            report(
                "WARNING",
                &format!("Unable to update Java. Using the installed runtime. {error}"),
            );
        } else if present && let Some(major) = lookup_failure {
            report(
                "WARNING",
                &format!(
                    "Unable to check for Java updates. Could not load the Java {major} runtime list."
                ),
            );
        } else if !present {
            report(
                "WARNING",
                "No compatible Java version was found. Using the default one.",
            );
        }
        Ok(present.then_some(path))
    }

    pub(super) fn select_java(
        &self,
        settings: &Config,
        profile: &Profile,
        selection: Selection<'_>,
        cancelled: &(dyn Fn() -> bool + Sync),
        mut probe: impl FnMut(&Path) -> Result<Java, String>,
    ) -> Result<Java, String> {
        let Selection {
            override_path,
            preferred_path,
            offline,
            report,
        } = selection;
        let global = self.effective_global()?;
        let manual_override =
            flag(settings, "OverrideJavaLocation") && !flag(settings, "AutomaticJava");
        let update = flag(&global, "AutomaticJavaDownload")
            && flag(&global, "AutomaticJavaUpdate")
            && !manual_override
            && !offline
            && super::install::automatic_hash(&global, &runtime_target(profile).0).is_some();
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        let mut selected = self.resolve_java(setting(settings, "JavaPath"));
        let mut fallback = None;
        let preferred = self::preferred_path(settings, preferred_path);
        if !override_path.is_empty() {
            selected = self.resolve_java(override_path);
        } else if flag(&global, "AutomaticJavaSwitch")
            && (update
                || !flag(settings, "OverrideJavaLocation")
                || selected.is_none()
                || preferred.is_some())
        {
            if let Some(pinned) = self.pinned_java(&global, &profile.majors, report) {
                selected = Some(pinned);
            } else {
                if let Some(path) = preferred {
                    let result = probe(path);
                    if cancelled() || self.stopping() {
                        return Err("Aborted".into());
                    }
                    match result {
                        Ok(java) => {
                            if (profile.majors.is_empty() || profile.majors.contains(&java.major()))
                                && java.supports_natives(profile)
                            {
                                java.verify(settings, profile, report)?;
                                return Ok(java);
                            }
                            report(
                                "LAUNCHER",
                                "The preferred Java runtime is incompatible with this instance. Trying automatic Java selection.",
                            );
                            if selected.is_none() {
                                selected = Some(path.to_owned());
                                fallback = Some(java);
                            }
                        }
                        Err(_) => report(
                            "WARNING",
                            "The preferred Java runtime could not start. Trying automatic Java selection.",
                        ),
                    }
                }
                if flag(&global, "AutomaticJavaDownload") {
                    if super::safe_id(&profile.java_name)
                        && let Some(path) = self.launch_runtime(
                            profile,
                            update,
                            offline,
                            cancelled,
                            report,
                            |runtime, present| {
                                self.automatic_runtime(runtime, present, cancelled, |path| {
                                    let java = probe(path).map_err(|_| "The downloaded Java runtime failed its startup check.")?;
                                    if !profile.majors.contains(&java.major())
                                        || runtime["version"]["major"].as_u64().is_some_and(|major| major != java.major())
                                    {
                                        return Err("The downloaded Java runtime has an unexpected major version.".into());
                                    }
                                    if !java.supports_natives(profile) {
                                        return Err("The downloaded Java runtime lacks support for this instance's Windows native libraries.".into());
                                    }
                                    Ok(())
                                })
                            },
                        )?
                    {
                        selected = Some(path);
                    }
                } else if !profile.majors.is_empty() {
                    if let Some(java) = self.probe_java(false, cancelled)?.into_iter().find(|j| {
                        profile.majors.contains(&j.major()) && j.supports_natives(profile)
                    }) {
                        java.verify(settings, profile, report)?;
                        return Ok(java);
                    }
                    report(
                        "WARNING",
                        "No compatible Java version was found. Using the default one.",
                    );
                }
            }
        } else if let Some(path) = preferred {
            selected = Some(path.to_owned());
        }
        if cancelled() || self.stopping() {
            return Err("Aborted".into());
        }
        let path =
            selected.ok_or("Java path is not valid. Select an executable in Java settings.")?;
        let java = match fallback {
            Some(java) if java.path == path => java,
            _ => probe(&path)?,
        };
        java.verify(settings, profile, report)?;
        Ok(java)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use serde_json::json;

    #[test]
    #[cfg(windows)]
    fn windows_preferred_java_uses_compatible_managed_runtime_offline() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home.clone()).unwrap();
        let preferred = home.join("preferred").join(JAVA_BIN);
        for (major, legacy) in [(8, true), (17, true), (21, false)] {
            let profile = Profile {
                components: if legacy {
                    vec![
                        serde_json::json!({"libraries":[{"name":"org.lwjgl:lwjgl:3.2.2:natives-windows"}]}),
                    ]
                } else {
                    Vec::new()
                },
                minecraft: serde_json::json!({}),
                majors: vec![major],
                java_name: format!("runtime-{major}"),
            };
            let (name, platform) = runtime_target(&profile);
            if legacy && cfg!(target_arch = "aarch64") {
                assert_eq!(platform, "windows-x64");
                assert!(name.ends_with("-windows-x64"));
            }
            let managed = engine
                .java_dir()
                .unwrap()
                .join(name.as_ref())
                .join(JAVA_BIN);
            for path in [&preferred, &managed] {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, b"fixture").unwrap();
            }
            let select = |profile: &Profile, explicit: &str, preferred_arch: &str| {
                engine.select_java(
                    &Config::new(),
                    profile,
                    Selection {
                        override_path: explicit,
                        preferred_path: Some(&preferred),
                        offline: true,
                        report: &|_, _| {},
                    },
                    &|| false,
                    |path| {
                        let is_preferred = path == preferred;
                        Ok(Java {
                            path: path.to_owned(),
                            version: if is_preferred && major == 21 {
                                "17".into()
                            } else {
                                major.to_string()
                            },
                            arch: if is_preferred {
                                preferred_arch
                            } else {
                                "amd64"
                            }
                            .into(),
                            runtime_home: None,
                            vendor: String::new(),
                            warnings: String::new(),
                        })
                    },
                )
            };
            let explicit = preferred.to_str().unwrap();
            assert_eq!(select(&profile, "", "aarch64").unwrap().path, managed);
            assert!(select(&profile, explicit, "aarch64").is_err());
            if legacy {
                for arch in ["x86", "i386", "i586", "i686"] {
                    assert_eq!(select(&profile, "", arch).unwrap().path, managed);
                    let error = select(&profile, explicit, arch).err().unwrap();
                    assert!(error.contains("Windows x86") && error.contains("x64 Java"));
                }
                let mut profile = profile;
                profile.components[0] = serde_json::json!({"libraries":[
                    {"name":"org.lwjgl:lwjgl:3.2.2","natives":{"windows":"natives-windows-x64"}}
                ]});
                assert_eq!(select(&profile, "", "x86").unwrap().path, managed);
                assert!(select(&profile, explicit, "x86").is_err());
                profile.components[0]["+libraries"] = serde_json::json!([
                    {"name":"org.lwjgl:lwjgl:3.2.2:natives-windows-x86"}
                ]);
                assert_eq!(select(&profile, "", "x86").unwrap().path, preferred);
                profile.components[0] = serde_json::json!({"libraries":[
                    {"name":"org.lwjgl.lwjgl:lwjgl-platform:2.9.4","natives":{"windows":"natives-windows-${arch}"}}
                ]});
                assert_eq!(select(&profile, explicit, "i386").unwrap().path, preferred);
            }
        }
    }

    #[test]
    #[cfg(windows)]
    fn windows_environment_strips_mixed_case_java_overrides() {
        let clean = strip_launcher_environment(BTreeMap::from([
            ("Java_Tool_Options".into(), "override".into()),
            ("Launcher_Path".into(), "private".into()),
            ("Path".into(), "keep".into()),
        ]));
        assert_eq!(clean, BTreeMap::from([("PATH".into(), "keep".into())]));
    }

    #[test]
    #[cfg(windows)]
    fn windows_managed_java_uses_exe_suffix() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("jdk/bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("java"), b"wrong").unwrap();
        fs::write(bin.join("java.exe"), b"fixture").unwrap();
        assert_eq!(managed_candidates(root.path()), vec![bin.join("java.exe")]);
    }

    #[test]
    fn standalone_helpers_ignore_unrelated_parent_resources() {
        let temp = tempfile::tempdir().unwrap();
        let standalone = temp.path().join("standalone");
        let bundle = temp.path().join("SheepLauncher.app/Contents");
        for dir in [
            temp.path().join("Resources/jars"),
            standalone.join("jars"),
            bundle.join("Resources/jars"),
            bundle.join("MacOS/jars"),
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        for name in ["JavaCheck.jar", "NewLaunch.jar", "NewLaunchLegacy.jar"] {
            fs::write(temp.path().join("Resources/jars").join(name), b"outside").unwrap();
            assert!(find_jar(&standalone, name).is_err());
            let local = standalone.join("jars").join(name);
            fs::write(&local, b"local").unwrap();
            assert_eq!(find_jar(&standalone, name).unwrap(), local);
            let resource = bundle.join("Resources/jars").join(name);
            fs::write(&resource, b"bundle").unwrap();
            fs::write(bundle.join("MacOS/jars").join(name), b"other").unwrap();
            assert_eq!(find_jar(&bundle.join("MacOS"), name).unwrap(), resource);
        }
    }

    #[test]
    fn launch_environment_drops_launcher_overrides_and_preserves_user_search_paths() {
        let vars = strip_launcher_environment(BTreeMap::from([
            (
                "QT_PLUGIN_PATH".into(),
                std::env::join_paths(["first", "launcher", "last", "launcher"]).unwrap(),
            ),
            ("LAUNCHER_QT_PLUGIN_PATH".into(), "launcher".into()),
            ("LAUNCHER_INTERNAL".into(), "removed".into()),
            ("JAVA_TOOL_OPTIONS".into(), "removed".into()),
            ("JAVA_HOME".into(), "removed".into()),
            ("LANG".into(), "en_US.UTF-8".into()),
        ]));
        assert_eq!(
            vars,
            BTreeMap::from([
                (
                    "QT_PLUGIN_PATH".into(),
                    std::env::join_paths(["first", "last", "launcher"]).unwrap()
                ),
                ("LANG".into(), "en_US.UTF-8".into())
            ])
        );
    }

    #[test]
    fn concurrent_detection_skips_failed_probes_and_returns_sorted_results() {
        let candidates = ["21", "invalid", "17", "8"].map(PathBuf::from).to_vec();
        let parallel = std::sync::Barrier::new(2);
        let started = std::sync::atomic::AtomicUsize::new(0);
        let probe = |path: &Path, _: &dyn Fn() -> bool| {
            if started.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 2 {
                parallel.wait();
            }
            let version = path.to_str().unwrap();
            if version == "invalid" {
                return Err("Failed".into());
            }
            Ok(Java {
                path: path.to_owned(),
                version: version.into(),
                arch: "aarch64".into(),
                vendor: "Synthetic".into(),
                runtime_home: None,
                warnings: String::new(),
            })
        };
        let detected = probe_candidates(candidates.clone(), 2, &|| false, probe).unwrap();
        assert_eq!(
            detected.iter().map(Java::major).collect::<Vec<_>>(),
            [8, 17, 21]
        );
        assert!(probe_candidates(candidates, 2, &|| true, probe).is_err());
        assert_eq!(started.load(std::sync::atomic::Ordering::Relaxed), 4);
    }

    #[test]
    fn detection_orders_java_prereleases_naturally_and_ignores_build_suffixes() {
        let mut releases = [
            ("jdk3", "21+35"),
            ("jdk10", "21-ea10"),
            ("jdk1", "21-ea9"),
            ("jdk11", "21"),
            ("jdk2", "21-ea+26"),
            ("jdk9", "21.0.1+12-LTS"),
            ("jdk4", "21.0.1"),
        ]
        .map(|(dir, version)| Java {
            path: dir.into(),
            version: version.into(),
            arch: "aarch64".into(),
            vendor: "Synthetic".into(),
            runtime_home: None,
            warnings: String::new(),
        });
        sort_detected(&mut releases);
        assert_eq!(
            releases.map(|java| java.path),
            ["jdk2", "jdk1", "jdk10", "jdk3", "jdk11", "jdk4", "jdk9"].map(PathBuf::from)
        );
    }

    #[test]
    fn equal_versions_prefer_natural_path_order() {
        let mut releases = ["JDK10", "jdk2", "jdk1"].map(|dir| Java {
            path: PathBuf::from(dir).join("bin/java"),
            version: "17.0.12".into(),
            arch: "aarch64".into(),
            vendor: "Synthetic".into(),
            runtime_home: None,
            warnings: String::new(),
        });
        sort_detected(&mut releases);
        assert_eq!(
            releases.map(|item| item.path),
            ["jdk1", "jdk2", "JDK10"].map(|dir| PathBuf::from(dir).join("bin/java"))
        );
    }

    #[test]
    fn mixed_java_probe_versions_keep_a_consistent_order() {
        let versions = ["1.8.0_432", "C17", "A21", "Alpha", "B", "unknown"];
        for (i, a) in versions.iter().enumerate() {
            for (j, b) in versions.iter().enumerate() {
                assert_eq!(compare_versions(a, b), i.cmp(&j), "{a} vs {b}");
            }
        }
    }

    #[test]
    fn versions_normalize_legacy_majors_and_prefer_stable_releases() {
        let mut versions =
            ["1.8.0_432", "8.0.433", "21-ea+7", "21", "17.0.12", "17.0.9"].map(|version| Java {
                version: version.into(),
                path: PathBuf::from("fixture"),
                arch: "aarch64".into(),
                vendor: "Synthetic".into(),
                runtime_home: None,
                warnings: String::new(),
            });
        sort_detected(&mut versions);
        assert_eq!(
            versions.map(|java| java.version),
            ["1.8.0_432", "8.0.433", "17.0.9", "17.0.12", "21-ea+7", "21"]
        );
    }

    #[test]
    fn java_manager_directories_honor_alternate_roots_and_ignore_empty_values() {
        let home = Path::new("home");
        assert_eq!(
            manager_root(home, ".sdkman", Some("alternate".into())),
            Path::new("alternate")
        );
        assert_eq!(
            manager_root(home, ".asdf", Some("".into())),
            home.join(".asdf")
        );
        assert_eq!(manager_root(home, ".sdkman", None), home.join(".sdkman"));
    }

    #[test]
    #[cfg(unix)]
    fn pins_follow_compatible_major_order_and_skip_missing_paths() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        for name in ["first", "second"] {
            let path = engine.data.join(name);
            fs::write(&path, b"synthetic").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let global = Config::from([(
            "PinnedJavaPaths".into(),
            json!({"8":"./missing","17":"./first","21":"./second"}).to_string(),
        )]);
        let warnings = std::cell::RefCell::new(Vec::new());
        let report = |level: &str, message: &str| {
            assert_eq!(level, "WARNING");
            warnings.borrow_mut().push(message.to_owned());
        };
        assert_eq!(
            engine.pinned_java(&global, &[8, 21, 17], &report),
            Some(engine.data.join("second"))
        );
        assert_eq!(
            engine.pinned_java(&global, &[17, 21], &report),
            Some(engine.data.join("first"))
        );
        assert_eq!(warnings.borrow().len(), 1);
        assert!(warnings.borrow()[0].contains("Java 8"));
        assert!(!warnings.borrow()[0].contains("missing"));
        assert!(engine.pinned_java(&global, &[8, 25], &report).is_none());
        assert_eq!(warnings.borrow().len(), 2);
    }

    #[test]
    #[cfg(unix)]
    fn shutdown_reaps_java_checker_before_releasing_the_launcher() {
        let root = tempfile::tempdir().unwrap();
        let (engine, _) = Engine::open(root.path().join("data"), root.path().into()).unwrap();
        let marker = root.path().join("started");
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", r#"echo $$ > "$1"; exec /bin/sleep 30"#, "fixture"])
            .arg(&marker)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let worker = engine.clone();
        let check = std::thread::spawn(move || run_checker(&worker, cmd, &|| false));
        let start = Instant::now();
        let pid = loop {
            if let Some(pid) = fs::read_to_string(&marker)
                .ok()
                .and_then(|s| s.trim().parse::<i32>().ok())
            {
                break pid;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(*engine.staging.workers.lock().unwrap(), 1);
        engine.shutdown();
        assert_eq!(
            rustix::process::test_kill_process(rustix::process::Pid::from_raw(pid).unwrap()),
            Err(rustix::io::Errno::SRCH)
        );
        assert_eq!(check.join().unwrap().unwrap_err(), "Aborted");
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    #[cfg(unix)]
    fn checker_cancellation_covers_inherited_pipes_after_the_parent_exits() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "sleep 5 & exit 0"])
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let root = tempfile::tempdir().unwrap();
        let (engine, _) = Engine::open(root.path().join("data"), root.path().into()).unwrap();
        let start = Instant::now();
        let result = run_checker(&engine, cmd, &|| {
            start.elapsed() >= Duration::from_millis(100)
        });
        assert_eq!(result.unwrap_err(), "Aborted");
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}

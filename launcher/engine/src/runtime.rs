use crate::metadata::{array, document, text};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{Config, Engine, Reply, write_config};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

pub(crate) mod hashes;
mod install;
pub(crate) mod java;
#[cfg(all(test, unix))]
mod tests;
use crate::command::split_args;
pub(crate) use java::Java;

#[derive(Debug)]
pub struct JavaRuntimes {
    pub paths: Vec<PathBuf>,
    pub selected: String,
    pub pinnable: Vec<u32>,
    pub metadata_loaded: bool,
}

#[derive(Clone, Debug)]
pub struct JavaInstallation {
    pub path: String,
    pub version: String,
    pub major: u32,
    pub architecture: String,
    pub is_64_bit: bool,
    removal: Option<ManagedJava>,
}

impl JavaInstallation {
    pub fn removable(&self) -> bool {
        self.removal.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ManagedJava {
    id: String,
    executable: PathBuf,
    root_identity: (u64, u64),
    folder_identity: (u64, u64),
    file_identity: (u64, u64),
    changed: (i64, i64),
}

#[derive(Clone, Debug)]
pub struct JavaDownloadRequest {
    pub provider: String,
    pub major: u32,
    pub id: String,
}

pub type JavaDownloadResult = Reply<Option<PathBuf>>;

pub struct JavaSelection {
    pub path: String,
    pub preserve_automatic: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct JavaTest {
    pub path: String,
    pub args: String,
    pub min_memory: u64,
    pub max_memory: u64,
}

pub struct JavaTestResult {
    pub vendor: String,
    pub version: String,
    pub architecture: String,
    pub warnings: String,
}

pub struct JavaCatalogRequest {
    pub provider: Option<String>,
    pub refresh: bool,
}

#[derive(Default)]
pub struct JavaCatalog {
    pub providers: &'static [JavaProvider],
    pub provider: Option<String>,
    pub majors: Vec<u32>,
    pub recommended: Option<Vec<u32>>,
    pub pinnable: Option<Vec<u32>>,
    pub error: Option<String>,
    pub downloads: Vec<JavaBuild>,
}

pub struct JavaProvider {
    pub id: &'static str,
    pub key: &'static str,
    pub name: &'static str,
}

pub struct JavaBuildRequest {
    pub provider: String,
    pub major: u32,
    pub refresh: bool,
}

pub struct JavaBuild {
    pub id: String,
    pub name: String,
    pub version: String,
    pub package_type: String,
    pub released: String,
}

const MOJANG: &str = "net.minecraft.java";
const PROVIDERS: &[JavaProvider] = &[
    JavaProvider {
        id: MOJANG,
        key: "mojang",
        name: "Mojang",
    },
    JavaProvider {
        id: "net.adoptium.java",
        key: "adoptium",
        name: "Adoptium",
    },
    JavaProvider {
        id: "com.azul.java",
        key: "azul",
        name: "Azul Zulu",
    },
    JavaProvider {
        id: "com.ibm.java",
        key: "ibm",
        name: "IBM Semeru Open",
    },
];

#[derive(Default)]
pub(crate) struct RuntimeState {
    generation: AtomicU64,
    active: Mutex<Option<JavaDownload>>,
    #[cfg(test)]
    queue_pause: Mutex<()>,
    installation: Mutex<()>,
}

#[derive(Clone)]
pub struct JavaDownload(Arc<Mutex<DownloadPhase>>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum DownloadPhase {
    Active,
    Cancelled,
    Publishing,
    Complete,
}

impl JavaDownload {
    pub fn cancel(&self) -> bool {
        let mut phase = self.0.lock().unwrap();
        if *phase != DownloadPhase::Active {
            return false;
        }
        *phase = DownloadPhase::Cancelled;
        true
    }

    fn cancelled(&self) -> bool {
        *self.0.lock().unwrap() == DownloadPhase::Cancelled
    }

    fn begin_publication(&self) -> Result<(), String> {
        let mut phase = self.0.lock().unwrap();
        if *phase != DownloadPhase::Active {
            return Err("Aborted".into());
        }
        *phase = DownloadPhase::Publishing;
        Ok(())
    }
}

fn known(provider: &str) -> bool {
    PROVIDERS.iter().any(|entry| entry.id == provider)
}
fn safe_id(id: &str) -> bool {
    crate::safe_name(id) && !id.starts_with('.')
}

fn majors(list: &Value) -> BTreeSet<u64> {
    array(&list["versions"])
        .iter()
        .filter_map(|item| text(&item["version"]).strip_prefix("java")?.parse().ok())
        .filter(|&major| major > 0)
        .collect()
}

fn pins(global: &Config) -> Value {
    global
        .get("PinnedJavaPaths")
        .and_then(|data| serde_json::from_str(data).ok())
        .unwrap_or_default()
}

fn pinnable(global: &Config, list: &Value) -> Vec<u32> {
    let mut values = majors(list);
    values.extend([8, 17, 21, 25]);
    if let Some(map) = pins(global).as_object() {
        values.extend(
            map.keys()
                .filter_map(|v| v.parse::<u64>().ok())
                .filter(|&n| n > 0),
        );
    }
    values
        .into_iter()
        .filter_map(|v| u32::try_from(v).ok())
        .collect()
}

pub(crate) fn setting<'a>(settings: &'a Config, key: &str) -> &'a str {
    settings.get(key).map(String::as_str).unwrap_or_default()
}

fn java_folder(config: &Config) -> &str {
    match setting(config, "JavaDir") {
        "" => "java",
        value => value,
    }
}

pub(crate) use crate::settings::flag;

fn directory_identity(path: &Path) -> Option<(u64, u64)> {
    #[cfg(windows)]
    let _pinned = crate::platform_fs::pin_directory(path).ok()?;
    let metadata = path.linked_snapshot().ok()?;
    let canonical = path.canonicalize().ok()?;
    #[cfg(windows)]
    let matches = dunce::simplified(&canonical) == dunce::simplified(path);
    #[cfg(unix)]
    let matches = canonical == path;
    if !metadata.is_dir() || !matches {
        return None;
    }
    Some((metadata.dev(), metadata.ino()))
}

#[cfg(all(test, windows))]
#[test]
fn windows_managed_directory_accepts_absolute_drive_paths_and_rejects_aliases() {
    let temp = tempfile::tempdir().unwrap();
    let canonical = temp.path().canonicalize().unwrap();
    let ordinary = dunce::simplified(&canonical);
    let id = directory_identity(&canonical).unwrap();
    assert_eq!(directory_identity(ordinary), Some(id));
    assert!(directory_identity(&ordinary.join("..")).is_none());
}

impl Engine {
    pub(crate) fn stop_java_download(&self) {
        if let Some(download) = self.runtime.active.lock().unwrap().as_ref() {
            download.cancel();
        }
    }

    pub(crate) fn managing_java(&self) -> bool {
        self.runtime.active.lock().unwrap().is_some()
    }

    pub(crate) fn java_dir(&self) -> Result<PathBuf, String> {
        let settings = self.global()?;
        Ok(self.data.join(java_folder(&settings)))
    }

    fn java_id(root: &Path, path: &Path) -> Option<String> {
        let root = root.canonicalize().ok()?;
        let path = path.canonicalize().ok()?;
        let id = path
            .strip_prefix(&root)
            .ok()?
            .components()
            .next()?
            .as_os_str()
            .to_str()?;
        let folder = root.join(id);
        (folder.is_dir() && !folder.is_symlink() && safe_id(id)).then(|| id.to_owned())
    }

    fn managed_java(&self, root: &Path, executable: &Path) -> Option<ManagedJava> {
        let id = Self::java_id(root, executable)?;
        let folder = root.join(&id);
        if !executable.starts_with(&folder) {
            return None;
        }
        if root != self.data.join("java")
            && !folder
                .join(".sheep-installed")
                .symlink_metadata()
                .is_ok_and(|m| m.is_file())
        {
            return None;
        }
        let file = executable.snapshot().ok()?;
        Some(ManagedJava {
            id,
            executable: executable.to_owned(),
            root_identity: directory_identity(root)?,
            folder_identity: directory_identity(&folder)?,
            file_identity: (file.dev(), file.ino()),
            changed: (file.ctime(), file.ctime_nsec()),
        })
    }

    pub async fn java(&self) -> Result<JavaRuntimes, String> {
        self.background(Self::java_runtimes).await
    }

    fn java_runtimes(&self) -> Result<JavaRuntimes, String> {
        let global = self.global()?;
        let configured = setting(&global, "JavaPath");
        let selected = self
            .resolve_executable(configured)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| configured.to_owned());
        let mut paths = self.java_candidates(false, &|| false)?;
        if !selected.is_empty() {
            paths.retain(|path| path != Path::new(&selected));
            paths.insert(0, PathBuf::from(&selected));
        }
        let metadata = document(&self.data.join("meta").join(MOJANG).join("index.json")).ok();
        Ok(JavaRuntimes {
            paths,
            selected,
            pinnable: pinnable(&global, metadata.as_ref().unwrap_or(&Value::Null)),
            metadata_loaded: metadata.is_some(),
        })
    }

    pub fn java_select(&self, selection: JavaSelection) -> Reply<()> {
        let path = selection.path.as_str();
        if self.any_running() {
            return Err("Stop active instances before changing Java".into());
        }
        let generation = self.runtime.generation.fetch_add(1, Ordering::AcqRel) + 1;
        let mut identity = None;
        let details = if path.is_empty() {
            None
        } else {
            if !Path::new(path).is_absolute() || !java::executable(Path::new(path)) {
                return Err("Select an executable Java binary using its absolute path.".into());
            }
            let before = Path::new(path).snapshot().map_err(|e| e.to_string())?;
            identity = Some((before.dev(), before.ino()));
            let checked = java::check(self, Path::new(path), &[], &|| false);
            if self.runtime.generation.load(Ordering::Acquire) != generation {
                return Err("A newer Java selection replaced this request.".into());
            }
            Some(checked.map_err(|_| "Sheep could not verify the selected Java binary.")?)
        };
        let _guard = self.runtime.installation.lock().unwrap();
        let _config_guard = self.library_mutation()?;
        if self.runtime.generation.load(Ordering::Acquire) != generation {
            return Err("A newer Java selection replaced this request.".into());
        }
        if self.any_running() {
            return Err("Stop active instances before changing Java".into());
        }
        if let Some(identity) = identity
            && (!java::executable(Path::new(path))
                || !Path::new(path)
                    .snapshot()
                    .is_ok_and(|m| (m.dev(), m.ino()) == identity))
        {
            return Err("The selected Java binary changed while it was being verified.".into());
        }
        let mut global = self.global()?;
        if path.is_empty() != setting(&global, "JavaPath").is_empty() {
            for (key, value) in crate::settings::automatic_java_defaults(&global) {
                global.insert_default(key.into(), || value.to_string());
            }
        }
        global.insert("JavaPath".into(), path.into());
        if !selection.preserve_automatic {
            global.insert("AutomaticJavaSwitch".into(), path.is_empty().to_string());
        }
        global.remove("JavaSignature");
        for key in [
            "JavaVersion",
            "JavaArchitecture",
            "JavaRealArchitecture",
            "JavaVendor",
        ] {
            global.remove(key);
        }
        if let Some(java) = details {
            global.insert("JavaVersion".into(), java.version.clone());
            global.insert(
                "JavaArchitecture".into(),
                if java.is_64bit() { "64" } else { "32" }.into(),
            );
            global.insert("JavaRealArchitecture".into(), java.arch);
            global.insert("JavaVendor".into(), java.vendor);
        }
        write_config(&self.data.join("sheeplauncher.cfg"), &global)?;
        Ok(())
    }

    pub fn settings_java_test(&self, request: JavaTest) -> Reply<()> {
        self.check_java(&request).map(|_| ())
    }

    fn check_java(&self, request: &JavaTest) -> Reply<Java> {
        let path = request.path.as_str();
        let args = request.args.as_str();
        let min = request.min_memory;
        let max = request.max_memory;
        if path.is_empty()
            || path.contains('\0')
            || args.contains('\0')
            || args.len() > 65536
            || min < 8
            || min > max
            || max > 1048576
        {
            return Err(
                "Enter a Java executable and valid minimum and maximum memory settings.".into(),
            );
        }
        let path = self
            .resolve_java(path)
            .ok_or("The selected Java executable could not be found.")?;
        java::validate_args(args)?;
        let mut args = split_args(args);
        args.push(format!("-Xms{min}m"));
        args.push(format!("-Xmx{max}m"));
        java::check(self, &path, &args, &|| false).map_err(|e| {
            let message = "The selected Java executable could not run with these settings.";
            if e.is_empty() {
                message.to_owned()
            } else {
                format!("{message}\n{e}")
            }
        })
    }

    pub fn java_test(&self, changes: crate::SettingsValues) -> Reply<JavaTestResult> {
        let preview = self.instance_settings_preview(&changes)?;
        let values = &preview.values;
        if text(&values["JavaPath"]).is_empty() {
            return Err("Select a Java executable before testing.".into());
        }
        let result = self.check_java(&JavaTest {
            path: text(&values["JavaPath"]).to_owned(),
            args: values["JvmArgs"]
                .as_str()
                .ok_or("Enter a Java executable and valid minimum and maximum memory settings.")?
                .to_owned(),
            min_memory: values["MinMemAlloc"].as_u64().unwrap_or_default(),
            max_memory: values["MaxMemAlloc"].as_u64().unwrap_or_default(),
        })?;
        Ok(JavaTestResult {
            version: result.version,
            architecture: result.arch,
            vendor: result.vendor,
            warnings: result.warnings,
        })
    }

    pub fn settings_java_detect(&self, _: ()) -> Reply<Vec<JavaInstallation>> {
        self.detect(false)
    }
    pub fn settings_java_installed(&self, _: ()) -> Reply<Vec<JavaInstallation>> {
        self.detect(true)
    }

    fn detect(&self, managed: bool) -> Reply<Vec<JavaInstallation>> {
        let mut rows = Vec::new();
        let root = self.java_dir()?;
        for java in self.probe_java(managed, &|| self.stopping())? {
            if managed && Self::java_id(&root, &java.path).is_none() {
                continue;
            }
            let (Some(path), Ok(major)) = (java.path.to_str(), java.major().try_into()) else {
                continue;
            };
            rows.push(JavaInstallation {
                path: path.to_owned(),
                major,
                is_64_bit: java.is_64bit(),
                version: java.version,
                architecture: java.arch,
                removal: if managed {
                    self.managed_java(&root, &java.path)
                } else {
                    None
                },
            });
        }
        Ok(rows)
    }

    pub fn settings_java_pinnable(&self, _: ()) -> Reply<Vec<u32>> {
        Ok(pinnable(
            &self.global()?,
            &self.metadata_list(MOJANG, false)?,
        ))
    }

    pub fn settings_java_catalog(&self, request: JavaCatalogRequest) -> Reply<JavaCatalog> {
        self.java_catalog(request, None)
    }

    pub fn instances_java_catalog(
        &self,
        (instance_id, request): (String, JavaCatalogRequest),
    ) -> Reply<JavaCatalog> {
        let path = self.instance(&instance_id)?;
        self.java_catalog(request, Some(&path))
    }

    fn java_catalog(
        &self,
        request: JavaCatalogRequest,
        instance: Option<&Path>,
    ) -> Reply<JavaCatalog> {
        let provider = request.provider.as_deref().unwrap_or(MOJANG);
        if !known(provider) {
            return Err("Select a supported Java download provider.".into());
        }
        let mut result = JavaCatalog {
            providers: PROVIDERS,
            provider: Some(provider.to_owned()),
            ..JavaCatalog::default()
        };
        let list = match self.metadata_list(provider, request.refresh) {
            Ok(list) => list,
            Err(error) => {
                result.error = Some(error);
                return Ok(result);
            }
        };
        let available = majors(&list);
        let mojang = if provider == MOJANG {
            Some(list.clone())
        } else if instance.is_none() {
            self.metadata_list(MOJANG, false).ok()
        } else {
            None
        };
        let recommended = if let Some(path) = instance {
            let version = self.local_profile(path).version;
            if version.is_empty() {
                Some(available.clone())
            } else {
                Some(version).and_then(|version| {
                    let patch = path.join("patches/net.minecraft.json");
                    let meta = if patch.is_file() {
                        document(&patch).ok()?
                    } else {
                        self.metadata_version("net.minecraft", &version, false)
                            .ok()?
                    };
                    let compatible = array(&meta["compatibleJavaMajors"]);
                    Some(if compatible.is_empty() {
                        available.clone()
                    } else {
                        compatible.iter().filter_map(Value::as_u64).collect()
                    })
                })
            }
        } else {
            mojang.as_ref().map(majors)
        };
        let major = |&value: &u64| u32::try_from(value).map_err(|error| error.to_string());
        result.majors = available.iter().map(major).collect::<Reply<_>>()?;
        if let Some(recommended) = recommended {
            result.recommended = Some(
                available
                    .intersection(&recommended)
                    .map(major)
                    .collect::<Reply<_>>()?,
            );
        }
        if instance.is_none() {
            result.pinnable = Some(pinnable(
                &self.global()?,
                mojang.as_ref().unwrap_or(&Value::Null),
            ));
        }
        Ok(result)
    }

    pub fn settings_java_remove(
        &self,
        java: JavaInstallation,
    ) -> Reply<(Vec<JavaInstallation>, Option<String>)> {
        let warning = self.remove_runtime(
            java.removal
                .as_ref()
                .ok_or("This installation cannot be removed.")?,
        )?;
        Ok((self.detect(true)?, warning))
    }

    fn remove_runtime(&self, expected: &ManagedJava) -> Result<Option<String>, String> {
        let _guard = self.runtime.installation.lock().unwrap();
        let _config_guard = self.library_mutation()?;
        if self.any_running() || self.managing_java() {
            return Err("Finish active Java operations and stop instances first".into());
        }
        const ERROR: &str =
            "The selected installation changed. Refresh Installations and try again.";
        let root = self.java_dir()?;
        if !safe_id(&expected.id)
            || !java::managed_candidates(&root).contains(&expected.executable)
            || self.managed_java(&root, &expected.executable).as_ref() != Some(expected)
        {
            return Err(ERROR.into());
        }
        let snapshot = install::runtime_tree(&root.join(&expected.id), &|| false)?;
        if self.managed_java(&root, &expected.executable).as_ref() != Some(expected) {
            return Err(ERROR.into());
        }
        self.retire_runtime(&root, expected, &snapshot)
    }

    fn retire_runtime(
        &self,
        root: &Path,
        expected: &ManagedJava,
        snapshot: &install::RuntimeTree,
    ) -> Result<Option<String>, String> {
        use crate::storage::documents::Directory;

        const ERROR: &str = "The selected Java installation could not be removed.";
        let directory = Directory::open(root, ERROR, ERROR)?;
        if directory_identity(root) != Some(expected.root_identity)
            || !directory.current_directory()
        {
            return Err(ERROR.into());
        }
        let name = &expected.id;
        let pending = format!(".sheep-java-remove-{}", uuid::Uuid::new_v4().simple());
        let path = root.join(&pending);
        let relocate = |from: &str, to: &str| {
            crate::platform_fs::rename_at(
                &directory.directory,
                from,
                &directory.directory,
                to,
                false,
            )
        };
        relocate(name, &pending).map_err(|_| ERROR)?;
        let owned = || {
            directory.current_directory()
                && directory_identity(&path) == Some(expected.folder_identity)
        };
        let unchanged =
            || owned() && install::runtime_tree(&path, &|| false).is_ok_and(|now| &now == snapshot);
        let retire = || {
            if !unchanged() || self.java_dir()? != root {
                return Err(ERROR.into());
            }
            self.save_runtime_hash(name, None, None)
        };
        if let Err(error) = retire() {
            if !owned() || relocate(&pending, name).is_err() {
                return Err(format!(
                    "{error} Check the managed Java folder for {pending}."
                ));
            }
            return Err(error);
        }
        if !unchanged() || fs::remove_dir_all(&path).is_err() {
            return Ok(Some(format!(
                "Java was removed, but some files remain. Check the managed Java folder for {pending}."
            )));
        }
        Ok(None)
    }
}

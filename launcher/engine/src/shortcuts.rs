use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{
    Config, Engine, Reply,
    library::{LockedInstance, filename, identity, matches_path, read_file, rename_exclusive},
    settings::canonical_account,
};
use image::DynamicImage;
#[cfg(not(windows))]
use image::{ImageFormat, RgbaImage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use uuid::Uuid;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
const EXTENSION: &str = "lnk";
#[cfg(not(windows))]
const EXTENSION: &str = "app";

const INVALID: &str = "A registered shortcut could not be verified. Remove its association before deleting this instance.";
const LOCATION: &str = "The shortcut destination must be a writable folder without symbolic links.";

pub struct ShortcutOptions {
    pub desktop: bool,
    pub applications: bool,
    pub worlds: Vec<ShortcutWorld>,
}

pub struct ShortcutWorld {
    pub name: String,
    pub folder: String,
}

pub enum ShortcutDestination {
    Desktop,
    Applications,
    Other(PathBuf),
}

pub enum ShortcutTarget {
    World(String),
    Server(String),
}

pub struct ShortcutRequest {
    pub instance_id: String,
    pub name: String,
    pub destination: ShortcutDestination,
    pub icon: Option<String>,
    pub quick_play: Option<ShortcutTarget>,
    pub profile_id: Option<String>,
}

pub(crate) fn registered(config: &Config) -> Result<Vec<Value>, String> {
    let Some(raw) = config.get("shortcuts").filter(|s| !s.is_empty()) else {
        return Ok(Vec::new());
    };
    let mut entries: Vec<Value> = serde_json::from_str(raw).map_err(|_| INVALID)?;
    if entries.iter().any(|entry| {
        !entry["filePath"].is_string()
            || !entry["name"].is_string()
            || !entry["target"].as_u64().is_some_and(|n| n <= 2)
    }) {
        return Err(INVALID.into());
    }
    entries.retain(|entry| {
        let path = Path::new(entry["filePath"].as_str().unwrap());
        !path.is_absolute()
            || path
                .extension()
                .is_none_or(|extension| extension != EXTENSION)
            || !path
                .linked_snapshot()
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    });
    Ok(entries)
}

#[cfg(not(windows))]
fn quote(value: &str) -> String {
    let mut text = String::from("\"");
    for c in value.chars() {
        if matches!(c, '\\' | '"' | '$' | '\x60') {
            text.push('\\');
        }
        text.push(c);
    }
    text.push('"');
    text
}

fn valid_text(value: &str, limit: usize) -> bool {
    !value.trim().is_empty()
        && value.encode_utf16().count() <= limit
        && !value.chars().any(char::is_control)
}

fn folder(path: &Path, create: bool) -> Option<PathBuf> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    #[cfg(windows)]
    let path = path.to_owned();
    #[cfg(not(windows))]
    let path = if path.starts_with("/tmp") || path.starts_with("/var") {
        Path::new("/private").join(path.strip_prefix("/").ok()?)
    } else {
        path.to_owned()
    };
    let existing = path.ancestors().find(|p| p.exists() || p.is_symlink())?;
    #[cfg(windows)]
    let _pin = crate::platform_fs::pin_directory(existing).ok()?;
    #[cfg(not(windows))]
    if existing.canonicalize().ok()?.as_path() != existing {
        return None;
    }
    if (!create && path != existing)
        || !existing.is_dir()
        || !crate::platform_fs::writable(&existing.snapshot().ok()?)
    {
        return None;
    }
    #[cfg(windows)]
    drop(_pin);
    Some(path)
}

#[cfg(not(windows))]
fn icns(image: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut records = Vec::new();
    for (size, tag) in [(128, b"ic07"), (256, b"ic08"), (512, b"ic09")] {
        let scaled = image.resize(size, size, image::imageops::FilterType::Lanczos3);
        let mut canvas = RgbaImage::new(size, size);
        let x = (size - scaled.width()) / 2;
        let y = (size - scaled.height()) / 2;
        image::imageops::overlay(&mut canvas, &scaled, i64::from(x), i64::from(y));
        let bytes = crate::icons::encode(&DynamicImage::ImageRgba8(canvas), ImageFormat::Png)?;
        records.extend_from_slice(tag);
        records.extend_from_slice(&(8 + bytes.len() as u32).to_be_bytes());
        records.extend_from_slice(&bytes);
    }
    let mut bytes = b"icns".to_vec();
    bytes.extend_from_slice(&(8 + records.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&records);
    Ok(bytes)
}

#[derive(PartialEq, Eq)]
pub(crate) struct ShortcutRevision {
    path: PathBuf,
    #[cfg(not(windows))]
    directory: (u64, u64),
    script: (u64, u64),
    digest: [u8; 32],
}

impl ShortcutRevision {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn verify_at(&self, path: &Path) -> Reply<()> {
        let (current, _) = OwnedShortcut::capture(path)?;
        if current.revision_at(&self.path)? != *self {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

pub(crate) struct OwnedShortcut {
    path: PathBuf,
    #[cfg(not(windows))]
    directory: fs::File,
    #[cfg(windows)]
    icon: Option<tempfile::TempPath>,
    script: fs::File,
    digest: [u8; 32],
}

impl OwnedShortcut {
    fn capture(path: &Path) -> Reply<(Self, Vec<u8>)> {
        #[cfg(not(windows))]
        let directory = crate::platform_fs::open_directory(path).map_err(|_| INVALID)?;
        #[cfg(not(windows))]
        let script_path = path.join("Contents/MacOS/Run.command");
        #[cfg(not(windows))]
        if script_path.canonicalize().ok().as_ref() != Some(&script_path)
            || !matches_path(&directory, path)
        {
            return Err(INVALID.into());
        }
        #[cfg(windows)]
        let script_path = path.to_owned();
        const LIMIT: u64 = 64 * 1024;
        let script = read_file(&script_path, LIMIT).map_err(|_| INVALID)?;
        let mut bytes = Vec::new();
        (&script)
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| INVALID)?;
        let metadata = script.snapshot().map_err(|_| INVALID)?;
        if metadata.nlink() != 1
            || bytes.len() as u64 > LIMIT
            || metadata.len() != bytes.len() as u64
            || !matches_path(&script, &script_path)
        {
            return Err(INVALID.into());
        }
        #[cfg(not(windows))]
        std::str::from_utf8(&bytes).map_err(|_| INVALID)?;
        Ok((
            Self {
                path: path.to_owned(),
                #[cfg(not(windows))]
                directory,
                #[cfg(windows)]
                icon: None,
                script,
                digest: Sha256::digest(&bytes).into(),
            },
            bytes,
        ))
    }

    fn revision_at(&self, path: &Path) -> Reply<ShortcutRevision> {
        let file_id = |file: &fs::File| {
            file.snapshot()
                .map(|meta| identity(&meta))
                .map_err(|_| INVALID)
        };
        Ok(ShortcutRevision {
            path: path.to_owned(),
            #[cfg(not(windows))]
            directory: file_id(&self.directory)?,
            script: file_id(&self.script)?,
            digest: self.digest,
        })
    }

    fn verify_at(&self, path: &Path) -> Reply<ShortcutRevision> {
        let expected = self.revision_at(path)?;
        expected.verify_at(path)?;
        Ok(expected)
    }

    pub(crate) fn verified_revision(&self) -> Reply<ShortcutRevision> {
        self.verify_at(&self.path)
    }

    pub(crate) fn verified_path(&self) -> Reply<&Path> {
        self.verified_revision()?;
        Ok(&self.path)
    }

    pub(crate) fn remove(self) -> Reply<()> {
        let path = self.verified_path()?;
        let staged = path.with_file_name(format!(".sheep-shortcut-{}", Uuid::new_v4()));
        rename_exclusive(path, &staged)?;
        let result = self.verify_at(&staged).and_then(|_| {
            #[cfg(windows)]
            let removed = fs::remove_file(&staged);
            #[cfg(not(windows))]
            let removed = fs::remove_dir_all(&staged);
            removed.map_err(|error| error.to_string())
        });
        if let Err(error) = result {
            rename_exclusive(&staged, path).map_err(|_| {
                format!("Could not restore the shortcut from {}.", staged.display())
            })?;
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(not(windows))]
fn bundle(
    parent: &Path,
    name: &str,
    executable: &Path,
    args: &[String],
    image: &DynamicImage,
) -> Reply<OwnedShortcut> {
    let invalid = "The shortcut name cannot be used as a macOS application filename.";
    let mut file = filename(name, '_');
    if file.to_ascii_lowercase().ends_with(".app") {
        file.truncate(file.len() - 4);
    }
    if matches!(file.as_str(), "" | "." | "..") || file.len() > 251 {
        return Err(invalid.into());
    }
    let destination = parent.join(format!("{file}.app"));
    let temp = tempfile::tempdir_in(parent)
        .map_err(|_| "Could not stage the shortcut in the destination directory.")?;
    let contents = temp.path().join("Contents");
    let script = contents.join("MacOS/Run.command");
    fs::create_dir_all(contents.join("MacOS")).map_err(|e| e.to_string())?;
    fs::create_dir_all(contents.join("Resources")).map_err(|e| e.to_string())?;
    let target = executable
        .to_str()
        .ok_or("Could not locate the Sheep Launcher executable or its data directory.")?;
    let args = args
        .iter()
        .map(|arg| quote(arg))
        .collect::<Vec<_>>()
        .join(" ");
    let command = format!("#!/bin/bash\nexec {} {args}\n", quote(target));
    fs::write(&script, &command).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    fs::write(contents.join("Resources/Icon.icns"), icns(image)?).map_err(|e| e.to_string())?;
    let escaped = name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let identifier = Uuid::new_v4();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Run.command</string>
<key>CFBundleIconFile</key><string>Icon.icns</string>
<key>CFBundleName</key><string>{escaped}</string>
<key>CFBundleIdentifier</key><string>local.sheeplauncher.SheepLauncher.shortcut.{identifier}</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>CFBundleVersion</key><string>1.0</string>
</dict></plist>"#
    );
    fs::write(contents.join("Info.plist"), plist).map_err(|e| e.to_string())?;
    let (mut owned, actual) = OwnedShortcut::capture(temp.path())?;
    if actual != command.as_bytes() {
        return Err(INVALID.into());
    }
    rename_exclusive(temp.path(), &destination).map_err(|_| {
        if destination.exists() || destination.is_symlink() {
            "An item with this shortcut's name already exists in the destination directory."
        } else {
            "Could not publish the shortcut in the destination directory."
        }
    })?;
    let _ = temp.keep();
    owned.path = destination;
    Ok(owned)
}

impl Engine {
    pub(crate) fn owned_shortcuts(&self, config: &Config) -> Reply<Vec<OwnedShortcut>> {
        let mut paths = Vec::<OwnedShortcut>::new();
        for entry in registered(config)? {
            let path = PathBuf::from(entry["filePath"].as_str().ok_or(INVALID)?);
            let uuid = config
                .get("uuid")
                .filter(|s| !s.is_empty())
                .ok_or(INVALID)?;
            if !path.is_absolute()
                || path.extension().and_then(|v| v.to_str()) != Some(EXTENSION)
                || paths.iter().any(|item| item.path == path)
            {
                return Err(INVALID.into());
            }
            let (owned, _bytes) = OwnedShortcut::capture(&path)?;
            #[cfg(windows)]
            {
                let fingerprint = owned.fingerprint(uuid, &self.data)?;
                if entry["fingerprint"].as_str() != Some(&fingerprint) {
                    return Err(INVALID.into());
                }
            }
            #[cfg(not(windows))]
            {
                let text = std::str::from_utf8(&_bytes).map_err(|_| INVALID)?;
                let command = text.strip_prefix("#!/bin/bash\n").ok_or(INVALID)?;
                let command = command.strip_prefix("exec ").unwrap_or(command);
                let command = command.strip_prefix('"').ok_or(INVALID)?;
                let mut escaped = false;
                let mut end = None;
                for (i, c) in command.char_indices() {
                    if matches!(c, '\n' | '\r') {
                        return Err(INVALID.into());
                    }
                    if escaped {
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        end = Some(i + 1);
                        break;
                    }
                }
                let args = &command[end.ok_or(INVALID)?..];
                let start = format!(" \"--launch\" {} ", quote(uuid));
                let finish = format!(" \"--data\" {}\n", quote(&self.data.to_string_lossy()));
                if !args.starts_with(&start)
                    || !args.ends_with(&finish)
                    || args.trim_end().contains('\n')
                {
                    return Err(INVALID.into());
                }
            }
            paths.push(owned);
        }
        Ok(paths)
    }

    fn shortcut_worlds(&self, id: &str, path: &Path) -> Reply<Vec<ShortcutWorld>> {
        if !self.local_profile(path).quick_play() {
            return Ok(Vec::new());
        }
        let listing = self.content_for(id, &crate::content::ContentFolder::Worlds)?;
        Ok(listing
            .items
            .into_iter()
            .filter(|world| valid_text(&world.id, 255))
            .map(|world| ShortcutWorld {
                name: world.name,
                folder: world.id,
            })
            .collect())
    }

    fn desktop_folder(&self) -> Option<PathBuf> {
        #[cfg(windows)]
        return windows::desktop();
        #[cfg(not(windows))]
        Some(self.home.join("Desktop"))
    }

    fn applications_folder(&self) -> Option<PathBuf> {
        #[cfg(windows)]
        let base = windows::programs()?;
        #[cfg(not(windows))]
        let base = self.home.join("Applications");
        Some(base.join("Sheep Launcher Instances"))
    }

    pub fn instances_shortcut_options(&self, instance_id: String) -> Reply<ShortcutOptions> {
        if !cfg!(any(target_os = "macos", windows)) {
            return Err("Instance shortcuts are supported on macOS and Windows.".into());
        }
        let instance = self.locked_instance(&instance_id)?;
        let worlds = self
            .shortcut_worlds(&instance_id, &instance.path)
            .unwrap_or_default();
        Ok(ShortcutOptions {
            desktop: self
                .desktop_folder()
                .and_then(|path| folder(&path, false))
                .is_some(),
            applications: self
                .applications_folder()
                .and_then(|path| folder(&path, true))
                .is_some(),
            worlds,
        })
    }

    pub fn instances_shortcut(&self, request: ShortcutRequest) -> Reply<PathBuf> {
        if !cfg!(any(target_os = "macos", windows)) {
            return Err("Instance shortcuts are supported on macOS and Windows.".into());
        }
        let id = request.instance_id.as_str();
        let _guard = self.library_mutation()?;
        let instance = self.locked_instance(id)?;
        let uuid = instance
            .config
            .get("uuid")
            .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("The instance has an invalid shortcut ID.")?;
        self.check_shortcut_uuid(&instance.path, uuid)?;
        let name = request.name.trim();
        if !valid_text(&request.name, 128) || matches!(name, "." | "..") {
            return Err("Enter a shortcut name of up to 128 characters.".into());
        }
        let (target, directory) = match request.destination {
            ShortcutDestination::Desktop => (0, self.desktop_folder().ok_or(LOCATION)?),
            ShortcutDestination::Applications => (1, self.applications_folder().ok_or(LOCATION)?),
            ShortcutDestination::Other(path) => (2, path),
        };
        let directory = folder(&directory, target == 1)
            .filter(|path| path.to_str().is_some())
            .ok_or(LOCATION)?;
        let error = "Could not locate the Sheep Launcher executable or its data directory.";
        let executable = std::env::current_exe()
            .ok()
            .filter(|p| p.is_absolute())
            .and_then(|p| p.canonicalize().ok())
            .filter(|p| {
                crate::platform_fs::executable(p) && !p.to_string_lossy().contains(['\r', '\n'])
            })
            .ok_or(error)?;
        #[cfg(not(windows))]
        if executable.to_string_lossy().contains("/AppTranslocation/") {
            return Err(
                "Move the launcher out of its extracted location before creating a shortcut."
                    .into(),
            );
        }
        let icon = request
            .icon
            .as_ref()
            .or_else(|| instance.config.get("iconKey"))
            .map_or("grass", String::as_str);
        let artwork = self.icon_image(icon)?;
        let mut args = vec!["--launch".into(), uuid.clone()];
        if let Some(quick) = request.quick_play {
            let invalid = "Choose an existing world or enter a server address for Quick Play.";
            match quick {
                ShortcutTarget::World(value) if valid_text(&value, 255) => {
                    if !self
                        .shortcut_worlds(id, &instance.path)?
                        .iter()
                        .any(|entry| entry.folder == value)
                    {
                        return Err(
                            "Choose a world supported by this instance's version of Minecraft."
                                .into(),
                        );
                    }
                    args.extend(["--world".into(), value]);
                }
                ShortcutTarget::Server(value)
                    if valid_text(&value, 255)
                        && !value.contains(['/', '\\', '@'])
                        && !value.chars().any(char::is_whitespace)
                        && !value.starts_with("[]")
                        && !(value.starts_with(':') && value.matches(':').count() == 1) =>
                {
                    args.extend(["--server".into(), value]);
                }
                _ => return Err(invalid.into()),
            }
        }
        if let Some(profile) = request.profile_id {
            let invalid = "Choose a saved Minecraft account for the shortcut.";
            if profile.is_empty()
                || canonical_account(&profile) != profile
                || !self
                    .account_snapshot()?
                    .accounts
                    .iter()
                    .any(|account| canonical_account(&account.id) == profile)
            {
                return Err(invalid.into());
            }
            args.extend(["--profile".into(), profile]);
        }
        args.extend(["--data".into(), self.data.to_str().ok_or(error)?.into()]);
        if target == 1 {
            fs::create_dir_all(&directory).map_err(
                |_| "Could not create the Sheep Launcher Instances folder in Applications.",
            )?;
        }
        if folder(&directory, false).is_none() {
            return Err(LOCATION.into());
        }
        let shortcuts = registered(&instance.config)?;
        #[cfg(windows)]
        let owned = windows::link(
            &directory,
            &instance.path,
            name,
            &executable,
            &args,
            &artwork,
        )?;
        #[cfg(not(windows))]
        let owned = bundle(&directory, name, &executable, &args, &artwork)?;
        self.register_shortcut(instance, owned, name, target, shortcuts)
    }

    fn register_shortcut(
        &self,
        mut instance: LockedInstance,
        owned: OwnedShortcut,
        name: &str,
        target: u8,
        mut shortcuts: Vec<Value>,
    ) -> Reply<PathBuf> {
        let mut save = || -> Reply<()> {
            let uuid = instance.config.get("uuid").ok_or(INVALID)?;
            self.check_shortcut_uuid(&instance.path, uuid)?;
            let path = owned.verified_path()?;
            if crate::library::instance_config(&instance.path)? != instance.config {
                return Err("The instance changed. Reopen the shortcut dialog.".into());
            }
            let entry = json!({"name":name,"filePath":path,"target":target});
            #[cfg(windows)]
            let entry = {
                let mut entry = entry;
                entry["fingerprint"] = json!(owned.fingerprint(uuid, &self.data)?);
                entry
            };
            shortcuts.push(entry);
            instance
                .config
                .insert("shortcuts".into(), json!(shortcuts).to_string());
            instance.save()
        };
        if let Err(error) = save() {
            owned
                .remove()
                .map_err(|cleanup| format!("{error} {cleanup}"))?;
            return Err(error);
        }
        #[cfg(windows)]
        if let Some(icon) = owned.icon {
            let _ = icon.keep();
        }
        self.changed();
        Ok(owned.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn shortcut_registration_preserves_late_config_edits_and_uuid_collisions() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let seed = engine.data.join("instances/Seed");
        fs::create_dir_all(&seed).unwrap();
        let uuid = Uuid::new_v4().simple().to_string();
        let cfg = seed.join("instance.cfg");
        let initial = format!("name=Seed\nuuid={uuid}\n");
        let artwork = engine.icon_image("grass").unwrap();
        let executable = root.join("Sheep");
        for duplicate in [false, true] {
            fs::write(&cfg, &initial).unwrap();
            let instance = engine.locked_instance("Seed").unwrap();
            let args = vec!["--launch".into(), uuid.clone()];
            let owned = bundle(&root, "Shared", &executable, &args, &artwork).unwrap();
            let path = owned.path.clone();
            let saved = if duplicate {
                let other = engine.data.join("instances/Other");
                fs::create_dir_all(&other).unwrap();
                fs::write(other.join("instance.cfg"), &initial).unwrap();
                initial.clone()
            } else {
                format!("{initial}notes=changed\n")
            };
            fs::write(&cfg, &saved).unwrap();
            let error = engine
                .register_shortcut(instance, owned, "Shared", 2, Vec::new())
                .unwrap_err();
            assert_eq!(
                error,
                if duplicate {
                    "More than one instance has this shortcut ID."
                } else {
                    "The instance changed. Reopen the shortcut dialog."
                }
            );
            assert_eq!(fs::read_to_string(&cfg).unwrap(), saved);
            assert!(!path.exists());
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn saved_shortcut_targets_the_running_launcher_and_its_own_library() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("game data"), root.clone()).unwrap();
        let path = engine.data.join("instances/Seed");
        fs::create_dir_all(&path).unwrap();
        let uuid = Uuid::new_v4().simple().to_string();
        let cfg = path.join("instance.cfg");
        fs::write(
            &cfg,
            format!("InstanceType=OneSix\nname=Seed\nuuid={uuid}\n"),
        )
        .unwrap();
        let request = || ShortcutRequest {
            instance_id: "Seed".into(),
            name: "Seed & Sky".into(),
            destination: ShortcutDestination::Other(root.clone()),
            icon: None,
            quick_play: None,
            profile_id: None,
        };
        let app = engine.instances_shortcut(request()).unwrap();
        let script = fs::read_to_string(app.join("Contents/MacOS/Run.command")).unwrap();
        let launcher = std::env::current_exe().unwrap().canonicalize().unwrap();
        assert_eq!(
            script,
            format!(
                "#!/bin/bash\nexec {} \"--launch\" {} \"--data\" {}\n",
                quote(launcher.to_str().unwrap()),
                quote(&uuid),
                quote(engine.data.to_str().unwrap())
            )
        );
        assert!(engine.instances_shortcut(request()).is_err());
        let config = crate::read_config(&cfg).unwrap();
        let owned = engine.owned_shortcuts(&config).unwrap();
        assert_eq!(owned.len(), 1);
        assert_eq!(owned[0].verified_path().unwrap(), app);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn shortcut_options_and_creation_distinguish_world_names_from_save_folders() {
        use crate::nbt::{self, Compound, Tag};
        use std::io::Write;

        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let instance = engine.data.join("instances/Seed");
        let world = instance.join(".minecraft/saves/Forest");
        fs::create_dir_all(&world).unwrap();
        let uuid = Uuid::new_v4().simple().to_string();
        fs::write(
            instance.join("instance.cfg"),
            format!("InstanceType=OneSix\nname=Seed\nuuid={uuid}\n"),
        )
        .unwrap();
        fs::write(
            instance.join("mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.20.1"}]}"#,
        )
        .unwrap();
        let level = Tag::Compound(Compound::from([(
            "Data".into(),
            Tag::Compound(Compound::from([(
                "LevelName".into(),
                Tag::String("Canopy".into()),
            )])),
        )]));
        let mut compressed =
            flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        compressed.write_all(&nbt::encode(&level).unwrap()).unwrap();
        fs::write(world.join("level.dat"), compressed.finish().unwrap()).unwrap();

        let options = || engine.instances_shortcut_options("Seed".into()).unwrap();
        assert!(options().worlds.is_empty());
        fs::create_dir(instance.join("patches")).unwrap();
        fs::write(
            instance.join("patches/net.minecraft.json"),
            r#"{"traits":["feature:is_quick_play_singleplayer"]}"#,
        )
        .unwrap();
        let available = options();
        assert!(!available.desktop && available.applications);
        assert_eq!(available.worlds.len(), 1);
        assert_eq!(available.worlds[0].name, "Canopy");
        assert_eq!(available.worlds[0].folder, "Forest");
        let request = |folder: &str| ShortcutRequest {
            instance_id: "Seed".into(),
            name: "World".into(),
            destination: ShortcutDestination::Applications,
            icon: None,
            quick_play: Some(ShortcutTarget::World(folder.into())),
            profile_id: None,
        };
        assert!(engine.instances_shortcut(request("Canopy")).is_err());
        let app = engine.instances_shortcut(request("Forest")).unwrap();
        assert_eq!(
            app,
            root.join("Applications/Sheep Launcher Instances/World.app")
        );
        let script = fs::read_to_string(app.join("Contents/MacOS/Run.command")).unwrap();
        assert!(script.contains("\"--world\" \"Forest\" \"--data\""));
        let config = crate::read_config(&instance.join("instance.cfg")).unwrap();
        assert_eq!(registered(&config).unwrap()[0]["target"], 1);
        fs::remove_file(world.join("level.dat")).unwrap();
        assert!(options().worlds.is_empty());
        assert_eq!(
            engine.instances_shortcut(request("Forest")).unwrap_err(),
            "Choose a world supported by this instance's version of Minecraft."
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn shortcut_rejects_invalid_selections_without_replacing_files_or_registering() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let instance = engine.data.join("instances/Seed");
        fs::create_dir_all(&instance).unwrap();
        let cfg = instance.join("instance.cfg");
        let uuid = Uuid::new_v4().simple().to_string();
        let original = format!("InstanceType=OneSix\nname=Seed\nuuid={uuid}\n");
        fs::write(&cfg, &original).unwrap();
        let desktop = root.join("Desktop");
        fs::create_dir(&desktop).unwrap();
        assert!(
            engine
                .instances_shortcut_options("Seed".into())
                .unwrap()
                .desktop
        );
        let request = || ShortcutRequest {
            instance_id: "Seed".into(),
            name: "Seed".into(),
            destination: ShortcutDestination::Desktop,
            icon: None,
            quick_play: Some(ShortcutTarget::Server("example.invalid".into())),
            profile_id: None,
        };
        let mut invalid = request();
        invalid.quick_play = Some(ShortcutTarget::Server("bad address".into()));
        assert_eq!(
            engine.instances_shortcut(invalid).unwrap_err(),
            "Choose an existing world or enter a server address for Quick Play."
        );
        let mut invalid = request();
        invalid.profile_id = Some("a".repeat(32));
        assert_eq!(
            engine.instances_shortcut(invalid).unwrap_err(),
            "Choose a saved Minecraft account for the shortcut."
        );
        let link = root.join("linked");
        crate::platform_fs::symlink(&desktop, &link).unwrap();
        let mut invalid = request();
        invalid.destination = ShortcutDestination::Other(link);
        assert_eq!(engine.instances_shortcut(invalid).unwrap_err(), LOCATION);
        let occupied = desktop.join("Seed.app");
        fs::write(&occupied, "keep").unwrap();
        assert_eq!(
            engine.instances_shortcut(request()).unwrap_err(),
            "An item with this shortcut's name already exists in the destination directory."
        );
        assert_eq!(fs::read_to_string(&occupied).unwrap(), "keep");
        assert_eq!(fs::read_to_string(&cfg).unwrap(), original);
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    #[test]
    fn shortcut_operations_report_unsupported_platform() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root).unwrap();
        let error = "Instance shortcuts are supported on macOS and Windows.";
        assert_eq!(
            engine
                .instances_shortcut_options("Seed".into())
                .err()
                .unwrap(),
            error
        );
        let request = ShortcutRequest {
            instance_id: "Seed".into(),
            name: "Seed".into(),
            destination: ShortcutDestination::Desktop,
            icon: None,
            quick_play: None,
            profile_id: None,
        };
        assert_eq!(engine.instances_shortcut(request).unwrap_err(), error);
    }

    #[test]
    fn missing_registered_bundles_do_not_block_cleanup_but_existing_entries_need_an_owner() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let path = root.join(format!("Removed.{EXTENSION}"));
        let config = Config::from([
            ("uuid".into(), Uuid::new_v4().simple().to_string()),
            (
                "shortcuts".into(),
                json!([{"filePath":path,"target":0,"name":"Removed"}]).to_string(),
            ),
        ]);
        assert!(registered(&config).unwrap().is_empty());
        assert!(engine.owned_shortcuts(&config).unwrap().is_empty());
        crate::platform_fs::symlink(root.join("missing"), &path).unwrap();
        assert!(engine.owned_shortcuts(&config).is_err());
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(engine.owned_shortcuts(&config).is_err());
        assert!(path.is_dir());
    }

    #[cfg(not(windows))]
    #[test]
    fn shortcut_cleanup_leaves_identical_replacements_and_edited_scripts_untouched() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let app = root.join("Example.app");
        let moved = root.join("Moved.app");
        let script = app.join("Contents/MacOS/Run.command");
        let contents = "#!/bin/bash\nexec \"launcher\" \"--launch\" \"uuid\" \"--data\" \"test\"\n";
        let create = || {
            fs::create_dir_all(script.parent().unwrap()).unwrap();
            fs::write(&script, contents).unwrap();
        };
        create();
        let owned = OwnedShortcut::capture(&app).unwrap().0;
        fs::rename(&app, &moved).unwrap();
        create();
        fs::write(app.join("marker"), "replacement").unwrap();
        assert!(owned.verified_path().is_err());
        assert!(owned.remove().is_err());
        assert_eq!(
            fs::read_to_string(app.join("marker")).unwrap(),
            "replacement"
        );
        assert_eq!(
            fs::read_to_string(moved.join("Contents/MacOS/Run.command")).unwrap(),
            contents
        );

        let owned = OwnedShortcut::capture(&app).unwrap().0;
        let new_script = root.join("new.command");
        fs::write(&new_script, contents).unwrap();
        fs::rename(&new_script, &script).unwrap();
        assert!(owned.remove().is_err());
        assert_eq!(fs::read_to_string(&script).unwrap(), contents);

        let owned = OwnedShortcut::capture(&app).unwrap().0;
        let changed = contents.replace("uuid", "else");
        fs::write(&script, &changed).unwrap();
        assert!(owned.remove().is_err());
        assert_eq!(fs::read_to_string(&script).unwrap(), changed);

        let owned = OwnedShortcut::capture(&app).unwrap().0;
        fs::rename(&script, &new_script).unwrap();
        crate::platform_fs::symlink(&new_script, &script).unwrap();
        assert!(owned.remove().is_err());
        assert!(script.is_symlink());
        fs::remove_file(&script).unwrap();
        fs::rename(&new_script, &script).unwrap();

        OwnedShortcut::capture(&app).unwrap().0.remove().unwrap();
        assert!(!app.exists());
        assert!(moved.is_dir());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn shortcut_bundle_is_exclusive_and_cleanup_requires_owner_and_data() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("data"), root.clone()).unwrap();
        let uuid = Uuid::new_v4().simple().to_string();
        let executable = root.join("Sheep $Launcher");
        let args = vec![
            "--launch".into(),
            uuid.clone(),
            "--world".into(),
            "New World".into(),
            "--data".into(),
            engine.data.to_string_lossy().into_owned(),
        ];
        let artwork = engine.icon_image("grass").unwrap();
        let path = bundle(&root, "Test & World", &executable, &args, &artwork)
            .unwrap()
            .path;
        assert!(bundle(&root, "Test & World", &executable, &args, &artwork).is_err());
        let script = path.join("Contents/MacOS/Run.command");
        let content = fs::read_to_string(&script).unwrap();
        assert!(content.contains("Sheep \\$Launcher"));
        assert!(content.contains("\"--world\" \"New World\""));
        assert!(crate::platform_fs::executable(&script));
        assert!(
            fs::read(path.join("Contents/Resources/Icon.icns"))
                .unwrap()
                .starts_with(b"icns")
        );
        assert!(
            fs::read_to_string(path.join("Contents/Info.plist"))
                .unwrap()
                .contains("Test &amp; World")
        );
        let config = Config::from([
            ("uuid".into(), uuid),
            (
                "shortcuts".into(),
                json!([{"filePath":path,"target":0,"name":"Test & World"}]).to_string(),
            ),
        ]);
        let owned = engine.owned_shortcuts(&config).unwrap();
        assert_eq!(owned.len(), 1);
        assert_eq!(owned[0].verified_path().unwrap(), path);
        fs::write(&script, content.replace("--data", "--other")).unwrap();
        assert!(engine.owned_shortcuts(&config).is_err());
    }
}

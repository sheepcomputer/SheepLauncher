use super::*;
use ::windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT,
            SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{GUID, HSTRING, Interface},
};
use std::io::Write;

fn known_folder(id: &GUID) -> Option<PathBuf> {
    // The shell allocates a null-terminated path using the COM task allocator.
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        path.ok().map(PathBuf::from)
    }
}

pub(super) fn desktop() -> Option<PathBuf> {
    known_folder(&FOLDERID_Desktop)
}

pub(super) fn programs() -> Option<PathBuf> {
    known_folder(&FOLDERID_Programs)
}

impl OwnedShortcut {
    // Bind the exact link to its file identity, instance and library. Cleanup
    // never asks the shell to resolve a link from an untrusted configuration.
    pub(super) fn fingerprint(&self, uuid: &str, data: &Path) -> Reply<String> {
        let revision = self.revision_at(&self.path)?;
        let mut hash = Sha256::new();
        hash.update(revision.script.0.to_le_bytes());
        hash.update(revision.script.1.to_le_bytes());
        hash.update(revision.digest);
        hash.update(uuid.as_bytes());
        hash.update(data.as_os_str().as_encoded_bytes());
        Ok(hex::encode(hash.finalize()))
    }
}

fn shell_path(path: &Path) -> Reply<HSTRING> {
    let path = dunce::simplified(path).to_str().ok_or(LOCATION)?;
    if path.encode_utf16().count() >= 260 || path.contains('\0') {
        return Err("The Windows shortcut path is too long or invalid.".into());
    }
    Ok(HSTRING::from(path))
}

// Quote each argument using the Windows backslash and double-quote rules.
fn quote(value: &str) -> String {
    let mut result = String::from("\"");
    let mut slashes = 0;
    for c in value.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        if c == '"' {
            result.push_str(&"\\".repeat(slashes + 1));
        }
        result.push_str(&"\\".repeat(slashes));
        slashes = 0;
        result.push(c);
    }
    result.push_str(&"\\".repeat(slashes * 2));
    result.push('"');
    result
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // Balance the successful initialization on this thread.
        unsafe { CoUninitialize() };
    }
}

fn save(path: &Path, executable: &Path, arguments: &str, icon: &Path) -> Reply<()> {
    let working = shell_path(executable.parent().ok_or(INVALID)?)?;
    let target = shell_path(executable)?;
    let icon = shell_path(icon)?;
    let path = shell_path(path)?;
    let arguments = HSTRING::from(arguments);
    let error = "Could not create the Windows shortcut.";
    // COM objects are local to this worker and drop before the apartment.
    // Only the new staged file is loaded, without resolving its target.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|_| error)?;
        let _apartment = Apartment;
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|_| error)?;
        link.SetPath(&target).map_err(|_| error)?;
        link.SetArguments(&arguments).map_err(|_| error)?;
        link.SetWorkingDirectory(&working).map_err(|_| error)?;
        link.SetIconLocation(&icon, 0).map_err(|_| error)?;
        let file: IPersistFile = link.cast().map_err(|_| error)?;
        file.Save(&path, false).map_err(|_| error)?;

        let saved: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|_| error)?;
        let persisted: IPersistFile = saved.cast().map_err(|_| error)?;
        persisted.Load(&path, STGM_READ).map_err(|_| error)?;
        let mut buffer = vec![0u16; arguments.len() + 2];
        saved.GetArguments(&mut buffer).map_err(|_| error)?;
        if !buffer.starts_with(&arguments[..]) || buffer[arguments.len()] != 0 {
            return Err(error.into());
        }
    }
    Ok(())
}

pub(super) fn link(
    parent: &Path,
    instance: &Path,
    name: &str,
    executable: &Path,
    args: &[String],
    image: &DynamicImage,
) -> Reply<OwnedShortcut> {
    let mut file = filename(name, '_');
    if file.to_ascii_lowercase().ends_with(".lnk") {
        file.truncate(file.len() - 4);
    }
    if !crate::storage::safe_name(&file) {
        return Err("The shortcut name cannot be used as a Windows filename.".into());
    }
    let destination = parent.join(format!("{file}.lnk"));
    let arguments = args
        .iter()
        .map(|arg| quote(arg))
        .collect::<Vec<_>>()
        .join(" ");
    let _parent = crate::platform_fs::pin_directory(parent).map_err(|_| LOCATION)?;
    let _instance = crate::platform_fs::pin_directory(instance).map_err(|_| LOCATION)?;
    let temp = tempfile::tempdir_in(parent).map_err(|_| LOCATION)?;
    let staged = temp.path().join("shortcut.lnk");
    let mut icon = tempfile::Builder::new()
        .prefix(".sheep-shortcut-")
        .suffix(".ico")
        .tempfile_in(instance)
        .map_err(|_| "Could not create the shortcut icon.")?;
    let scaled = image.resize(64, 64, image::imageops::FilterType::Lanczos3);
    let bytes = crate::icons::encode(&scaled, image::ImageFormat::Ico)?;
    icon.write_all(&bytes)
        .map_err(|_| "Could not save the shortcut icon.")?;
    let icon = icon.into_temp_path();
    save(&staged, executable, &arguments, &icon)?;
    let (mut owned, _) = OwnedShortcut::capture(&staged)?;
    rename_exclusive(&staged, &destination).map_err(|_| {
        if destination.exists() || destination.is_symlink() {
            "An item with this shortcut's name already exists in the destination directory."
        } else {
            "Could not publish the shortcut in the destination directory."
        }
    })?;
    owned.path = destination;
    owned.icon = Some(icon);
    Ok(owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_exact_windows_arguments() {
        assert_eq!(quote("A B"), r#""A B""#);
        assert_eq!(quote(r#"A\"B"#), r#""A\\\"B""#);
        assert_eq!(quote(r"C:\Data\"), r#""C:\Data\\""#);
        assert_eq!(quote(""), r#""""#);
    }

    #[test]
    fn registered_link_survives_restart_and_rejects_replacement() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(root.join("game data"), root.clone()).unwrap();
        let seed = engine.data.join("instances/Seed");
        fs::create_dir_all(&seed).unwrap();
        let uuid = Uuid::new_v4().simple().to_string();
        let config = seed.join("instance.cfg");
        fs::write(
            &config,
            format!("InstanceType=OneSix\nname=Seed\nuuid={uuid}\n"),
        )
        .unwrap();
        let create = || {
            engine.instances_shortcut(ShortcutRequest {
                instance_id: "Seed".into(),
                name: "Seed & Sky.lnk".into(),
                destination: ShortcutDestination::Other(root.clone()),
                icon: None,
                quick_play: Some(ShortcutTarget::Server("example.invalid".into())),
                profile_id: None,
            })
        };
        let path = create().unwrap();
        assert_eq!(path, root.join("Seed & Sky.lnk"));
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[..4], &[0x4c, 0, 0, 0]);
        assert!(create().is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let icons = fs::read_dir(&seed)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "ico"))
            .count();
        assert_eq!(icons, 1);
        engine.shutdown();
        drop(engine);
        let (engine, _) = Engine::open(root.join("game data"), root.clone()).unwrap();
        let config = crate::read_config(&config).unwrap();
        let owned = engine.owned_shortcuts(&config).unwrap().pop().unwrap();
        let moved = root.join("Moved.lnk");
        fs::rename(&path, &moved).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(owned.remove().is_err());
        assert!(engine.owned_shortcuts(&config).is_err());
        fs::remove_file(&path).unwrap();
        fs::rename(&moved, &path).unwrap();
        engine
            .owned_shortcuts(&config)
            .unwrap()
            .pop()
            .unwrap()
            .remove()
            .unwrap();
        assert!(!path.exists());
    }
}

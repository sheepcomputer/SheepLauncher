use super::*;
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

fn valid_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|u| !u.is_nil() && u.to_string() == id)
}

fn copy_tree(
    root: &Path,
    target: Option<&Path>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    for entry in fs::read_dir(root).map_err(|_| "Cannot read every file in the player instance.")? {
        if cancelled() {
            return Err("Aborted".into());
        }
        let entry = entry.map_err(|e| e.to_string())?;
        let metadata = entry.path().symlink_metadata().map_err(|e| e.to_string())?;
        let output = target.map(|dir| dir.join(entry.file_name()));
        if metadata.is_dir() {
            if let Some(path) = &output {
                fs::create_dir(path).map_err(|e| e.to_string())?;
            }
            copy_tree(&entry.path(), output.as_deref(), cancelled)?;
        } else if metadata.is_file() && (target.is_some() || metadata.nlink() == 1) {
            if let Some(path) = output {
                let mut input = File::options()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(entry.path())
                    .map_err(|e| e.to_string())?;
                let actual = input.metadata().map_err(|e| e.to_string())?;
                if !actual.is_file()
                    || actual.dev() != metadata.dev()
                    || actual.ino() != metadata.ino()
                {
                    return Err("A player instance file changed while being copied.".into());
                }
                let mut output = File::create_new(path).map_err(|e| e.to_string())?;
                let mut buffer = [0u8; 65536];
                loop {
                    if cancelled() {
                        return Err("Aborted".into());
                    }
                    let count = input.read(&mut buffer).map_err(|e| e.to_string())?;
                    if count == 0 {
                        break;
                    }
                    output
                        .write_all(&buffer[..count])
                        .map_err(|_| "Cannot copy the Minecraft instance for this player.")?;
                }
                output
                    .set_permissions(metadata.permissions())
                    .map_err(|e| e.to_string())?;
            }
        } else {
            return Err(
                "Player instances require independent files and directories without links.".into(),
            );
        }
    }
    Ok(())
}

impl Engine {
    pub(super) fn player_snapshot(
        &self,
        source: &Path,
        uuid: &str,
        environment: &str,
        player: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(PathBuf, File, String), String> {
        if !valid_id(environment)
            || !valid_id(player)
            || uuid.len() != 32
            || !uuid.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err("Choose a valid environment, player and Minecraft instance.".into());
        }
        for root in self.roots()? {
            for entry in fs::read_dir(root).map_err(|e| e.to_string())?.flatten() {
                if entry.path() == source || entry.path().is_symlink() || !entry.path().is_dir() {
                    continue;
                }
                if crate::read_config(&entry.path().join("instance.cfg"))
                    .is_ok_and(|cfg| setting(&cfg, "uuid").eq_ignore_ascii_case(uuid))
                {
                    return Err("More than one instance has this ID.".into());
                }
            }
        }
        let _worker = self.begin_staging()?;
        let cancelled = || self.stopping() || cancelled();
        if cancelled() {
            return Err("Aborted".into());
        }
        let parent = crate::metadata::files::child(
            &self.data,
            &format!(".environment-players/{environment}/{player}"),
        )?;
        fs::create_dir_all(&parent).map_err(|_| "Cannot access the player data directory.")?;
        let destination = crate::metadata::files::child(&parent, &uuid.to_ascii_lowercase())?;
        let staging = if destination.exists() {
            None
        } else {
            Some(
                tempfile::Builder::new()
                    .prefix(".snapshot-")
                    .tempdir_in(&parent)
                    .map_err(|_| "Cannot create the player instance.")?,
            )
        };
        let root = staging
            .as_ref()
            .map_or(destination.as_path(), |dir| dir.path());
        let lock =
            File::open(root).map_err(|_| "This player instance is locked or unavailable.")?;
        lock.try_lock()
            .map_err(|_| "This player instance is locked or unavailable.")?;
        if staging.is_some() {
            copy_tree(source, Some(root), &cancelled)?;
        } else {
            copy_tree(root, None, &cancelled)?;
        }
        if cancelled() {
            return Err("Aborted".into());
        }
        let config = root.join("instance.cfg");
        if !crate::library::matches_path(&lock, root)
            || !config
                .symlink_metadata()
                .is_ok_and(|meta| meta.is_file() && meta.nlink() == 1)
        {
            return Err("The player instance is missing a readable configuration.".into());
        }
        let mut settings = crate::read_config(&config)?;
        if staging.is_some() {
            if setting(&settings, "uuid") != uuid {
                return Err("The source instance changed while copying player data.".into());
            }
            settings.remove("shortcuts");
            settings.remove("linkedInstances");
            settings.insert("uuid".into(), uuid::Uuid::new_v4().simple().to_string());
            crate::write_config(&config, &settings)?;
            if cancelled() {
                return Err("Aborted".into());
            }
            if !crate::library::matches_path(&lock, root) {
                return Err("Cannot save the player instance.".into());
            }
            crate::library::rename_exclusive(root, &destination)
                .map_err(|_| "Cannot save the player instance.")?;
        }
        let player_uuid = setting(&settings, "uuid").to_owned();
        Ok((destination, lock, player_uuid))
    }
}

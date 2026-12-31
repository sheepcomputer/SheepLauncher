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
    fn player_destination(
        &self,
        uuid: &str,
        environment: &str,
        player: &str,
    ) -> Result<PathBuf, String> {
        if !valid_id(environment)
            || !valid_id(player)
            || uuid.len() != 32
            || !uuid.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err("Choose a valid environment, player and Minecraft instance.".into());
        }
        crate::metadata::files::child(
            &self.data,
            &format!(
                ".environment-players/{environment}/{player}/{}",
                uuid.to_ascii_lowercase()
            ),
        )
    }

    pub(super) fn player_minimum(
        &self,
        source: &Path,
        uuid: &str,
        environment: &str,
        player: &str,
    ) -> Result<u64, String> {
        let destination = self.player_destination(uuid, environment, player)?;
        let path = if destination.try_exists().map_err(|e| e.to_string())? {
            destination.as_path()
        } else {
            source
        };
        let config = path.join("instance.cfg");
        if !config
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_file() && meta.nlink() == 1)
        {
            return Err("The player instance is missing a readable configuration.".into());
        }
        let settings = self.effective_settings(path)?;
        Ok(java_memory(&settings).0)
    }

    pub fn check_environment_memory<'a>(
        &self,
        environment: &str,
        players: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
    ) -> Result<(), String> {
        let mut requested = 0u64;
        for (player, instance, uuid) in players {
            let source = self.instance(instance)?;
            let minimum = self.player_minimum(&source, uuid, environment, player)?;
            requested = requested.saturating_add(minimum);
        }
        self.launches.check_memory(requested, None)
    }

    pub(super) fn player_snapshot(
        &self,
        source: &Path,
        uuid: &str,
        environment: &str,
        player: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(PathBuf, File, String), String> {
        let destination = self.player_destination(uuid, environment, player)?;
        self.check_player_source(source, uuid)?;
        let _worker = self.begin_staging()?;
        let cancelled = || self.stopping() || cancelled();
        if cancelled() {
            return Err("Aborted".into());
        }
        let parent = destination
            .parent()
            .ok_or("Cannot access the player data directory.")?;
        fs::create_dir_all(parent).map_err(|_| "Cannot access the player data directory.")?;
        let staging = if destination.try_exists().map_err(|e| e.to_string())? {
            None
        } else {
            Some(
                tempfile::Builder::new()
                    .prefix(".snapshot-")
                    .tempdir_in(parent)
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

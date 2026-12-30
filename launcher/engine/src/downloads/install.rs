use super::*;
use crate::{library::matches_path, storage::documents::Directory};
use rustix::fs::{AtFlags, Mode, OFlags, RenameFlags, linkat, openat, renameat_with, unlinkat};
use sha1::Sha1;
use sha2::Sha512;
use std::{
    fs::File,
    io::{Read, Seek, Write},
    os::unix::fs::OpenOptionsExt,
};

const MAX_SIZE: u64 = 256 * 1024 * 1024;
const STAGE_CHANGED: &str = "The verified download changed before installation.";
const STAGE_FAILED: &str = "Could not create temporary storage for the download.";

fn unchanged(before: &fs::Metadata, after: &fs::Metadata) -> bool {
    before.dev() == after.dev()
        && before.ino() == after.ino()
        && before.len() == after.len()
        && before.mtime() == after.mtime()
        && before.mtime_nsec() == after.mtime_nsec()
        && before.ctime() == after.ctime()
        && before.ctime_nsec() == after.ctime_nsec()
}

pub(super) fn alternate_exists(folder: &Path, filename: &str) -> bool {
    let alternate = if let Some(enabled) = filename.strip_suffix(".disabled") {
        enabled.to_owned()
    } else {
        format!("{filename}.disabled")
    };
    !folder
        .join(alternate)
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

pub(super) struct Fingerprint {
    pub sha512: String,
    pub sha1: String,
    info: fs::Metadata,
}

pub(super) fn fingerprint(path: &Path, include_sha1: bool) -> Option<Fingerprint> {
    let mut file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    fingerprint_file(&mut file, include_sha1)
}

fn fingerprint_file(file: &mut File, include_sha1: bool) -> Option<Fingerprint> {
    let info = file.metadata().ok()?;
    if !info.is_file()
        || (!include_sha1 && info.nlink() != 1)
        || info.len() == 0
        || info.len() > MAX_SIZE
    {
        return None;
    }
    let mut sha512 = Sha512::new();
    let mut sha1 = Sha1::new();
    let mut buffer = [0; 65536];
    let mut total = 0u64;
    loop {
        let count = file.read(&mut buffer).ok()?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > MAX_SIZE {
            return None;
        }
        sha512.update(&buffer[..count]);
        if include_sha1 {
            sha1.update(&buffer[..count]);
        }
    }
    let after = file.metadata().ok()?;
    if after.len() != total || !unchanged(&info, &after) {
        return None;
    }
    Some(Fingerprint {
        sha512: hex::encode(sha512.finalize()),
        sha1: hex::encode(sha1.finalize()),
        info,
    })
}

struct Stage(Directory);

impl Stage {
    fn create(root: &Path) -> Reply<Self> {
        let temp = tempfile::Builder::new()
            .prefix(".sheep-install-")
            .disable_cleanup(true)
            .tempdir_in(root)
            .map_err(|_| STAGE_FAILED)?;
        Ok(Self(Directory::open(
            temp.path(),
            STAGE_CHANGED,
            STAGE_FAILED,
        )?))
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.0.current_directory() {
            let _ = fs::remove_dir(&self.0.root);
        }
    }
}

pub(super) struct Prepared<'a> {
    directory: &'a Directory,
    name: String,
    file: File,
    revision: fs::Metadata,
    published: bool,
}

impl<'a> Prepared<'a> {
    fn create(directory: &'a Directory, name: String) -> Reply<Self> {
        if !directory.current_directory() {
            return Err(STAGE_CHANGED.into());
        }
        let flags =
            OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let file = File::from(
            openat(
                &directory.directory,
                &name,
                flags,
                Mode::from_bits_truncate(0o600),
            )
            .map_err(|_| STAGE_FAILED)?,
        );
        let revision = file.metadata().map_err(|_| STAGE_FAILED)?;
        Ok(Self {
            directory,
            name,
            file,
            revision,
            published: false,
        })
    }

    #[cfg(test)]
    pub(super) fn fixture(directory: &'a Directory, name: &str, bytes: &[u8]) -> Self {
        let mut prepared = Self::create(directory, name.into()).unwrap();
        prepared.file.write_all(bytes).unwrap();
        prepared.refresh_revision().unwrap();
        prepared
    }

    fn current(&self) -> bool {
        self.directory.current_directory()
            && matches_path(&self.file, &self.directory.root.join(&self.name))
            && self
                .file
                .metadata()
                .is_ok_and(|info| unchanged(&self.revision, &info))
    }

    fn refresh_revision(&mut self) -> Reply<()> {
        self.revision = self.file.metadata().map_err(|_| STAGE_CHANGED)?;
        Ok(())
    }

    fn matches(&self, path: &Path) -> bool {
        matches_path(&self.file, path)
            && self.file.metadata().is_ok_and(|info| {
                info.len() == self.revision.len()
                    && info.mtime() == self.revision.mtime()
                    && info.mtime_nsec() == self.revision.mtime_nsec()
                    && info.mode() == self.revision.mode()
            })
    }
}

impl Drop for Prepared<'_> {
    fn drop(&mut self) {
        let path = self.directory.root.join(&self.name);
        let rolled_back = self.revision.nlink() == 2
            && self.directory.current_directory()
            && self.matches(&path)
            && self.file.metadata().is_ok_and(|m| m.nlink() == 1);
        let linked = self.published
            && self.directory.current_directory()
            && matches_path(&self.file, &path)
            && self.file.metadata().is_ok_and(|info| info.nlink() >= 2);
        if self.current() || rolled_back || linked {
            let _ = unlinkat(&self.directory.directory, &self.name, AtFlags::empty());
        }
    }
}

pub(super) enum ReplacementPhase {
    BeforeBackup,
    BackedUp,
    Exchanged,
    Commit,
}

impl Fingerprint {
    fn matches(&self, path: &Path) -> bool {
        path.symlink_metadata()
            .is_ok_and(|actual| self.same_file(&actual))
    }

    fn same_file(&self, actual: &fs::Metadata) -> bool {
        actual.is_file()
            && actual.dev() == self.info.dev()
            && actual.ino() == self.info.ino()
            && actual.len() == self.info.len()
            && actual.mtime() == self.info.mtime()
            && actual.mtime_nsec() == self.info.mtime_nsec()
    }

    pub(super) fn replace(
        &self,
        root: &Path,
        dest: &Path,
        stage: &Prepared<'_>,
        validate: impl Fn(ReplacementPhase) -> Reply<()>,
    ) -> Result<String, String> {
        validate(ReplacementPhase::BeforeBackup)?;
        let directory = files::child(root, ".sheep-resource-backups")?;
        fs::create_dir_all(&directory)
            .map_err(|_| "Could not create an instance-local backup folder.")?;
        let name = dest
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Invalid download path.")?;
        let backup_name = format!(
            "{}-{}",
            uuid::Uuid::new_v4().simple(),
            name.chars().take(64).collect::<String>()
        );
        let backup = directory.join(&backup_name);
        let changed = "The selected file changed while creating its backup.";
        let folder = Directory::open(dest.parent().ok_or(changed)?, changed, changed)?;
        let backups = Directory::open(&directory, changed, changed)?;
        let previous = crate::library::read_file(dest, MAX_SIZE).map_err(|_| changed)?;
        if !previous
            .metadata()
            .is_ok_and(|info| unchanged(&self.info, &info))
            || !matches_path(&previous, dest)
            || !folder.current_directory()
            || !backups.current_directory()
        {
            return Err(changed.into());
        }
        if !stage.current() {
            return Err(STAGE_CHANGED.into());
        }
        linkat(
            &folder.directory,
            name,
            &backups.directory,
            &backup_name,
            AtFlags::empty(),
        )
        .map_err(|_| "Could not preserve the previous file. The replacement was canceled.")?;
        if !backups.current_directory()
            || !folder.current_directory()
            || !matches_path(&previous, &backup)
        {
            return Err(changed.into());
        }
        self.exchange(stage, dest, &backup, validate, || {})
    }

    #[cfg(test)]
    pub(super) fn finish_replacement(
        &self,
        stage: &Prepared<'_>,
        dest: &Path,
        backup: &Path,
    ) -> Result<String, String> {
        self.exchange(stage, dest, backup, |_| Ok(()), || {})
    }

    fn exchange(
        &self,
        stage: &Prepared<'_>,
        dest: &Path,
        backup: &Path,
        validate: impl Fn(ReplacementPhase) -> Reply<()>,
        after_exchange: impl FnOnce(),
    ) -> Reply<String> {
        let relative = format!(
            ".sheep-resource-backups/{}",
            backup
                .file_name()
                .ok_or("Invalid download path.")?
                .to_string_lossy()
        );
        if !self.matches(backup) {
            return Err("The selected file changed while creating its backup.".into());
        }
        let destination = Directory::open(
            dest.parent().ok_or("Invalid download path.")?,
            STAGE_CHANGED,
            STAGE_FAILED,
        )?;
        let name = dest.file_name().ok_or("Invalid download path.")?;
        let original = stage.directory.root.join(&stage.name);
        let backups = Directory::open(
            backup.parent().ok_or(STAGE_FAILED)?,
            STAGE_CHANGED,
            STAGE_FAILED,
        )?;
        let saved = backup.file_name().ok_or(STAGE_FAILED)?;
        let exchange = || {
            renameat_with(
                &stage.directory.directory,
                &stage.name,
                &destination.directory,
                name,
                RenameFlags::EXCHANGE,
            )
        };
        let discard_backup = || {
            self.matches(dest)
                && destination.current_directory()
                && backups.current_directory()
                && self.matches(backup)
                && unlinkat(&backups.directory, saved, AtFlags::empty()).is_ok()
        };
        let ready = validate(ReplacementPhase::BackedUp);
        if ready.is_err()
            || !self.matches(dest)
            || !destination.current_directory()
            || !stage.current()
            || !backups.current_directory()
            || !self.matches(backup)
            || exchange().is_err()
        {
            if discard_backup() {
                ready?;
                return Err(
                    "Could not replace the selected file. The original is unchanged.".into(),
                );
            }
            if self.matches(backup) && backups.current_directory() {
                return Err(format!(
                    "Could not replace the selected file. The previous version is in {relative}."
                ));
            }
            return Err("The selected file changed while creating its backup.".into());
        }
        after_exchange();
        let mut committed = validate(ReplacementPhase::Exchanged);
        let ours = || {
            stage.matches(dest)
                && destination.current_directory()
                && stage.directory.current_directory()
        };
        if committed.is_ok()
            && ours()
            && self.matches(&original)
            && backups.current_directory()
            && self.matches(backup)
            && unlinkat(&stage.directory.directory, &stage.name, AtFlags::empty()).is_ok()
        {
            committed = validate(ReplacementPhase::Commit);
            if committed.is_ok() {
                return Ok(relative);
            }
        }
        if ours() && self.matches(&original) && exchange().is_ok() {
            if stage.matches(&original) && self.matches(dest) {
                let _ = unlinkat(&stage.directory.directory, &stage.name, AtFlags::empty());
                if discard_backup() {
                    committed?;
                }
            }
        } else if !self.matches(&original)
            && backups.current_directory()
            && self.matches(backup)
            && ours()
            && renameat_with(
                &backups.directory,
                saved,
                &destination.directory,
                name,
                RenameFlags::EXCHANGE,
            )
            .is_ok()
        {
            if stage.matches(backup)
                && backups.current_directory()
                && destination.current_directory()
            {
                if self.matches(dest) {
                    if unlinkat(&backups.directory, saved, AtFlags::empty()).is_ok() {
                        committed.map_err(|error| {
                            format!("{error} The original archive was restored.")
                        })?;
                    }
                    return Err("The replacement changed during installation. The original was restored from its backup. Check the instance folder before trying again.".into());
                }
                let _ = renameat_with(
                    &backups.directory,
                    saved,
                    &destination.directory,
                    name,
                    RenameFlags::EXCHANGE,
                );
            }
        } else if stage.directory.current_directory()
            && backups.current_directory()
            && self.matches(&original)
            && self.matches(backup)
        {
            let _ = unlinkat(&stage.directory.directory, &stage.name, AtFlags::empty());
        }
        Err(format!(
            "The replacement changed during installation. Check the selected file and {relative}."
        ))
    }
}

fn download(engine: &Engine, item: &Resource, stage: &mut Prepared<'_>) -> Reply<()> {
    let url = text(&item.file["url"]);
    let agent = engine.http()?;
    crate::metadata::files::interruptible(&agent, &|| engine.stopping(), |stop| {
        let response = agent
            .get(url)
            .call()
            .map_err(|_| "The Modrinth download did not complete.")?;
        if !response.status().is_success() {
            return Err(format!(
                "Modrinth download failed with HTTP {}.",
                response.status()
            ));
        }
        let mut body = response.into_body();
        let mut reader = body.as_reader();
        let mut buffer = [0; 65536];
        let mut size = 0;
        loop {
            if stop() {
                return Err("The Modrinth download did not complete.".into());
            }
            let count = reader
                .read(&mut buffer)
                .map_err(|_| "The Modrinth download did not complete.")?;
            if count == 0 {
                break;
            }
            size += count as u64;
            if size > MAX_SIZE {
                return Err("The Modrinth download is too large.".into());
            }
            let written = stage.file.write_all(&buffer[..count]);
            stage.refresh_revision()?;
            written.map_err(|e| e.to_string())?;
        }
        stage.file.rewind().map_err(|_| STAGE_CHANGED)?;
        let digest = fingerprint_file(&mut stage.file, true)
            .ok_or("The Modrinth download did not complete.")?;
        if !stage.current() {
            return Err(STAGE_CHANGED.into());
        }
        let actual = if item.hash_type == "sha512" {
            &digest.sha512
        } else {
            &digest.sha1
        };
        if actual != &item.hash {
            return Err("The Modrinth download did not match its checksum.".into());
        }
        Ok(())
    })
}

struct Staged<'a> {
    item: &'a Resource,
    name: &'a str,
    verified: Prepared<'a>,
}

pub(super) const DEPENDENCY_CHANGED: &str =
    "Installed dependencies changed during download. Review the installation plan again.";

struct RequiredFile {
    path: PathBuf,
    info: fs::Metadata,
    _file: File,
}

impl RequiredFile {
    fn capture(folder: &Path, name: &str) -> Reply<Self> {
        let path = files::child(folder, name)?;
        let file = crate::library::read_file(&path, MAX_SIZE).map_err(|_| DEPENDENCY_CHANGED)?;
        let info = file.metadata().map_err(|_| DEPENDENCY_CHANGED)?;
        if !info.is_file() || info.nlink() != 1 || !matches_resource(&path, &info) {
            return Err(DEPENDENCY_CHANGED.into());
        }
        Ok(Self {
            path,
            info,
            _file: file,
        })
    }
}

fn matches_resource(path: &Path, expected: &fs::Metadata) -> bool {
    path.symlink_metadata().is_ok_and(|actual| {
        actual.is_file() && actual.nlink() == expected.nlink() && unchanged(expected, &actual)
    }) && path
        .parent()
        .zip(path.file_name().and_then(|s| s.to_str()))
        .is_some_and(|(parent, name)| !alternate_exists(parent, name))
}

struct Published(Vec<(PathBuf, Option<fs::Metadata>)>);

impl Published {
    fn check(&self) -> Reply<()> {
        for (path, revision) in &self.0 {
            if !revision
                .as_ref()
                .is_some_and(|before| matches_resource(path, before))
            {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                return Err(format!(
                    "The installed file {name} changed during installation."
                ));
            }
        }
        Ok(())
    }

    fn rollback(self, mut error: String, current: impl Fn() -> bool) -> String {
        let mut remaining = Vec::new();
        for (path, revision) in self.0 {
            let unchanged = current()
                && revision.is_some_and(|before| {
                    path.symlink_metadata()
                        .is_ok_and(|after| unchanged(&before, &after))
                });
            if !unchanged || fs::remove_file(&path).is_err() {
                remaining.push(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        if !remaining.is_empty() {
            error.push_str(&format!(
                " Check these files in the instance: {}",
                remaining.join(", ")
            ));
        }
        error
    }
}

fn quote(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

pub(super) fn write_index(
    path: &Path,
    item: &Resource,
    filename: &str,
    locked: bool,
    existing_revision: Option<fs::Metadata>,
) -> Result<(), String> {
    let mut versions = array(&item.version["game_versions"])
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    crate::content::resources::metadata::sort_game_versions(&mut versions);
    let game_versions = versions
        .iter()
        .map(|v| quote(v))
        .collect::<Vec<_>>()
        .join(", ");
    let loaders = array(&item.version["loaders"])
        .iter()
        .filter_map(Value::as_str)
        .map(quote)
        .collect::<Vec<_>>()
        .join(", ");
    let release = match item.release() {
        "alpha" => "Alpha",
        "beta" => "Beta",
        _ => "Release",
    };
    let deps = array(&item.version["dependencies"])
        .iter()
        .map(|d| {
            format!(
                "{{ addonId = {}, type = {}, version = {} }}",
                quote(text(&d["project_id"])),
                quote(text(&d["dependency_type"])),
                quote(text(&d["version_id"]))
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let side = match (
        text(&item.project["client_side"]),
        text(&item.project["server_side"]),
    ) {
        ("unsupported", _) => "server",
        (_, "unsupported") => "client",
        _ => "both",
    };
    let data = format!(
        r#"name = {}
filename = {}
side = "{side}"
x-prismlauncher-loaders = [{}]
x-prismlauncher-mc-versions = [{}]
x-prismlauncher-release-type = "{release}"
x-prismlauncher-version-number = {}
x-prismlauncher-dependencies = [{deps}]
x-prismlauncher-lock-update = {locked}

[download]
mode = "url"
url = {}
hash-format = "{}"
hash = "{}"

[update.modrinth]
mod-id = "{}"
version = "{}"
"#,
        quote(&item.name()),
        quote(enabled_name(filename)),
        loaders,
        game_versions,
        quote(text(&item.version["version_number"])),
        quote(text(&item.file["url"])),
        item.hash_type,
        item.hash,
        item.id(),
        item.version_id()
    );
    let changed = "The Packwiz index changed during installation.";
    let invalid = "Invalid Packwiz index name.";
    let folder = Directory::open(path.parent().ok_or(invalid)?, changed, invalid)?;
    let name = path.file_name().and_then(|s| s.to_str()).ok_or(invalid)?;
    let previous = if let Some(original) = existing_revision {
        let document = folder.read_limited(name, 1024 * 1024)?.ok_or(changed)?;
        if !path
            .symlink_metadata()
            .is_ok_and(|m| unchanged(&original, &m))
        {
            return Err(changed.into());
        }
        Some(document)
    } else {
        None
    };
    let cannot_save = "Could not save the Packwiz index. Check folder permissions and free space.";
    if previous.is_some()
        && folder
            .directory
            .metadata()
            .map_err(|_| cannot_save)?
            .permissions()
            .readonly()
    {
        return Err(cannot_save.into());
    }
    folder
        .stage(data.into_bytes())
        .map_err(|_| cannot_save)?
        .publish(name, previous.as_ref())?;
    Ok(())
}

impl Catalog<'_> {
    pub(super) fn selected_fingerprint(
        &self,
        file: &FileSelection,
        expected: Option<&str>,
    ) -> Reply<Fingerprint> {
        let changed = "The selected file is unreadable or has changed. Check its version again.";
        let folder = self.directory(false)?;
        if alternate_exists(&folder, &file.id) {
            return Err("The selected resource is missing or has duplicate copies. Refresh the folder before updating.".into());
        }
        let current = fingerprint(&folder.join(&file.id), false).ok_or(changed)?;
        let resource = self.resource.as_ref().ok_or(changed)?;
        if resource.selection_revision(&crate::content::revision(&current.info)) != file.revision
            || expected.is_some_and(|hash| current.sha512 != hash)
        {
            return Err(changed.into());
        }
        Ok(current)
    }

    pub(super) fn save_index(
        &self,
        folder: &Path,
        item: &Resource,
        filename: &str,
    ) -> Result<(), String> {
        let existing = self
            .resource
            .as_ref()
            .filter(|file| file.project == item.id() && !file.index_file.is_empty());
        if self.tracked_data_pack() && existing.is_none() {
            return Err("A different resource uses this Packwiz index.".into());
        }
        let dir = if existing.map_or(self.kind == "shader", |file| file.root_index) {
            folder.to_owned()
        } else {
            files::child(folder, ".index")?
        };
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let slug = text(&item.project["slug"]);
        if !valid_id(slug) {
            return Err("Invalid Modrinth slug.".into());
        }
        let index = if let Some(file) = existing {
            file.index_file.clone()
        } else {
            format!("{slug}.pw.toml")
        };
        if !crate::safe_name(&index) || index.starts_with('.') || !index.ends_with(".pw.toml") {
            return Err("Invalid Packwiz index name.".into());
        }
        let path = files::child(&dir, &index)?;
        let mut locked = false;
        let existing_revision = if let Some(existing) = existing {
            let info = path.symlink_metadata().map_err(|e| e.to_string())?;
            if crate::content::revision(&info) != existing.revision {
                return Err("The Packwiz index changed during installation.".into());
            }
            if !info.is_file() || info.len() > 1024 * 1024 || info.nlink() != 1 {
                return Err("Invalid Packwiz index.".into());
            }
            let bytes = crate::content::read_bounded(&path, 1024 * 1024)?;
            let data = std::str::from_utf8(&bytes)
                .map_err(|e| e.to_string())?
                .parse::<toml::Table>()
                .map_err(|e| e.to_string())?;
            let name = data
                .get("filename")
                .and_then(toml::Value::as_str)
                .unwrap_or_default();
            if enabled_name(name) != enabled_name(filename)
                || data
                    .get("update")
                    .and_then(|v| v.get("modrinth"))
                    .and_then(|v| v.get("mod-id"))
                    .and_then(toml::Value::as_str)
                    != Some(item.id())
            {
                return Err("A different resource uses this Packwiz index.".into());
            }
            if self.tracked_data_pack()
                && (!data["update"]["modrinth"]
                    .get("version")
                    .and_then(toml::Value::as_str)
                    .is_some_and(valid_id)
                    || data
                        .get("x-prismlauncher-lock-update")
                        .is_some_and(|lock| !lock.is_bool()))
            {
                return Err("Invalid Packwiz index.".into());
            }
            locked = data
                .get("x-prismlauncher-lock-update")
                .and_then(toml::Value::as_bool)
                .unwrap_or_default();
            Some(info)
        } else {
            None
        };
        write_index(&path, item, filename, locked, existing_revision)
    }

    fn tracked_data_pack(&self) -> bool {
        self.metadata
            && self.kind == "datapack"
            && self
                .resource
                .as_ref()
                .is_some_and(|file| !file.index_file.is_empty())
    }

    fn publish_files(
        &self,
        staged: &mut [Staged<'_>],
        source: Option<&Source>,
        required: &[RequiredFile],
        current: impl Fn() -> bool,
    ) -> Reply<Option<String>> {
        let count = staged.len();
        let mut published = Published(Vec::new());
        let validate = |published: &Published| -> Reply<()> {
            if self.engine.stopping() {
                return Err("The Modrinth download did not complete.".into());
            }
            if !current() {
                return Err("The content folder changed during download.".into());
            }
            self.recheck_instance()?;
            if !required
                .iter()
                .all(|entry| matches_resource(&entry.path, &entry.info))
            {
                return Err(DEPENDENCY_CHANGED.into());
            }
            published.check()
        };
        let result = (|| {
            for (
                index,
                Staged {
                    item,
                    name,
                    verified,
                },
            ) in staged.iter_mut().enumerate()
            {
                if self.engine.stopping() {
                    return Err("The Modrinth download did not complete.".into());
                }
                if !current() {
                    return Err("The content folder changed during download.".into());
                }
                if !verified.current() {
                    return Err(STAGE_CHANGED.into());
                }
                let dest = files::child(&self.folder, name)?;
                if let Some(source) = source.filter(|_| index + 1 == count) {
                    let selected = self
                        .selected_fingerprint(&source.file, Some(&source.sha512))
                        .map_err(|_| "The selected file changed during the download. Check its version again.")?;
                    let check_replacement = |phase| {
                        if matches!(phase, ReplacementPhase::Commit) && !self.tracked_data_pack() {
                            return Ok(());
                        }
                        validate(&published)?;
                        if alternate_exists(&self.folder, name) {
                            return Err("The selected resource is missing or has duplicate copies. Refresh the folder before updating.".into());
                        }
                        if !matches!(phase, ReplacementPhase::BackedUp)
                            && self.resource.as_ref() != Some(&self.update_info(name)?)
                        {
                            return Err(
                                "The update metadata changed during download. Check for updates again."
                                    .into(),
                            );
                        }
                        if matches!(phase, ReplacementPhase::Commit) {
                            if !verified.matches(&dest) {
                                return Err(STAGE_CHANGED.into());
                            }
                            self.save_index(&self.folder, item, name)?;
                        }
                        Ok(())
                    };
                    return selected
                        .replace(&self.root, &dest, verified, check_replacement)
                        .map(Some);
                }
                if dest.symlink_metadata().is_ok() || alternate_exists(&self.folder, name) {
                    return Err(format!(
                        "Could not install {name}. A file with this name is already present in the instance."
                    ));
                }
                let folder = Directory::open(&self.folder, STAGE_CHANGED, STAGE_FAILED)?;
                validate(&published)?;
                if !verified.current() || !folder.current_directory() {
                    return Err(STAGE_CHANGED.into());
                }
                rustix::fs::linkat(
                    &verified.directory.directory,
                    &verified.name,
                    &folder.directory,
                    *name,
                    AtFlags::empty(),
                )
                .map_err(|_| {
                    format!(
                        "Could not install {name}. Could not add the verified file to the instance."
                    )
                })?;
                verified.published = true;
                let revision = verified.file.metadata().ok().filter(|info| {
                    info.nlink() == 2 && verified.matches(&dest) && folder.current_directory()
                });
                if revision.is_none() {
                    published.0.push((dest, None));
                    return Err(format!(
                        "The installed file {name} changed during installation."
                    ));
                }
                published.0.push((dest, revision));
                verified.refresh_revision()?;
                #[cfg(feature = "qa-fixtures")]
                if index == 0 && count > 1 {
                    self.engine.hold_qa_operation("resource-published")?;
                }
            }
            validate(&published)?;
            Ok(None)
        })();
        result.map_err(|error| published.rollback(error, current))
    }

    pub(super) fn publish(
        &self,
        roots: &[Resource],
        dependencies: &[Resource],
        satisfied: &[(Resource, String)],
        source: Option<&Source>,
    ) -> Reply<Installed> {
        let filename = source.map_or_else(|| roots[0].filename(), |v| v.file.id.as_str());
        if !Path::new(enabled_name(filename))
            .extension()
            .unwrap_or_default()
            .eq_ignore_ascii_case(
                Path::new(roots[0].filename())
                    .extension()
                    .unwrap_or_default(),
            )
        {
            return Err(
                "The chosen file has a different extension and cannot replace this file safely."
                    .into(),
            );
        }
        self.recheck_instance()?;
        let invalid_folder = |_| {
            format!(
                "Could not install {filename}. The content folder must be a regular directory inside the instance."
            )
        };
        self.approved_folder().map_err(invalid_folder)?;
        let _staging = self.engine.begin_staging()?;
        let temp = Stage::create(&self.root)?;
        let required = satisfied
            .iter()
            .map(|(_, name)| RequiredFile::capture(&self.folder, name))
            .collect::<Reply<Vec<_>>>()?;
        let mut staged = Vec::new();
        for (index, item) in dependencies.iter().chain(roots).enumerate() {
            let mut verified = Prepared::create(&temp.0, index.to_string())?;
            download(self.engine, item, &mut verified)?;
            let name = if source.is_some() && item.id() == roots[0].id() {
                filename
            } else {
                item.filename()
            };
            staged.push(Staged {
                item,
                name,
                verified,
            });
        }
        if self.engine.stopping() {
            return Err("The Modrinth download did not complete.".into());
        }
        #[cfg(feature = "qa-fixtures")]
        if source.is_some() {
            self.engine.hold_qa_operation("resource-replacement")?;
        }
        self.recheck_instance()?;
        self.recheck_dependencies(dependencies, satisfied)?;
        let _mutation = self.engine.library_mutation()?;
        self.recheck_instance()?;
        if let Some(original) = &self.resource
            && &self.update_info(filename)? != original
        {
            return Err(
                "The update metadata changed during download. Check for updates again.".into(),
            );
        }
        let folder = self.directory(source.is_none()).map_err(invalid_folder)?;
        let directory = folder_identity(&self.root, &folder)?;
        if self
            .folder_identity
            .as_ref()
            .is_none_or(|approved| !directory.starts_with(approved))
        {
            return Err("The content folder changed during download.".into());
        }
        let current = || {
            self.checked_folder().is_ok()
                && folder.is_dir()
                && folder_identity(&self.root, &folder).as_ref() == Ok(&directory)
        };
        let backup = self.publish_files(&mut staged, source, &required, current)?;
        let mut metadata_warning = false;
        if self.metadata && !self.tracked_data_pack() && (self.updating || self.kind != "datapack")
        {
            for Staged {
                item,
                name,
                verified,
                ..
            } in staged
            {
                if !current()
                    || self.recheck_instance().is_err()
                    || alternate_exists(&folder, name)
                    || !verified.matches(&folder.join(name))
                    || self.save_index(&folder, item, name).is_err()
                {
                    metadata_warning = true;
                }
            }
        }
        self.engine.changed();
        Ok(Installed {
            filename: filename.to_owned(),
            backup_path: backup,
            installed_projects: roots.len(),
            installed_dependencies: dependencies.len(),
            metadata_warning,
        })
    }
}

#[cfg(test)]
#[path = "batch_tests.rs"]
mod batch_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_rechecks_the_staged_inode_after_hashing_the_previous_archive() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dest = root.join("sample.jar");
        fs::write(&dest, b"original").unwrap();
        let stage = Stage::create(root).unwrap();
        let prepared = Prepared::fixture(&stage.0, "0", b"verified");
        let path = stage.0.root.join("0");
        assert!(prepared.current());
        let original = fingerprint(&dest, false).unwrap();
        fs::rename(&path, root.join("saved")).unwrap();
        fs::write(&path, b"verified").unwrap();
        let inode = path.metadata().unwrap().ino();
        assert_eq!(
            original
                .replace(root, &dest, &prepared, |_| Ok(()))
                .unwrap_err(),
            STAGE_CHANGED
        );
        drop(prepared);
        drop(stage);
        assert_eq!(fs::read(&dest).unwrap(), b"original");
        assert_eq!(fs::read(&path).unwrap(), b"verified");
        assert_eq!(path.metadata().unwrap().ino(), inode);
        assert_eq!(fs::read(root.join("saved")).unwrap(), b"verified");
        assert!(
            fs::read_dir(root.join(".sheep-resource-backups"))
                .unwrap()
                .next()
                .is_none()
        );
    }

    #[test]
    fn backup_collision_and_post_publication_swaps_are_preserved() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dest = root.join("sample.jar");
        let backup = root.join("backup");
        fs::write(&dest, b"original").unwrap();
        let original = fingerprint(&dest, false).unwrap();
        let stage = Stage::create(root).unwrap();
        let prepared = Prepared::fixture(&stage.0, "0", b"verified");
        fs::hard_link(&dest, &backup).unwrap();
        fs::rename(&backup, root.join("saved")).unwrap();
        fs::write(&backup, b"original").unwrap();
        assert!(
            original
                .finish_replacement(&prepared, &dest, &backup)
                .is_err()
        );
        assert_eq!(fs::read(&backup).unwrap(), b"original");
        assert_eq!(fs::read(&dest).unwrap(), b"original");
        assert!(prepared.current());
        let published = Published(vec![(dest.clone(), dest.symlink_metadata().ok())]);
        fs::rename(&dest, root.join("held")).unwrap();
        fs::write(&dest, b"original").unwrap();
        let error = published.rollback("Install failed.".into(), || true);
        assert!(error.contains("sample.jar"));
        assert_eq!(fs::read(&dest).unwrap(), b"original");
    }

    #[test]
    fn interrupted_exchange_restores_only_an_owned_file_and_preserves_competing_changes() {
        for target in ["backup", "selected", "displaced"] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            let dest = root.join("sample.jar");
            let backup = root.join("backup");
            let stage = Stage::create(root).unwrap();
            let prepared = Prepared::fixture(&stage.0, "0", b"verified");
            let displaced = stage.0.root.join("0");
            fs::write(&dest, b"original").unwrap();
            let original = fingerprint(&dest, false).unwrap();
            fs::hard_link(&dest, &backup).unwrap();
            let incoming = root.join("incoming");
            fs::write(&incoming, b"external").unwrap();
            let handle = File::open(&incoming).unwrap();
            let result = original.exchange(
                &prepared,
                &dest,
                &backup,
                |_| Ok(()),
                || {
                    assert_eq!(fs::read(&dest).unwrap(), b"verified");
                    assert_eq!(fs::read(&displaced).unwrap(), b"original");
                    let path = match target {
                        "backup" => &backup,
                        "selected" => &dest,
                        _ => &displaced,
                    };
                    fs::rename(&incoming, path).unwrap();
                },
            );
            assert!(result.unwrap_err().contains("changed during installation"));
            drop(prepared);
            drop(stage);
            if target == "displaced" {
                assert!(matches_path(&handle, &displaced));
                assert_eq!(fs::read(&displaced).unwrap(), b"external");
                assert!(original.matches(&dest));
                assert_eq!(fs::read(&dest).unwrap(), b"original");
                assert_eq!(dest.metadata().unwrap().nlink(), 1);
                assert!(!backup.exists());
            } else {
                if target == "backup" {
                    assert!(matches_path(&handle, &backup));
                    assert_eq!(fs::read(dest).unwrap(), b"original");
                } else {
                    assert!(matches_path(&handle, &dest));
                    assert_eq!(fs::read(backup).unwrap(), b"original");
                }
                assert!(!displaced.parent().unwrap().exists());
            }
        }
    }

    #[test]
    fn cleanup_preserves_swapped_stage_directories_and_untracked_entries() {
        for swapped in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let stage = Stage::create(temp.path()).unwrap();
            let path = stage.0.root.clone();
            let prepared = Prepared::fixture(&stage.0, "0", b"verified");
            if swapped {
                fs::rename(&path, temp.path().join("saved")).unwrap();
                fs::create_dir(&path).unwrap();
                fs::write(path.join("0"), b"competing").unwrap();
                assert!(!prepared.current());
            }
            fs::write(path.join("other"), b"unowned").unwrap();
            drop(prepared);
            drop(stage);
            assert_eq!(fs::read(path.join("other")).unwrap(), b"unowned");
            if swapped {
                assert_eq!(fs::read(path.join("0")).unwrap(), b"competing");
                assert_eq!(fs::read(temp.path().join("saved/0")).unwrap(), b"verified");
            } else {
                assert!(!path.join("0").exists());
            }
        }
    }

    #[test]
    fn rollback_does_not_remove_the_published_file_through_a_relinked_folder() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let target = super::super::tests::catalog(&engine, "mod");
        let file = target.folder.join("first.jar");
        fs::write(&file, b"pack").unwrap();
        let published = Published(vec![(file.clone(), file.symlink_metadata().ok())]);
        let moved = temp.path().join("moved");
        fs::rename(&target.folder, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &target.folder).unwrap();
        let error = published.rollback("Install failed.".into(), || {
            target.approved_folder().is_ok()
        });
        assert_eq!(fs::read(moved.join("first.jar")).unwrap(), b"pack");
        assert!(error.contains("first.jar"));
    }

    #[test]
    fn late_collision_preserves_edited_artifacts_and_reports_incomplete_rollback() {
        for edit in [None, Some("changed"), Some("edited in place")] {
            let temp = tempfile::tempdir().unwrap();
            let home = temp.path().canonicalize().unwrap();
            let (engine, _) = Engine::open(home.join("data"), home).unwrap();
            let target = super::super::tests::catalog(&engine, "mod");
            let first = target.folder.join("first.jar");
            let second = target.folder.join("second.jar");
            let items = ["first.jar", "second.jar"].map(|name| Resource {
                project: json!({"title":name}),
                version: json!({"project_id":name,"id":"one"}),
                file: json!({"filename":name}),
                hash: String::new(),
                hash_type: "sha512",
            });
            let stage = Stage::create(temp.path()).unwrap();
            let mut staged = items.each_ref().map(|item| {
                let name = item.filename();
                let verified = Prepared::fixture(&stage.0, name, b"fixture");
                Staged {
                    item,
                    name,
                    verified,
                }
            });
            let error = target
                .publish_files(&mut staged, None, &[], || {
                    if first.exists() && !second.exists() {
                        if let Some(edit) = edit {
                            fs::write(&first, edit).unwrap();
                        }
                        fs::write(&second, b"collision").unwrap();
                    }
                    true
                })
                .unwrap_err();
            assert!(error.contains("Could not install second.jar."));
            assert_eq!(fs::read(&second).unwrap(), b"collision");
            let directory = stage.0.root.clone();
            drop(staged);
            drop(stage);
            assert!(!directory.exists());
            if let Some(edit) = edit {
                assert_eq!(first.metadata().unwrap().nlink(), 1);
                assert_eq!(fs::read_to_string(&first).unwrap(), edit);
                assert!(error.contains("Check these files in the instance: first.jar"));
            } else {
                assert!(!first.exists());
                assert!(!error.contains("first.jar"));
            }
        }
    }
}

use super::{
    ContentItem, WorldAction, WorldSelection, folder, names, read_file, regular, rename_exclusive,
    revision, valid_name,
};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{
    Engine, Reply,
    content::files::publication::{Batch, Work},
    nbt::{self, Compound, Tag},
};
use flate2::{Compression, read::MultiGzDecoder, write::GzEncoder};
use serde_json::Value;
use std::path::PathBuf;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const LIMIT: u64 = 16 * 1024 * 1024 * 1024;
const MAX_FILES: usize = 100_000;
const INVALID_WORLD: &str = "The selected folder is not a readable world.";

fn read_level(save: &nbt::Save) -> Result<Compound, String> {
    let input = save.bytes().ok_or(INVALID_WORLD)?;
    let mut bytes = Vec::new();
    MultiGzDecoder::new(input)
        .take(nbt::LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID_WORLD)?;
    nbt::decode_selected(&bytes, |depth, name, kind| {
        matches!(
            (depth, name, kind),
            (0, "Data" | "data", 10) | (1, "WorldGenSettings", 10)
        )
    })
}

fn world_data(save: &nbt::Save) -> Result<Compound, String> {
    let root = read_level(save)?;
    if root.get("Data").and_then(Tag::compound).is_none() {
        return Err(INVALID_WORLD.into());
    }
    Ok(root)
}

pub(super) fn read_world(world: &Path) -> Result<Compound, String> {
    if world.is_symlink() || !world.is_dir() {
        return Err(INVALID_WORLD.into());
    }
    world_data(&nbt::Save::read(&world.join("level.dat"))?)
}

pub(super) fn describe(world: &Path, item: &mut ContentItem) -> Result<(), String> {
    let before = crate::library::directory_identity(world)?;
    let document = read_world(world)?;
    let level = document["Data"].compound().unwrap();
    if let Some(name) = level
        .get("LevelName")
        .and_then(Tag::string)
        .filter(|s| !s.is_empty())
    {
        item.name = name.to_owned();
    }
    let meta = world.linked_snapshot().map_err(|e| e.to_string())?;
    if crate::library::identity(&meta) != before {
        return Err(INVALID_WORLD.into());
    }
    item.world_identity = Some(format!("{}:{}", meta.dev(), meta.ino()));
    if let Some(last) = level
        .get("LastPlayed")
        .and_then(Tag::long)
        .filter(|v| *v >= 0)
    {
        item.last_played = Some(last as u64);
    }
    if let Some(Tag::Int(mode)) = level.get("GameType") {
        item.detail = Some(match mode {
            0 => "Survival".to_owned(),
            1 => "Creative".to_owned(),
            2 => "Adventure".to_owned(),
            3 => "Spectator".to_owned(),
            _ => format!("Unknown ({mode})"),
        });
    }
    let path = world.join("icon.png");
    if path.linked_snapshot().is_ok_and(|m| regular(&m)) {
        item.icon_path = Some(path);
    }
    let seed = level
        .get("WorldGenSettings")
        .and_then(Tag::compound)
        .and_then(|c| c.get("seed"))
        .and_then(Tag::long)
        .or_else(|| level.get("RandomSeed").and_then(Tag::long))
        .or_else(|| {
            let dir = folder(world, Path::new("data/minecraft"), false).ok()?;
            let save = nbt::Save::read(&dir.join("world_gen_settings.dat")).ok()?;
            let document = read_level(&save).ok()?;
            document.get("data")?.compound()?.get("seed")?.long()
        });
    if let Some(seed) = seed {
        item.seed = Some(seed.to_string());
    }
    Ok(())
}

struct WorldEdit {
    original: nbt::Save,
    bytes: Vec<u8>,
}

impl WorldEdit {
    fn prepare(world: &Path, name: &str) -> Result<Self, String> {
        let original = nbt::Save::read(&world.join("level.dat"))?;
        let mut root = world_data(&original)?;
        let Some(Tag::Compound(data)) = root.get_mut("Data") else {
            return Err(INVALID_WORLD.into());
        };
        data.insert("LevelName".into(), Tag::String(name.into()));
        let mut out = GzEncoder::new(Vec::new(), Compression::default());
        out.write_all(&nbt::encode(&Tag::Compound(root))?)
            .map_err(|e| e.to_string())?;
        let bytes = out.finish().map_err(|e| e.to_string())?;
        if bytes.len() > nbt::LIMIT {
            return Err(INVALID_WORLD.into());
        }
        Ok(Self { original, bytes })
    }

    fn unchanged(&self, world: &Path) -> bool {
        self.original.unchanged(&world.join("level.dat"))
    }

    fn publish(&self, world: &Path, target: &Path, copy: bool) -> Result<(), String> {
        let stale = "The world changed. Refresh the list and try again.";
        if !self.unchanged(world) {
            return Err(stale.into());
        }
        if copy {
            let mut batch = Batch::new(target.parent().ok_or(INVALID_WORLD)?)?;
            let name = target
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or(INVALID_WORLD)?;
            batch.prepare(name, |work, path| {
                super::files::copy(work, world, path, 0, Some(&self.bytes)).map_err(
                    |_| "Could not copy the world. Linked and special files are not supported.",
                )?;
                Ok(path.to_owned())
            })?;
            if !self.unchanged(world) {
                return Err(stale.into());
            }
            return batch.publish("worlds", || Ok(()));
        }
        if target != world {
            rename_exclusive(world, target).map_err(|_| "Could not rename the world folder.")?;
        }
        let result = if self.unchanged(target) {
            self.original.replace(
                &target.join("level.dat"),
                &self.bytes,
                stale,
                "Could not update the world name in level.dat.",
            )
        } else {
            Err(stale.into())
        };
        if result.is_err() && target != world && self.original.same_directory(target) {
            rename_exclusive(target, world)?;
        }
        result
    }
}

pub(super) fn import_zip(file: fs::File, work: &mut Work, destination: &Path) -> Reply<PathBuf> {
    let mut zip = ZipArchive::new(file).map_err(|_| "Could not open the world ZIP file.")?;
    if zip.len() > MAX_FILES {
        return Err("The world ZIP contains too many entries, links, or unsupported files.".into());
    }
    work.create_dir(destination)?;
    let mut remaining = LIMIT;
    for index in 0..zip.len() {
        let mut entry = crate::zip_entry::by_index(&mut zip, index)
            .map_err(|_| "Could not read the world ZIP.")?;
        if entry.is_symlink() || (!entry.is_dir() && !entry.is_file()) {
            return Err(
                "The world ZIP contains too many entries, links, or unsupported files.".into(),
            );
        }
        let filename = entry
            .name()
            .map_err(|_| "The world ZIP contains an invalid path.")?;
        let name = filename.trim_start_matches("./").trim_end_matches('/');
        if name.is_empty() && entry.is_dir() {
            continue;
        }
        let parts = name.split('/').collect::<Vec<_>>();
        if parts.len() >= 62
            || parts
                .iter()
                .any(|part| !crate::safe_name(part) || part.len() > 255)
        {
            return Err("The world ZIP contains an invalid path.".into());
        }
        let path = destination.join(name);
        if entry.is_dir() {
            work.create_dir(&path)?;
            continue;
        }
        let error = "The world ZIP could not be read or exceeds the size limit.";
        if entry.size() > remaining {
            return Err(error.into());
        }
        work.write(&path, |output| {
            let written = std::io::copy(&mut entry.by_ref().take(remaining + 1), output)
                .map_err(|_| error)?;
            if written != entry.size() || written > remaining {
                return Err(error.into());
            }
            remaining -= written;
            Ok(())
        })?;
    }
    let mut selected = None;
    if read_world(destination).is_ok() {
        selected = Some(destination.to_owned());
    } else {
        for name in names(destination)? {
            if valid_name(&name)
                && name != "__MACOSX"
                && read_world(&destination.join(&name)).is_ok()
            {
                if selected.is_some() {
                    return Err("The ZIP contains more than one Minecraft world.".into());
                }
                selected = Some(destination.join(name));
            }
        }
    }
    selected.ok_or_else(|| {
        "Could not find and install a world with a valid level.dat in the ZIP.".into()
    })
}

fn zip_tree(
    writer: &mut ZipWriter<fs::File>,
    root: &Path,
    relative: &Path,
    count: &mut usize,
    remaining: &mut u64,
) -> Result<(), String> {
    let error = "Could not create the world ZIP. Linked and special files are not supported.";
    if relative.components().count() >= 62 || *count >= MAX_FILES {
        return Err(error.into());
    }
    let before = root.linked_snapshot().map_err(|_| error)?;
    if !before.is_dir() {
        return Err(error.into());
    }
    *count += 1;
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    writer
        .add_directory(relative.to_str().ok_or(error)?, options)
        .map_err(|_| error)?;
    for name in super::files::tree_entries(root)? {
        if relative.components().count() == 1 && name == "session.lock" {
            continue;
        }
        if !crate::safe_name(&name) {
            return Err(error.into());
        }
        let path = root.join(&name);
        let dest = relative.join(&name);
        let meta = path.linked_snapshot().map_err(|_| error)?;
        if meta.is_dir() {
            zip_tree(writer, &path, &dest, count, remaining)?;
        } else {
            if !regular(&meta) || *count >= MAX_FILES || meta.len() > *remaining {
                return Err(error.into());
            }
            *count += 1;
            writer
                .start_file(
                    dest.to_str().ok_or(error)?,
                    options.large_file(meta.len() >= u32::MAX as u64),
                )
                .map_err(|_| error)?;
            let mut input = read_file(&path, *remaining)?;
            let written = std::io::copy(&mut Read::by_ref(&mut input).take(*remaining + 1), writer)
                .map_err(|_| error)?;
            if written != meta.len()
                || written > *remaining
                || !path
                    .linked_snapshot()
                    .is_ok_and(|m| revision(&m) == revision(&meta))
            {
                return Err(error.into());
            }
            *remaining -= written;
        }
    }
    if !root
        .linked_snapshot()
        .is_ok_and(|m| revision(&m) == revision(&before))
    {
        return Err(error.into());
    }
    Ok(())
}

fn export(instance: &Path, world: &Path, name: &str) -> Reply<PathBuf> {
    let name_zip = format!("{name}.zip");
    if !valid_name(&name_zip) {
        return Err("Choose a world to export.".into());
    }
    let exports = folder(instance, Path::new("exports"), true)?;
    let destination = exports.join(&name_zip);
    if destination.linked_snapshot().is_ok() {
        return Err(
            "An export with this name already exists in the instance exports folder.".into(),
        );
    }
    let temp = tempfile::NamedTempFile::new_in(&exports).map_err(|e| e.to_string())?;
    let mut writer = ZipWriter::new(temp.reopen().map_err(|e| e.to_string())?);
    let mut count = 0;
    let mut remaining = LIMIT;
    zip_tree(
        &mut writer,
        world,
        Path::new(name),
        &mut count,
        &mut remaining,
    )?;
    writer.finish().map_err(|e| e.to_string())?;
    temp.persist_noclobber(&destination)
        .map_err(|e| e.error.to_string())?;
    Ok(destination)
}

fn launch_tool(engine: &Engine, world: &Path, name: &str) -> Reply<()> {
    if name.is_empty() {
        return Err("The selected world tool is no longer configured.".into());
    }
    let tools: Value =
        serde_json::from_str(&engine.effective_global()?["WorldTools"]).unwrap_or_default();
    let command = tools[name]
        .as_str()
        .ok_or("The selected world tool is no longer configured.")?;
    let path = world.to_str().ok_or(INVALID_WORLD)?;
    let variables = std::collections::BTreeMap::from([("WORLD_PATH".into(), path.into())]);
    let mut args = crate::command::arguments(command, &variables);
    let executable = args
        .next()
        .ok_or("The selected world tool has an empty command.")?;
    let mut child = Command::new(executable)
        .args(args)
        .current_dir(world)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start the selected world tool.")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub(super) fn update(
    engine: &Engine,
    instance: &Path,
    worlds: &Path,
    selection: &WorldSelection,
    action: WorldAction,
) -> Reply<Option<PathBuf>> {
    use WorldAction::*;
    let id = selection.id.as_str();
    if !valid_name(id) {
        return Err(match action {
            Export => "Choose a world to export.",
            ResetIcon => "Choose a world to reset its icon.",
            LaunchTool(_) => "Choose a world to open with the tool.",
            Copy(_) | Rename(_) => "Choose a world and enter a valid name.",
        }
        .into());
    }
    let world = folder(worlds, Path::new(id), false)?;
    let check_selection = || {
        super::check_world(
            &world.linked_snapshot().map_err(|_| INVALID_WORLD)?,
            &selection.identity,
        )
    };
    check_selection()?;
    if !matches!(action, Copy(_) | Rename(_)) {
        read_world(&world).map_err(|_| match action {
            Export => "Could not read level.dat for this world.",
            ResetIcon => "Could not move the world icon to the Trash.",
            _ => INVALID_WORLD,
        })?;
        check_selection()?;
    }
    match &action {
        Copy(name) | Rename(name) => {
            let name = name.trim();
            if !valid_name(name) {
                return Err("Choose a world and enter a valid name.".into());
            }
            let target = worlds.join(name);
            let copy = matches!(action, Copy(_));
            if (copy || name != id) && target.linked_snapshot().is_ok() {
                return Err("A world with this folder name already exists.".into());
            }
            let edit = WorldEdit::prepare(&world, name)
                .map_err(|_| "Could not prepare level.dat with the new world name.")?;
            check_selection()?;
            edit.publish(&world, &target, copy)?;
        }
        ResetIcon => {
            let file = world.join("icon.png");
            if !file.linked_snapshot().is_ok_and(|m| regular(&m))
                || crate::library::move_to_trash(&file).is_err()
            {
                return Err("Could not move the world icon to the Trash.".into());
            }
        }
        Export => return export(instance, &world, id).map(Some),
        LaunchTool(tool) => launch_tool(engine, &world, tool)?,
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(name: &str) -> Vec<u8> {
        let tag = Tag::Compound(Compound::from([(
            "Data".into(),
            Tag::Compound(Compound::from([(
                "LevelName".into(),
                Tag::String(name.into()),
            )])),
        )]));
        let mut out = GzEncoder::new(Vec::new(), Compression::default());
        out.write_all(&nbt::encode(&tag).unwrap()).unwrap();
        out.finish().unwrap()
    }

    #[test]
    fn changed_level_or_replaced_world_is_never_published() {
        for copy in [true, false] {
            let saves = tempfile::tempdir().unwrap();
            let world = saves.path().join("Forest");
            let target = saves.path().join("New");
            fs::create_dir(&world).unwrap();
            let path = world.join("level.dat");
            fs::write(&path, level("First")).unwrap();
            let edit = WorldEdit::prepare(&world, "New").unwrap();
            let replacement = level("Changed");
            fs::write(&path, &replacement).unwrap();
            assert!(edit.publish(&world, &target, copy).is_err());
            assert_eq!(fs::read(&path).unwrap(), replacement);
            assert!(!target.exists());

            let edit = WorldEdit::prepare(&world, "New").unwrap();
            let old = saves.path().join("Old");
            fs::rename(&world, &old).unwrap();
            fs::create_dir(&world).unwrap();
            fs::rename(old.join("level.dat"), &path).unwrap();
            assert!(edit.publish(&world, &target, copy).is_err());
            assert_eq!(fs::read(&path).unwrap(), replacement);
            assert!(!target.exists());
        }
    }
}

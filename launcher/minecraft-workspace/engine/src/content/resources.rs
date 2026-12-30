use super::{
    INVALID, MODS, allowed, digest, entry, names, regular, rename_exclusive, revision, selected,
    types::*, valid_name,
};
use crate::{Engine, Reply, library::move_to_trash, settings::flag};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
};

mod columns;
mod export;
pub(crate) mod metadata;
pub(super) mod pack_format;

#[derive(Default)]
struct Resource {
    id: String,
    name: String,
    revision: String,
    metadata_revision: String,
    identity: (u64, u64),
    directory: bool,
    locked: bool,
    mod_id: String,
    version: String,
    description: String,
    authors: Vec<String>,
    license: String,
    homepage: String,
    provider: String,
    format: Option<pack_format::PackFormat>,
    loaders: String,
    side: String,
    release: String,
    supported: String,
    issue: String,
    requires: Vec<String>,
    icon: Option<Vec<u8>>,
}

fn enabled_name(name: &str) -> &str {
    name.strip_suffix(".disabled").unwrap_or(name)
}

fn selection_revision(archive: &str, metadata: &str) -> String {
    if metadata.is_empty() {
        return archive.to_owned();
    }
    format!("{archive}:{metadata}")
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum DependencyId<'a> {
    Mod(&'a str),
    File(&'a str),
}

impl Resource {
    fn dependency_id(&self) -> DependencyId<'_> {
        if self.mod_id.is_empty() {
            DependencyId::File(&self.id)
        } else {
            DependencyId::Mod(&self.mod_id)
        }
    }

    fn selection_revision(&self, archive: &str) -> String {
        selection_revision(archive, &self.metadata_revision)
    }
}

fn mod_locks(config: &crate::Config) -> Value {
    config
        .get("SheepModUpdateLocks")
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn is_pack(section: &str) -> bool {
    matches!(section, "resourcepacks" | "texturepacks" | "shaderpacks")
}

fn channel_key(section: &str) -> &str {
    match section {
        "resourcepacks" => "SheepResourcePackUpdateChannel",
        "texturepacks" => "SheepTexturePackUpdateChannel",
        "shaderpacks" => "SheepShaderPackUpdateChannel",
        _ => "SheepModUpdateChannel",
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstalledResource {
    pub update_locked: bool,
    pub index_file: String,
    pub revision: String,
    metadata_revision: String,
    pub root_index: bool,
    pub curseforge: bool,
    pub project: String,
}

impl InstalledResource {
    pub(crate) fn selection_revision(&self, archive: &str) -> String {
        selection_revision(archive, &self.metadata_revision)
    }
}

fn unique_resource(location: &Path, section: &str, id: &str) -> bool {
    let base = enabled_name(id);
    valid_name(id)
        && location
            .join(id)
            .symlink_metadata()
            .is_ok_and(|meta| allowed(section, id, &meta))
        && !(location.join(base).exists() && location.join(format!("{base}.disabled")).exists())
}

fn update_info(
    location: &Path,
    section: &str,
    id: &str,
    indexes: &[metadata::Index],
    locks: &Value,
) -> Reply<InstalledResource> {
    let error = "The selected resource is missing or has duplicate copies. Refresh the folder before updating.";
    if !unique_resource(location, section, id) {
        return Err(error.into());
    }
    let mut result = InstalledResource {
        root_index: section == "shaderpacks",
        ..Default::default()
    };
    for index in indexes
        .iter()
        .filter(|entry| enabled_name(&entry.filename) == enabled_name(id))
    {
        if !result.index_file.is_empty() {
            return Err(
                "Multiple metadata entries refer to this resource. Resolve them before updating."
                    .into(),
            );
        }
        result = InstalledResource {
            update_locked: index.locked,
            index_file: index
                .path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or(error)?
                .into(),
            revision: index.revision.clone(),
            metadata_revision: metadata_revision(&[(
                index.path.as_path(),
                index.revision.as_str(),
            )]),
            root_index: index.path.parent() == Some(location),
            curseforge: index.curseforge,
            project: index.project.clone(),
        };
    }
    if section == "mods"
        && let Some(locked) = locks[enabled_name(id)].as_bool()
    {
        result.update_locked = locked;
    }
    Ok(result)
}

fn metadata_revision(entries: &[(&Path, &str)]) -> String {
    digest(json!(entries).to_string().as_bytes())
}

fn metadata_revisions(indexes: &[metadata::Index]) -> HashMap<&str, String> {
    let mut grouped = HashMap::<_, Vec<_>>::new();
    for index in indexes {
        grouped
            .entry(enabled_name(&index.filename))
            .or_default()
            .push((index.path.as_path(), index.revision.as_str()));
    }
    grouped
        .into_iter()
        .map(|(base, mut entries)| {
            entries.sort_unstable();
            (base, metadata_revision(&entries))
        })
        .collect()
}

fn check_selection<'a>(
    resources: &'a [Resource],
    files: &[FileSelection],
    directories: bool,
    changed: &str,
) -> Reply<Vec<&'a Resource>> {
    selected(files.iter().map(|file| &file.id))?
        .into_iter()
        .zip(files)
        .map(|(id, file)| {
            resources
                .iter()
                .find(|item| {
                    item.id == id
                        && (directories || !item.directory)
                        && item.selection_revision(&item.revision) == file.revision
                })
                .ok_or_else(|| changed.to_owned())
        })
        .collect()
}

fn recheck<'a>(
    location: &Path,
    section: &str,
    items: impl Iterator<Item = &'a Resource>,
    reset: bool,
) -> Reply<()> {
    let indexes = metadata::indexes(location, section, reset)?;
    let revisions = metadata_revisions(&indexes);
    for item in items {
        let current = revisions
            .get(enabled_name(&item.id))
            .map_or("", String::as_str);
        if current != item.metadata_revision
            || !location
                .join(&item.id)
                .symlink_metadata()
                .is_ok_and(|meta| revision(&meta) == item.revision)
        {
            return Err(
                "The selected content or update metadata changed. Select the items again.".into(),
            );
        }
    }
    Ok(())
}

fn reset_metadata(
    location: &Path,
    section: &str,
    reset: &ResetMetadata,
    resources: &[Resource],
    indexes: &[metadata::Index],
) -> Reply<MetadataResult> {
    let changed = "The selected content or update metadata changed. Select the items again.";
    let mut selected = check_selection(resources, &reset.files, true, changed)?;
    selected.sort_unstable_by_key(|item| &item.id);
    let mut revisions = Vec::new();
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for item in &selected {
        let id = &item.id;
        revisions.push(json!([id, item.selection_revision(&item.revision)]));
        let base = enabled_name(id);
        for index in indexes
            .iter()
            .filter(|entry| enabled_name(&entry.filename) == base)
        {
            if !seen.insert(&index.path) {
                continue;
            }
            if resources.iter().any(|r| {
                enabled_name(&r.id) == base && !selected.iter().any(|item| item.id == r.id)
            }) {
                return Err("Select both the enabled and disabled copies to reset their shared update metadata.".into());
            }
            entries.push(index);
        }
    }
    if selected.len() > 1 {
        let info = location.symlink_metadata().map_err(|_| INVALID)?;
        let token = digest(
            json!([location, info.dev(), info.ino(), revisions])
                .to_string()
                .as_bytes(),
        );
        let Some(reviewed) = &reset.confirmation else {
            return Ok(MetadataResult::Confirm(token));
        };
        if reviewed != &token {
            return Err(changed.into());
        }
    } else if reset.confirmation.is_some() {
        return Err("The metadata reset selection changed. Select the items again.".into());
    }
    recheck(location, section, selected.into_iter(), true)?;
    let mut removed = 0;
    for index in &entries {
        if index
            .path
            .symlink_metadata()
            .is_ok_and(|m| revision(&m) == index.revision)
            && !index.path.parent().is_some_and(Path::is_symlink)
            && fs::remove_file(&index.path).is_ok()
        {
            removed += 1;
        }
    }
    if removed != entries.len() {
        if removed == 0 {
            return Err("Could not reset the selected update metadata.".into());
        }
        return Err(format!(
            "Reset {removed} of {} update metadata files. The remaining files could not be removed.",
            entries.len()
        ));
    }
    Ok(MetadataResult::Removed(removed as u64))
}

fn resolve_dependencies(items: &mut [Resource], indexes: &HashMap<&str, &metadata::Index>) {
    let mut mods = HashMap::new();
    let mut projects = HashMap::new();
    let mut candidates = items
        .iter()
        .filter(|item| !item.directory)
        .collect::<Vec<_>>();
    candidates.sort_by_key(|item| item.id.ends_with(".disabled"));
    for item in candidates {
        if !item.mod_id.is_empty() {
            mods.entry(item.mod_id.clone())
                .or_insert_with(|| item.id.clone());
        }
        if let Some(entry) = indexes.get(enabled_name(&item.id)) {
            projects
                .entry((entry.curseforge, entry.project.as_str()))
                .or_insert_with(|| (item.mod_id.clone(), item.id.clone()));
        }
    }
    for item in items {
        let mut manifest = std::mem::take(&mut item.requires)
            .into_iter()
            .filter_map(|id| mods.get(&id).map(|file| (id, file)))
            .collect::<HashMap<_, _>>();
        let mut dependencies = HashSet::new();
        if let Some(entry) = indexes.get(enabled_name(&item.id)) {
            for project in &entry.required {
                let Some((mod_id, file)) = projects.get(&(entry.curseforge, project.as_str()))
                else {
                    continue;
                };
                if let Some(preferred) = manifest.get_mut(mod_id) {
                    if preferred.ends_with(".disabled") {
                        *preferred = file;
                    }
                } else {
                    dependencies.insert(file.clone());
                }
            }
        }
        dependencies.extend(manifest.into_values().cloned());
        dependencies.remove(&item.id);
        item.requires.extend(dependencies);
    }
}

fn relations(resources: &[Resource], enable: bool) -> HashMap<DependencyId<'_>, HashSet<usize>> {
    if resources.iter().all(|item| item.requires.is_empty()) {
        return HashMap::new();
    }
    let files = resources
        .iter()
        .enumerate()
        .filter(|(_, item)| !item.directory)
        .map(|(index, item)| (item.id.as_str(), index))
        .collect::<HashMap<_, _>>();
    let mut relations = HashMap::new();
    for (index, item) in resources.iter().enumerate() {
        if item.directory {
            continue;
        }
        for required in &item.requires {
            let Some(&target) = files.get(required.as_str()) else {
                continue;
            };
            if resources[target].dependency_id() == item.dependency_id() {
                continue;
            }
            let (from, to) = if enable {
                (index, target)
            } else {
                (target, index)
            };
            relations
                .entry(resources[from].dependency_id())
                .or_insert_with(HashSet::new)
                .insert(to);
        }
    }
    relations
}

fn related<'a>(
    selected: &[&'a Resource],
    resources: &'a [Resource],
    enable: bool,
) -> Vec<&'a Resource> {
    let relations = relations(resources, enable);
    let selected_ids = selected
        .iter()
        .map(|item| item.dependency_id())
        .collect::<HashSet<_>>();
    let mut pending = selected_ids.iter().copied().collect::<Vec<_>>();
    let mut expanded = HashSet::new();
    let mut visited = HashSet::new();
    let mut result = Vec::new();
    while let Some(id) = pending.pop() {
        if !expanded.insert(id) {
            continue;
        }
        for &index in relations.get(&id).into_iter().flatten() {
            let resource = &resources[index];
            let key = resource.dependency_id();
            if !selected_ids.contains(&key) && visited.insert(&resource.id) {
                pending.push(key);
                if resource.id.ends_with(".disabled") == enable {
                    result.push(resource);
                }
            }
        }
    }
    result.sort_by_key(|r| &r.id);
    result
}

fn edit(
    location: &Path,
    section: &str,
    edit: &ResourceEdit,
    resources: &[Resource],
    indexes: &[metadata::Index],
) -> Reply<ResourceResult> {
    let (trash, enable) = match edit.action {
        ResourceAction::Trash => (true, false),
        ResourceAction::Enable(enabled) => (false, enabled),
    };
    let selected = check_selection(
        resources,
        &edit.files,
        trash,
        "The selected content changed. Select it again.",
    )?;
    let mut toggles = related(&selected, resources, enable);
    if !toggles.is_empty() {
        let revisions = selected
            .iter()
            .chain(&toggles)
            .map(|item| json!([item.id, item.selection_revision(&item.revision)]))
            .collect::<Vec<_>>();
        let token = digest(
            json!([
                location,
                if trash { "trash" } else { "enable" },
                enable,
                selected.len(),
                revisions
            ])
            .to_string()
            .as_bytes(),
        );
        let Some(choice) = edit
            .confirmation
            .as_ref()
            .filter(|reply| reply.token == token)
        else {
            let related = toggles
                .iter()
                .map(|r| {
                    if r.name == r.id {
                        r.id.clone()
                    } else {
                        format!("{} ({})", r.name, r.id)
                    }
                })
                .collect::<Vec<_>>();
            return Ok(ResourceResult::Confirm {
                token,
                related,
                enable,
            });
        };
        if !choice.apply {
            toggles.clear();
        }
    } else if edit.confirmation.is_some() {
        return Err("The installed mods changed. Select them again.".into());
    }
    if !trash {
        toggles.extend(
            selected
                .iter()
                .filter(|item| item.id.ends_with(".disabled") == enable),
        );
    }
    let mut changes: Vec<(String, String)> = Vec::new();
    for item in &toggles {
        let target = if enable {
            enabled_name(&item.id).to_owned()
        } else {
            format!("{}.disabled", item.id)
        };
        if !valid_name(&target) || location.join(&target).symlink_metadata().is_ok() {
            return Err(
                "Content with the new name already exists or the selected content changed.".into(),
            );
        }
        changes.push((item.id.clone(), target));
    }
    let folder = location.symlink_metadata().map_err(|_| INVALID)?;
    let current = || {
        location
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && (m.dev(), m.ino()) == (folder.dev(), folder.ino()))
    };
    let unchanged = |item: &Resource| {
        current()
            && location
                .join(&item.id)
                .symlink_metadata()
                .is_ok_and(|m| revision(&m) == item.revision)
    };
    recheck(
        location,
        section,
        selected.iter().chain(&toggles).copied(),
        false,
    )?;
    let rollback = |count: usize| -> Result<(), String> {
        for (index, (from, to)) in changes[..count].iter().enumerate().rev() {
            if !current()
                || !location
                    .join(to)
                    .symlink_metadata()
                    .is_ok_and(|m| (m.dev(), m.ino()) == toggles[index].identity)
            {
                return Err(
                    "The content changed during rollback. Refresh the folder before editing again."
                        .into(),
                );
            }
            rename_exclusive(&location.join(to), &location.join(from))?;
        }
        Ok(())
    };
    for (index, (from, to)) in changes.iter().enumerate() {
        if !unchanged(toggles[index]) {
            rollback(index)?;
            return Err("The selected content changed. Select it again.".into());
        }
        if rename_exclusive(&location.join(from), &location.join(to)).is_err() {
            rollback(index)?;
            return Err("Could not change whether the selected content is enabled.".into());
        }
    }
    if trash {
        for (count, item) in selected.iter().enumerate() {
            if !unchanged(item) || move_to_trash(&location.join(&item.id)).is_err() {
                if count == 0 {
                    rollback(changes.len())?;
                }
                return Err("Could not move all selected content to the Trash.".into());
            }
            let base = enabled_name(&item.id);
            if !location.join(base).exists() && !location.join(format!("{base}.disabled")).exists()
            {
                for index in indexes.iter().filter(|i| enabled_name(&i.filename) == base) {
                    if !index
                        .path
                        .symlink_metadata()
                        .is_ok_and(|m| revision(&m) == index.revision)
                        || move_to_trash(&index.path).is_err()
                    {
                        return Err("The selected content was moved to the Trash, but its metadata could not be moved.".into());
                    }
                }
            }
        }
        return Ok(ResourceResult::Trashed);
    }
    let mut order = if changes.is_empty() {
        Vec::new()
    } else {
        resources
            .iter()
            .map(|r| {
                changes
                    .iter()
                    .find(|(from, _)| from == &r.id)
                    .map_or(&r.id, |(_, to)| to)
            })
            .collect::<Vec<_>>()
    };
    order.sort_by_cached_key(|key| key.to_ascii_lowercase());
    let filename_order = order.into_iter().cloned().collect::<Vec<_>>();
    let status_order = if MODS.contains(&section) {
        Vec::new()
    } else {
        let mut order = filename_order.clone();
        order.sort_by_key(|name| !name.ends_with(".disabled"));
        order
    };
    let resource_changes = changes
        .into_iter()
        .zip(toggles)
        .map(|((from, to), item)| {
            let meta = location.join(&to).symlink_metadata().map_err(|_| INVALID)?;
            if !current() || (meta.dev(), meta.ino()) != item.identity {
                return Err("The selected content changed. Select it again.".into());
            }
            Ok(ResourceToggleChange {
                from,
                revision: item.selection_revision(&revision(&meta)),
                to,
                enabled: enable,
            })
        })
        .collect::<Reply<_>>()?;
    Ok(ResourceResult::Toggled(ResourceToggleResult {
        resource_changes,
        filename_order,
        status_order,
    }))
}

pub(super) fn list(
    engine: &Engine,
    instance: &Path,
    location: &Path,
    section: &str,
) -> Reply<ContentListing> {
    let Scan {
        config, mut items, ..
    } = scan(engine, instance, location, section, ScanPurpose::Display)?;
    let mut view = ContentListing {
        directory: location.to_owned(),
        column_preferences: columns::preferences(engine, &config, section)?,
        ..Default::default()
    };
    let mut rows = Vec::new();
    let mut budget = 768 * 1024;
    for item in &mut items {
        let meta = location
            .join(&item.id)
            .symlink_metadata()
            .map_err(|_| INVALID)?;
        if revision(&meta) != item.revision {
            return Err("The selected content changed. Select it again.".into());
        }
        let mut row = entry(location, &item.id, &meta, !item.directory);
        row.revision = item.selection_revision(&item.revision);
        row.name.clone_from(&item.name);
        row.modified = row.modified.saturating_add(meta.mtime_nsec() / 1_000_000);
        row.resource_details = Some(metadata::details(item));
        row.update_locked = section == "mods" && item.locked;
        if !item.issue.is_empty() {
            row.detail = Some(item.issue.clone());
        }
        if let Some(icon) = item.icon.take()
            && icon.len() <= budget
        {
            budget -= icon.len();
            if icon.len() <= 24 * 1024 {
                row.resource_icon = Some(icon);
            }
        }
        rows.push(row);
    }
    columns::cells(engine, instance, &mut rows, &items, section);
    view.items = rows;
    let global = engine.effective_global()?;
    if section == "mods" || is_pack(section) {
        view.update_channel = Some(
            config
                .get(channel_key(section))
                .cloned()
                .unwrap_or_else(|| "configured".into()),
        );
    }
    if section == "mods" {
        view.mod_update_checks_enabled = !flag(&global, "ModMetadataDisabled");
    }
    if MODS.contains(&section) {
        let game = crate::library::safe_game(instance)?;
        let has = |name: &str| {
            let path = game.join(name);
            !path.is_symlink()
                && names(&path).is_ok_and(|names| {
                    names.iter().any(|id| {
                        path.join(id)
                            .symlink_metadata()
                            .is_ok_and(|m| allowed(name, id, &m))
                    })
                })
        };
        view.mod_folders = Some(ModFolders {
            coremods: has("coremods"),
            nilmods: has("nilmods"),
        });
        let config = game.join("config");
        if !config.is_symlink() && config.is_dir() {
            view.config_directory = Some(config);
        }
    }
    if view
        .items
        .iter()
        .map(ContentItem::display_size)
        .sum::<usize>()
        > 12 * 1024 * 1024
    {
        return Err("The installed resource list is too large to display. Reduce the number of files in this folder.".into());
    }
    Ok(view)
}

impl ContentItem {
    fn display_size(&self) -> usize {
        let details = self.resource_details.as_ref().map_or(0, |d| {
            [
                &d.authors,
                &d.description,
                &d.homepage,
                &d.license,
                &d.provider,
                &d.version,
            ]
            .into_iter()
            .flatten()
            .map(String::len)
            .sum::<usize>()
        });
        std::mem::size_of::<Self>()
            + self.name.len()
            + self.id.len()
            + self.revision.len()
            + self.path.as_os_str().len()
            + self.detail.as_ref().map_or(0, String::len)
            + self.resource_icon.as_ref().map_or(0, Vec::len)
            + details
            + std::mem::size_of_val(self.resource_ranks.as_slice())
            + std::mem::size_of_val(self.resource_cells.as_slice())
            + self.resource_cells.iter().map(String::len).sum::<usize>()
    }
}

struct Scan {
    config: crate::Config,
    items: Vec<Resource>,
    indexes: Vec<metadata::Index>,
}

#[derive(PartialEq)]
enum ScanPurpose {
    Display,
    Reset,
    Export,
}

fn scan(
    engine: &Engine,
    instance: &Path,
    location: &Path,
    section: &str,
    purpose: ScanPurpose,
) -> Reply<Scan> {
    let reset = purpose == ScanPurpose::Reset;
    if !MODS.contains(&section) && !super::PACKS.contains(&section) {
        return Err(INVALID.into());
    }
    let (_, config) = columns::ConfigStamp::read(instance.join("instance.cfg"))?;
    let locks = mod_locks(&config);
    let global = engine.effective_global()?;
    let metadata_enabled = !flag(&global, "ModMetadataDisabled");
    let mut indexes = metadata::indexes(location, section, reset)?;
    let profile = engine.local_profile(instance);
    let version = if flag(&global, "ShowModIncompat") {
        profile.version.as_str()
    } else {
        ""
    };
    let mut resources = Vec::new();
    let paths = names(location)?;
    let mut index_by_name = HashMap::new();
    let revisions = metadata_revisions(&indexes);
    for index in &indexes {
        let base = enabled_name(&index.filename);
        if metadata_enabled {
            index_by_name.insert(base, index);
        }
    }
    for id in paths {
        let Ok(meta) = location.join(&id).symlink_metadata() else {
            continue;
        };
        if !allowed(section, &id, &meta) {
            continue;
        }
        let mut item = Resource {
            id,
            revision: revision(&meta),
            identity: (meta.dev(), meta.ino()),
            directory: meta.is_dir(),
            ..Default::default()
        };
        let base = enabled_name(&item.id);
        if let Some(revision) = revisions.get(base) {
            item.metadata_revision.clone_from(revision);
        }
        if !reset {
            let index = index_by_name.get(base).copied();
            metadata::inspect(&mut item, section, location, index, version);
            if purpose == ScanPurpose::Display {
                metadata::limit_display(&mut item);
            } else {
                item.name.retain(|c| !c.is_control() || c == '\n');
            }
            if section == "mods"
                && let Some(locked) = locks[enabled_name(&item.id)].as_bool()
            {
                item.locked = locked;
            }
        }
        resources.push(item);
    }
    if !reset && MODS.contains(&section) {
        resolve_dependencies(&mut resources, &index_by_name);
    }
    if !reset && !metadata_enabled {
        indexes.clear();
    }
    Ok(Scan {
        config,
        items: resources,
        indexes,
    })
}

fn resource_section(folder: &ContentFolder) -> Reply<&str> {
    match folder {
        ContentFolder::Worlds | ContentFolder::Screenshots => Err(INVALID.into()),
        _ => Ok(folder.key()),
    }
}

impl Engine {
    pub fn resource_columns(&self, folder: ContentFolder) -> Reply<ResourceColumnPreferences> {
        let instance = self.instance(self.editor_id()?)?;
        let section = resource_section(&folder)?;
        self.content_path(&instance, section, folder.world(), false)?;
        let (_, config) = columns::ConfigStamp::read(instance.join("instance.cfg"))?;
        columns::preferences(self, &config, section)
    }

    pub fn save_resource_columns(
        &self,
        (folder, edit): (ContentFolder, ColumnEdit),
    ) -> Reply<ResourceColumnPreferences> {
        resource_section(&folder)?;
        self.modify_content(&folder, false, |instance, _, section| {
            columns::save_columns(self, instance, section, edit)
        })
    }

    pub fn save_resource_sort(
        &self,
        (folder, edit): (ContentFolder, SortEdit),
    ) -> Reply<ResourceSort> {
        resource_section(&folder)?;
        self.modify_content(&folder, false, |instance, _, section| {
            columns::save_sort(self, instance, section, edit)
        })
    }

    pub fn set_resource_channel(&self, (folder, channel): (ContentFolder, String)) -> Reply<()> {
        if !(folder == ContentFolder::Mods || is_pack(folder.key()))
            || !matches!(
                channel.as_str(),
                "configured" | "release" | "beta" | "alpha"
            )
        {
            return Err("Choose a supported update channel.".into());
        }
        self.modify_content(&folder, false, |instance, _, section| {
            let (stamp, mut config) = columns::ConfigStamp::read(instance.join("instance.cfg"))?;
            config.insert(channel_key(section).into(), channel);
            stamp.save(&config)
        })
    }

    pub fn set_mod_update_lock(&self, (id, locked): (String, bool)) -> Reply<()> {
        self.modify_content(
            &ContentFolder::Mods,
            false,
            |instance, location, section| {
                let error = "Choose one installed mod to change its update lock.";
                let base = enabled_name(&id);
                if !valid_name(&id)
                    || !location
                        .join(&id)
                        .symlink_metadata()
                        .is_ok_and(|m| regular(&m) && allowed(section, &id, &m))
                    || (location.join(base).exists()
                        && location.join(format!("{base}.disabled")).exists())
                {
                    return Err(error.into());
                }
                let (stamp, mut config) =
                    columns::ConfigStamp::read(instance.join("instance.cfg"))?;
                let mut locks = mod_locks(&config);
                locks[base] = json!(locked);
                config.insert("SheepModUpdateLocks".into(), locks.to_string());
                stamp.save(&config)
            },
        )
    }

    pub fn edit_resources(
        &self,
        (folder, request): (ContentFolder, ResourceEdit),
    ) -> Reply<ResourceResult> {
        self.modify_content(&folder, false, |instance, location, section| {
            let assets = scan(self, instance, location, section, ScanPurpose::Display)?;
            edit(location, section, &request, &assets.items, &assets.indexes)
        })
    }

    pub fn reset_resource_metadata(
        &self,
        (folder, request): (ContentFolder, ResetMetadata),
    ) -> Reply<MetadataResult> {
        self.modify_content(&folder, false, |instance, location, section| {
            let assets = scan(self, instance, location, section, ScanPurpose::Reset)?;
            reset_metadata(location, section, &request, &assets.items, &assets.indexes)
        })
    }

    pub fn export_mod_metadata(
        &self,
        (folder, request): (ContentFolder, ResourceExport),
    ) -> Reply<(String, u64)> {
        let section = folder.key();
        if !MODS.contains(&section) {
            return Err("Choose installed mods to export.".into());
        }
        let instance = self.instance(self.editor_id()?)?;
        let location = self.content_path(&instance, section, None, false)?;
        let assets = scan(self, &instance, &location, section, ScanPurpose::Export)?;
        export::write(&assets.items, &assets.indexes, &request)
    }

    pub(crate) fn installed_modrinth_projects(&self, id: &str) -> Reply<BTreeSet<String>> {
        let instance = self.instance(id)?;
        let location = self.content_path(&instance, "mods", None, false)?;
        let mut installed = BTreeSet::new();
        if flag(&self.effective_global()?, "ModMetadataDisabled") {
            return Ok(installed);
        }
        let indexes = metadata::indexes(&location, "mods", false)?;
        let mut by_filename = HashMap::new();
        for index in &indexes {
            by_filename
                .entry(enabled_name(&index.filename))
                .and_modify(|value| *value = None)
                .or_insert(Some(index));
        }
        for name in names(&location)? {
            let base = enabled_name(&name);
            let Some(Some(index)) = by_filename.get(base) else {
                continue;
            };
            if !index.curseforge
                && location
                    .join(&name)
                    .symlink_metadata()
                    .is_ok_and(|meta| allowed("mods", &name, &meta))
            {
                installed.insert(index.project.clone());
            }
        }
        Ok(installed)
    }

    pub(crate) fn installed_resource(
        &self,
        id: &str,
        section: &str,
        world: Option<&WorldSelection>,
        filename: &str,
    ) -> Reply<InstalledResource> {
        if !MODS.contains(&section) && !super::PACKS.contains(&section) {
            return Err(INVALID.into());
        }
        let instance = self.instance(id)?;
        let location = self.content_path(&instance, section, world, false)?;
        let (_, config) = columns::ConfigStamp::read(instance.join("instance.cfg"))?;
        let indexes = metadata::indexes(&location, section, true)?;
        update_info(&location, section, filename, &indexes, &mod_locks(&config))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preflight_rechecks_indexes_after_the_resource_scan() {
        let folder = tempfile::tempdir().unwrap();
        let location = folder.path();
        let archive = location.join("Aster.zip");
        let index = location.join("Aster.pw.toml");
        fs::write(&archive, b"fixture").unwrap();
        let meta = archive.symlink_metadata().unwrap();
        let resource = Resource {
            id: "Aster.zip".into(),
            revision: revision(&meta),
            identity: (meta.dev(), meta.ino()),
            ..Default::default()
        };
        let request = ResourceEdit {
            files: vec![FileSelection {
                id: resource.id.clone(),
                revision: resource.revision.clone(),
            }],
            action: ResourceAction::Trash,
            confirmation: None,
        };
        let indexes = metadata::indexes(location, "shaderpacks", false).unwrap();
        fs::write(
            &index,
            r#"filename = "Aster.zip.disabled"
[download]
mode = "url"
[update.modrinth]
mod-id = "aster"
"#,
        )
        .unwrap();
        assert_eq!(
            edit(location, "shaderpacks", &request, &[resource], &indexes).unwrap_err(),
            "The selected content or update metadata changed. Select the items again."
        );
        assert_eq!(fs::read(archive).unwrap(), b"fixture");
        assert!(index.is_file());
    }

    #[test]
    fn replacement_of_related_mod_invalidates_confirmed_toggle() {
        let folder = tempfile::tempdir().unwrap();
        let mods = folder.path();
        let mut resources = Vec::new();
        for id in ["Base.jar", "Child.jar"] {
            let path = mods.join(id);
            fs::write(&path, b"original").unwrap();
            let meta = path.symlink_metadata().unwrap();
            resources.push(Resource {
                id: id.into(),
                name: id.into(),
                revision: revision(&meta),
                identity: (meta.dev(), meta.ino()),
                ..Default::default()
            });
        }
        resources[1].requires.push("Base.jar".into());
        let mut params = ResourceEdit {
            files: vec![FileSelection {
                id: "Base.jar".into(),
                revision: revision(&mods.join("Base.jar").symlink_metadata().unwrap()),
            }],
            action: ResourceAction::Enable(false),
            confirmation: None,
        };
        let ResourceResult::Confirm { token, .. } =
            edit(mods, "mods", &params, &resources, &[]).unwrap()
        else {
            panic!("expected related mods")
        };
        params.confirmation = Some(RelatedChoice { token, apply: true });
        fs::rename(mods.join("Child.jar"), mods.join("old")).unwrap();
        fs::write(mods.join("Child.jar"), b"replacement").unwrap();
        assert!(edit(mods, "mods", &params, &resources, &[]).is_err());
        assert_eq!(fs::read(mods.join("Child.jar")).unwrap(), b"replacement");
        assert_eq!(fs::read(mods.join("Base.jar")).unwrap(), b"original");
        assert!(!mods.join("Child.jar.disabled").exists());
        assert!(!mods.join("Base.jar.disabled").exists());
    }
}

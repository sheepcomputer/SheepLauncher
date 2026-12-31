use super::{MODS, Resource, metadata, valid_name};
use crate::content::{
    ColumnEdit, ContentItem, ResourceColumn, ResourceColumnPreferences, ResourceSort, SortEdit,
};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{Config, Engine, Reply, settings::flag, write_config};
use serde_json::{Value, json};
use std::{cmp::Ordering, collections::HashSet, path::PathBuf};

fn headings(section: &str) -> &'static [&'static str] {
    if MODS.contains(&section) {
        &[
            "Enable",
            "Name",
            "Version",
            "Last Modified",
            "Provider",
            "Size",
            "Side",
            "Loaders",
            "Minecraft Versions",
            "Release Type",
            "Requires",
            "Required By",
            "File Name",
        ]
    } else if section == "resourcepacks" {
        &[
            "Enable",
            "Name",
            "Version",
            "Pack Format",
            "Last Modified",
            "Provider",
            "Size",
            "File Name",
        ]
    } else if section == "datapacks" {
        &[
            "Enable",
            "Name",
            "Version",
            "Pack Format",
            "Last Modified",
            "Size",
            "File Name",
        ]
    } else {
        &[
            "Enable",
            "Name",
            "Version",
            "Last Modified",
            "Provider",
            "Size",
            "File Name",
        ]
    }
}

fn key(section: &str, property: &str) -> String {
    format!("UI/{section}_Page/{property}")
}

fn visibility(engine: &Engine, config: &Config, section: &str) -> Result<Value, String> {
    let global = engine.global()?;
    let source = if flag(config, &key(section, "ColumnsOverride")) {
        config
    } else {
        &global
    };
    let default = if MODS.contains(&section) {
        json!({"Version":true})
    } else {
        json!({"Size":true})
    };
    Ok(source
        .get(&key(section, "ColumnsVisibility"))
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(Value::is_object)
        .unwrap_or(default))
}

fn visible(section: &str, column: &str, visibility: &Value) -> bool {
    headings(section).contains(&column)
        && (!MODS.contains(&section) || !matches!(column, "Enable" | "Requires" | "Required By"))
        && (matches!(column, "Enable" | "Name") || visibility[column] == true)
}

fn sort(config: &Config, section: &str, visibility: &Value) -> ResourceSort {
    let key_sort = key(section, "SortColumn");
    let column = config
        .get(&key_sort)
        .map(String::as_str)
        .unwrap_or("Name ^");
    if column == "Manual" && MODS.contains(&section) {
        let manual_order = config
            .get(&key(section, "ManualOrder"))
            .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
            .unwrap_or_default();
        return ResourceSort {
            column: "Manual".into(),
            descending: false,
            manual_order,
        };
    }
    let name = column
        .strip_suffix(" ^")
        .or_else(|| column.strip_suffix(" v"))
        .unwrap_or(column);
    let allowed = visible(section, name, visibility);
    ResourceSort {
        column: if allowed { name } else { "Name" }.to_owned(),
        descending: allowed && column.ends_with(" v"),
        manual_order: Vec::new(),
    }
}

pub(super) fn preferences(
    engine: &Engine,
    config: &Config,
    section: &str,
) -> Reply<ResourceColumnPreferences> {
    let visibility = visibility(engine, config, section)?;
    let resource_columns = headings(section)
        .iter()
        .map(|&name| {
            let hideable = !matches!(name, "Enable" | "Name");
            ResourceColumn {
                key: name.to_owned(),
                label: if name == "Enable" { "Status" } else { name }.to_owned(),
                hideable,
                shown: !hideable || visibility[name] == true,
            }
        })
        .collect();
    Ok(ResourceColumnPreferences {
        resource_columns,
        override_resource_columns: flag(config, &key(section, "ColumnsOverride")),
        resource_sort: Some(sort(config, section, &visibility)),
    })
}

pub(super) struct ConfigStamp {
    path: PathBuf,
    directory: (u64, u64),
    revision: Option<String>,
}

impl ConfigStamp {
    pub(super) fn read(path: PathBuf) -> Result<(Self, Config), String> {
        let directory = path
            .parent()
            .ok_or("Invalid configuration directory.")?
            .linked_snapshot()
            .map_err(|e| e.to_string())?;
        if !directory.is_dir() {
            return Err("Invalid configuration directory.".into());
        }
        let revision = match path.linked_snapshot() {
            Ok(m) => Some(crate::content::revision(&m)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        let config = crate::read_config(&path)?;
        Ok((
            Self {
                path,
                directory: (directory.dev(), directory.ino()),
                revision,
            },
            config,
        ))
    }

    pub(super) fn save(&self, config: &Config) -> Result<(), String> {
        let directory = self.path.parent().and_then(|p| p.linked_snapshot().ok());
        let unchanged = match self.path.linked_snapshot() {
            Ok(m) => {
                crate::content::regular(&m)
                    && crate::platform_fs::writable(&m)
                    && self.revision.as_ref() == Some(&crate::content::revision(&m))
            }
            Err(e) => e.kind() == std::io::ErrorKind::NotFound && self.revision.is_none(),
        };
        if !unchanged
            || !directory.is_some_and(|m| m.is_dir() && (m.dev(), m.ino()) == self.directory)
        {
            return Err(
                "Could not save the resource preferences. Check the configuration and try again."
                    .into(),
            );
        }
        write_config(&self.path, config)
    }
}

pub(super) fn save_sort(
    engine: &Engine,
    instance: &std::path::Path,
    section: &str,
    edit: SortEdit,
) -> Reply<ResourceSort> {
    let (stamp, mut config) = ConfigStamp::read(instance.join("instance.cfg"))?;
    let visibility = visibility(engine, &config, section)?;
    let sort_key = key(section, "SortColumn");
    match edit {
        SortEdit::Column { column, descending } => {
            if !visible(section, &column, &visibility) {
                return Err("Choose a visible resource sort column.".into());
            }
            config.insert(
                sort_key,
                format!("{column} {}", if descending { "v" } else { "^" }),
            );
            stamp.save(&config).map_err(|_| "Could not save the resource sort order. Check the instance configuration and try again.")?;
        }
        SortEdit::Manual(order) => {
            let error = "Could not save the mod row order.";
            let mut seen = HashSet::new();
            if !MODS.contains(&section)
                || !(2..=8192).contains(&order.len())
                || order.iter().any(|id| !valid_name(id) || !seen.insert(id))
            {
                return Err(error.into());
            }
            config.insert(sort_key, "Manual".into());
            config.insert(
                key(section, "ManualOrder"),
                serde_json::to_string(&order).map_err(|_| error)?,
            );
            stamp.save(&config).map_err(|_| "Could not save the mod row order. Check the instance configuration and try again.")?;
        }
    }
    Ok(sort(&config, section, &visibility))
}

pub(super) fn save_columns(
    engine: &Engine,
    instance: &std::path::Path,
    section: &str,
    edit: ColumnEdit,
) -> Reply<ResourceColumnPreferences> {
    let (stamp, mut config) = ConfigStamp::read(instance.join("instance.cfg"))?;
    let mut visibility = visibility(engine, &config, section)?;
    let override_key = key(section, "ColumnsOverride");
    let visibility_key = key(section, "ColumnsVisibility");
    match edit {
        ColumnEdit::Override(enabled) => {
            if enabled {
                config.insert_default(visibility_key, || visibility.to_string());
            }
            config.insert(override_key, enabled.to_string());
            stamp.save(&config)?;
        }
        ColumnEdit::Visibility {
            column,
            visible: show,
        } => {
            if !headings(section).contains(&column.as_str())
                || matches!(column.as_str(), "Enable" | "Name")
            {
                return Err("Choose a column visibility setting.".into());
            }
            visibility[column] = json!(show);
            if flag(&config, &override_key) {
                config.insert(visibility_key, visibility.to_string());
                stamp.save(&config)?;
            } else {
                let (global_stamp, mut global) =
                    ConfigStamp::read(engine.data.join("sheeplauncher.cfg"))?;
                global.insert(visibility_key, visibility.to_string());
                global_stamp.save(&global)?;
            }
        }
    }
    preferences(engine, &config, section)
}

mod size;

fn stamp(timestamp: i64) -> String {
    let seconds = timestamp.div_euclid(1000);
    let mut date = std::mem::MaybeUninit::<libc::tm>::uninit();
    #[cfg(unix)]
    let failed = unsafe { libc::localtime_r(&seconds, date.as_mut_ptr()) }.is_null();
    #[cfg(windows)]
    let failed = unsafe { libc::localtime_s(date.as_mut_ptr(), &seconds) } != 0;
    if failed {
        return String::new();
    }
    let date = unsafe { date.assume_init() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        date.tm_year + 1900,
        date.tm_mon + 1,
        date.tm_mday,
        date.tm_hour,
        date.tm_min
    )
}

fn compare_game_versions(left: &str, right: &str) -> Ordering {
    let mut left = left.split(", ").filter(|part| !part.is_empty());
    let mut right = right.split(", ").filter(|part| !part.is_empty());
    loop {
        match (left.next(), right.next()) {
            (Some(a), Some(b)) => {
                let order = crate::metadata::Profile::compare_versions(a.trim(), b.trim());
                if !order.is_eq() {
                    return order;
                }
            }
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return Ordering::Equal,
        }
    }
}

fn size_key(item: &Resource, row: &ContentItem) -> (bool, u64) {
    if !item.directory {
        return (true, row.size);
    }
    let count = std::fs::read_dir(&row.path)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !entry.file_name().as_encoded_bytes().starts_with(b"."))
        .count();
    (false, count as u64)
}

pub(super) fn cells(
    engine: &Engine,
    instance: &std::path::Path,
    rows: &mut [ContentItem],
    items: &[Resource],
    section: &str,
) {
    let columns = headings(section);
    let mut ranks = vec![vec![0; columns.len()]; rows.len()];
    let mut values = vec![Vec::new(); rows.len()];
    let sizes = items
        .iter()
        .zip(rows.iter())
        .map(|(item, row)| size_key(item, row))
        .collect::<Vec<_>>();
    let formatter = size::Formatter::new(engine, instance);
    let requirements = super::relations(items, true);
    let dependents = super::relations(items, false);
    for (column, &name) in columns.iter().enumerate() {
        let mut indexes = (0..items.len()).collect::<Vec<_>>();
        for (index, item) in items.iter().enumerate() {
            let value = match name {
                "Name" => item.name.clone(),
                "Enable" => if item.id.ends_with(".disabled") {
                    "Disabled"
                } else {
                    "Enabled"
                }
                .into(),
                "Version" => item.version.clone(),
                "Provider" if item.provider.is_empty() => "Unknown".into(),
                "Provider" => item.provider.clone(),
                "Last Modified" => stamp(rows[index].modified),
                "Size" => match sizes[index] {
                    (true, bytes) => formatter.format(bytes),
                    (false, 1) => "1 item".into(),
                    (false, count) => format!("{count} items"),
                },
                "Side" if item.provider.is_empty() => "both".into(),
                "Side" => item.side.clone(),
                "Loaders" if item.provider.is_empty() => String::new(),
                "Loaders" => item.loaders.clone(),
                "Minecraft Versions" => item.supported.clone(),
                "Release Type" if item.provider.is_empty() => "Unknown".into(),
                "Release Type" => item.release.clone(),
                "Requires" => requirements
                    .get(&item.dependency_id())
                    .map_or(0, HashSet::len)
                    .to_string(),
                "Required By" => dependents
                    .get(&item.dependency_id())
                    .map_or(0, HashSet::len)
                    .to_string(),
                "Pack Format" => item
                    .format
                    .map(|format| format.display(section))
                    .unwrap_or_default(),
                "File Name" => item.id.clone(),
                _ => String::new(),
            };
            values[index].push(metadata::display(&value, 256));
        }
        if matches!(name, "Version" | "Minecraft Versions") {
            indexes.sort_by(|&left, &right| {
                let order = if name == "Version" {
                    crate::metadata::Profile::compare_versions(
                        &items[left].version,
                        &items[right].version,
                    )
                } else {
                    compare_game_versions(&items[left].supported, &items[right].supported)
                };
                order.then_with(|| values[left][column].cmp(&values[right][column]))
            });
        } else {
            indexes.sort_by_cached_key(|&index| match name {
                "Last Modified" => {
                    format!("{:020}", rows[index].modified as i128 - i64::MIN as i128)
                }
                "Size" => format!("{}{:020}", sizes[index].0 as u8, sizes[index].1),
                "Name" => {
                    let name = values[index][column].to_lowercase();
                    name.strip_prefix("the ")
                        .or_else(|| name.strip_prefix("teh "))
                        .unwrap_or(&name)
                        .trim()
                        .to_owned()
                }
                "Pack Format" => format!(
                    "{:020}",
                    items[index]
                        .format
                        .and_then(|format| format.numeric())
                        .unwrap_or_default()
                ),
                "Requires" | "Required By" => format!(
                    "{:020}",
                    values[index][column].parse::<u64>().unwrap_or_default()
                ),
                _ => values[index][column].to_lowercase(),
            });
        }
        for (rank, index) in indexes.into_iter().enumerate() {
            ranks[index][column] = rank as i32;
        }
    }
    for (i, row) in rows.iter_mut().enumerate() {
        row.resource_ranks = std::mem::take(&mut ranks[i]);
        row.resource_cells = std::mem::take(&mut values[i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_columns_use_complete_numeric_versions_and_normalized_game_lists() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let instance = engine.data.join("instances/Seed");
        let mods = instance.join("minecraft/mods");
        let index = mods.join(".index");
        std::fs::create_dir_all(&index).unwrap();
        std::fs::write(
            instance.join("instance.cfg"),
            "InstanceType=OneSix\nname=Seed\n",
        )
        .unwrap();
        for (name, version, games) in [
            ("A", "1.10", json!(["1.10", "1.9", "1.10", ""])),
            ("B", "1.9", json!(["1.9", "1.8"])),
            ("C", "1.10-rc1", json!(["1.9"])),
        ] {
            std::fs::write(mods.join(format!("{name}.jar")), b"fixture").unwrap();
            let metadata = format!(
                r#"name = "{name}"
filename = "{name}.jar"
x-prismlauncher-version-number = "{version}"
x-prismlauncher-mc-versions = {games}
[download]
mode = "url"
[update.modrinth]
mod-id = "{name}"
version = "fixture"
"#
            );
            std::fs::write(index.join(format!("{name}.pw.toml")), metadata).unwrap();
        }
        let items = engine
            .content_for("Seed", &crate::content::ContentFolder::Mods)
            .unwrap()
            .items;
        assert_eq!(items.len(), 3);
        let column = |name| {
            headings("mods")
                .iter()
                .position(|&key| key == name)
                .unwrap()
        };
        let versions = column("Version");
        let games = column("Minecraft Versions");
        assert_eq!(items[0].resource_cells[games], "1.9, 1.10");
        for (item, version_rank, game_rank) in [(0, 2, 2), (1, 0, 0), (2, 1, 1)] {
            assert_eq!(items[item].resource_ranks[versions], version_rank);
            assert_eq!(items[item].resource_ranks[games], game_rank);
        }
    }

    #[test]
    fn preferences_preserve_external_changes_to_config() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("instance.cfg");
        std::fs::write(&path, b"name=Original\n").unwrap();
        let (stamp, mut config) = ConfigStamp::read(path.clone()).unwrap();
        config.insert("notes".into(), "New".into());
        std::fs::write(&path, b"name=Changed externally\n").unwrap();
        assert!(stamp.save(&config).is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"name=Changed externally\n");
    }
}

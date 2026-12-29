use super::{Instance, Library, QuickPlay, config_snapshot, safe_game};
use crate::{
    Engine, Reply, safe_name,
    settings::{flag, number, system_memory},
};
use serde_json::Value;
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub(crate) const LOADERS: &[(&str, &str, &str)] = &[
    ("neoforge", "NeoForge", "net.neoforged"),
    ("forge", "Forge", "net.minecraftforge"),
    ("liteloader", "LiteLoader", "com.mumfrey.liteloader"),
    ("fabric", "Fabric", "net.fabricmc.fabric-loader"),
    ("quilt", "Quilt", "org.quiltmc.quilt-loader"),
    ("babric", "Babric", ""),
    ("bta-babric", "BTA (Babric)", ""),
    ("legacy-fabric", "Legacy Fabric", ""),
    ("ornithe", "Ornithe", ""),
    ("rift", "Rift", ""),
];

#[derive(Default)]
pub(crate) struct Profile {
    pub(crate) version: String,
    pub(crate) loaders: Vec<&'static str>,
    pub(crate) traits: HashSet<String>,
}

impl Profile {
    pub(crate) fn supported_loaders(&self) -> Vec<&'static str> {
        LOADERS
            .iter()
            .filter_map(|(id, _, _)| {
                (self.loaders.contains(id)
                    || (*id == "fabric" && self.loaders.contains(&"quilt"))
                    || (*id == "forge"
                        && self.version == "1.20.1"
                        && self.loaders.contains(&"neoforge")))
                .then_some(*id)
            })
            .collect()
    }

    pub(crate) fn quick_play(&self) -> bool {
        self.traits.contains("feature:is_quick_play_singleplayer")
    }
}

fn document(file: &Path) -> Value {
    config_snapshot(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn component_traits(path: &Path) -> Vec<String> {
    let info = document(path);
    info["+traits"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(info["traits"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

impl Engine {
    pub(crate) fn local_profile(&self, path: &Path) -> Profile {
        self.profile_for_listing(path, &mut HashMap::new())
    }

    fn profile_for_listing(
        &self,
        path: &Path,
        shared: &mut HashMap<PathBuf, Vec<String>>,
    ) -> Profile {
        let manifest = document(&path.join("mmc-pack.json"));
        let mut profile = Profile::default();
        let mut installed = HashSet::new();
        let mut seen = HashSet::new();
        for component in manifest["components"].as_array().into_iter().flatten() {
            let Some(uid) = component["uid"].as_str().filter(|s| safe_name(s)) else {
                continue;
            };
            if !seen.insert(uid) {
                continue;
            }
            let requested = component["version"].as_str().unwrap_or_default();
            let version = component["cachedVersion"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(requested);
            if uid == "net.minecraft" {
                profile.version = version.into();
            }
            if !crate::metadata::enabled(component) {
                continue;
            }
            installed.insert(uid);
            let patch = path.join("patches").join(format!("{uid}.json"));
            let meta = self.data.join("meta").join(uid);
            if !path.join("patches").is_symlink() && patch.is_file() {
                profile.traits.extend(component_traits(&patch));
            } else if safe_name(version)
                && !self.data.join("meta").is_symlink()
                && !meta.is_symlink()
            {
                let traits = shared
                    .entry(meta.join(format!("{version}.json")))
                    .or_insert_with_key(|file| component_traits(file));
                profile.traits.extend(traits.iter().cloned());
            }
        }
        profile.loaders = LOADERS
            .iter()
            .filter_map(|(id, _, uid)| installed.contains(uid).then_some(*id))
            .collect();
        profile
    }
}

fn total_playtime(config: &crate::Config, elapsed: Option<u64>) -> u64 {
    number(config, "totalTimePlayed").saturating_add(elapsed.unwrap_or_default())
}

fn duration(seconds: u64, without_days: bool) -> String {
    let minutes = seconds / 60 % 60;
    let hours = seconds / 3600;
    if hours == 0 {
        format!("{minutes}min {}s", seconds % 60)
    } else if hours < 24 || without_days {
        format!("{hours}h {minutes}min")
    } else {
        format!("{}d {}h {minutes}min", hours / 24, hours % 24)
    }
}

#[cfg(target_os = "macos")]
fn compare_names(a: &str, b: &str) -> Ordering {
    use core_foundation::{base::TCFType, string::CFString};
    use core_foundation_sys::string::{
        CFStringCompare, kCFCompareCaseInsensitive, kCFCompareLocalized, kCFCompareNonliteral,
        kCFCompareNumerically,
    };

    let left = CFString::new(a);
    let right = CFString::new(b);
    let options = kCFCompareLocalized
        | kCFCompareCaseInsensitive
        | kCFCompareNumerically
        | kCFCompareNonliteral;
    unsafe {
        CFStringCompare(
            left.as_concrete_TypeRef(),
            right.as_concrete_TypeRef(),
            options,
        )
    }
    .into()
}

#[cfg(not(target_os = "macos"))]
fn compare_names(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let mut left = a.as_str();
    let mut right = b.as_str();
    while let (Some(l), Some(r)) = (left.chars().next(), right.chars().next()) {
        if l.is_ascii_digit() && r.is_ascii_digit() {
            let lnum = left.trim_start_matches(|c: char| c.is_ascii_digit());
            let rnum = right.trim_start_matches(|c: char| c.is_ascii_digit());
            let a = left[..left.len() - lnum.len()].trim_start_matches('0');
            let b = right[..right.len() - rnum.len()].trim_start_matches('0');
            let order = a.len().cmp(&b.len()).then_with(|| a.cmp(b));
            if order != Ordering::Equal {
                return order;
            }
            left = lnum;
            right = rnum;
        } else if l != r {
            return l.cmp(&r);
        } else {
            left = &left[l.len_utf8()..];
            right = &right[r.len_utf8()..];
        }
    }
    left.len().cmp(&right.len())
}

struct SortKey<'a> {
    name: &'a str,
    last_launch: u64,
    play_time: u64,
}

impl<'a> SortKey<'a> {
    fn of(instance: &'a Instance) -> Self {
        Self {
            name: &instance.name,
            last_launch: instance.last_launch,
            play_time: instance.play_time,
        }
    }

    fn compare(&self, other: &Self, mode: &str) -> Ordering {
        match mode {
            "LastLaunch" => other.last_launch.cmp(&self.last_launch),
            "Playtime" => other
                .play_time
                .cmp(&self.play_time)
                .then_with(|| compare_names(self.name, other.name)),
            _ => compare_names(self.name, other.name),
        }
    }
}

#[cfg(target_os = "macos")]
fn filesystem(path: &Path) -> String {
    let Ok(info) = rustix::fs::statfs(path) else {
        return "UNKNOWN".into();
    };
    let bytes = info
        .f_fstypename
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| *b as u8)
        .collect::<Vec<_>>();
    match String::from_utf8_lossy(&bytes)
        .to_ascii_uppercase()
        .as_str()
    {
        "MSDOS" | "EXFAT" => "FAT".into(),
        "APFS" => "APFS".into(),
        "HFS" => "HFS".into(),
        "NFS" => "NFS".into(),
        _ => "UNKNOWN".into(),
    }
}

#[cfg(not(target_os = "macos"))]
fn filesystem(path: &Path) -> String {
    match rustix::fs::statfs(path).ok().map(|info| info.f_type as u64) {
        Some(0x9123683e) => "BTRFS",
        Some(0x58465342) => "XFS",
        Some(0xEF53) => "EXT2/3/4",
        Some(0x4d44 | 0x2011bab0) => "FAT",
        _ => "UNKNOWN",
    }
    .into()
}

pub(super) fn capabilities(source: &Path, target: &Path) -> (String, bool, bool, bool) {
    let fs = filesystem(source);
    let same_device = source
        .metadata()
        .ok()
        .zip(target.metadata().ok())
        .is_some_and(|(a, b)| a.dev() == b.dev());
    let link = fs != "FAT" && (same_device || filesystem(target) != "FAT");
    let clone = same_device && matches!(fs.as_str(), "APFS" | "XFS" | "BTRFS");
    (fs, link, link && same_device, clone)
}

fn supports_demo(version: &str) -> bool {
    let mut parts = version
        .split('.')
        .map(|v| v.parse::<u32>().unwrap_or_default());
    (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    ) >= (1, 3, 1)
}

impl Engine {
    pub fn instances_creation_position(&self, (name, group): (String, String)) -> Reply<usize> {
        let name = name.trim();
        let group = group.trim();
        let mode = &self.effective_global()?["InstSortMode"];
        let groups = self.listing_groups();
        let mut index = 0;
        let proposed = SortKey {
            name,
            last_launch: 0,
            play_time: 0,
        };
        for (id, path) in self.instance_folders()? {
            if groups.group_of(&id) != group {
                continue;
            }
            let (config, elapsed) = self.config_with_playtime(&id, &path)?;
            let existing = SortKey {
                name: config
                    .get("name")
                    .map(String::as_str)
                    .unwrap_or("Unnamed Instance"),
                last_launch: number(&config, "lastLaunchTime"),
                play_time: total_playtime(&config, elapsed),
            };
            if proposed.compare(&existing, mode) != Ordering::Less {
                index += 1;
            }
        }
        Ok(index)
    }

    pub async fn instances(&self) -> Result<Library, String> {
        self.background(Self::load_library).await
    }

    pub(crate) fn load_library(&self) -> Result<Library, String> {
        let _guard = self.library_mutation()?;

        let global = self.effective_global()?;
        let groups = self.listing_groups();
        let roots = self.roots()?;
        self.watch_instances(&roots);
        let target = &roots[0];
        let icons = self.custom_icons();
        let without_days = flag(&global, "ShowGameTimeWithoutDays");
        let mut total = 0_u64;
        let mut rows = Vec::new();
        let mut shared_traits = HashMap::new();
        let folders = Self::instance_folders_in(&roots, super::RootScan::Available)?;
        for (id, path) in folders.entries {
            let directory_identity =
                super::identity(&path.symlink_metadata().map_err(|e| e.to_string())?);
            let (mut config, elapsed) = self.config_with_playtime(&id, &path)?;
            let _ = self.ensure_uuid(&id, &path, directory_identity, &mut config);
            let profile = self.profile_for_listing(&path, &mut shared_traits);
            let values = Self::effective_for_profile(&config, global.clone(), &profile);
            let game = safe_game(&path).ok();
            let running = self.running(&id);
            let locked = game.is_none() || running || self.instance_locked(&path);
            let (resource, texture) = profile.pack_support();
            let (filesystem, link, hard_link, clone) = capabilities(&path, target);
            let maximum = flag(&values, "LaunchMaximized");
            let width = number(&values, "MinecraftWinWidth");
            let height = number(&values, "MinecraftWinHeight");
            let window_size = match (u32::try_from(width), u32::try_from(height)) {
                (Ok(w), Ok(h)) if flag(&config, "OverrideWindow") && !maximum && w > 0 && h > 0 => {
                    Some([w, h])
                }
                _ => None,
            };
            let memory = |key| flag(&values, "OverrideMemory").then(|| number(&values, key));
            let playtime = total_playtime(&values, elapsed);
            let count_game_time = flag(&values, "CountGameTime");
            if count_game_time {
                total = total.saturating_add(playtime);
            }
            let icon = config.get("iconKey").map(String::as_str).unwrap_or("grass");
            let icon = crate::icons::current_key(icon);
            let icon = if crate::icons::builtin(icon) || icons.iter().any(|item| item.key == icon) {
                icon
            } else {
                "grass"
            };
            let quick_play = if !flag(&values, "JoinServerOnLaunch") {
                None
            } else if !values["JoinServerOnLaunchAddress"].is_empty() {
                Some(QuickPlay::Server(
                    values["JoinServerOnLaunchAddress"].clone(),
                ))
            } else if !values["JoinWorldOnLaunch"].is_empty() {
                Some(QuickPlay::World(values["JoinWorldOnLaunch"].clone()))
            } else {
                None
            };
            let group = groups.group_of(&id);
            rows.push(Instance {
                id,
                directory_identity,
                ambiguous_uuid: config.get("uuid").is_some_and(|uuid| {
                    folders.duplicate_uuids.contains(&uuid.to_ascii_lowercase())
                }),
                uuid: config.get("uuid").cloned().unwrap_or_default(),
                name: config
                    .get("name")
                    .cloned()
                    .unwrap_or_else(|| "Unnamed Instance".into()),
                path,
                game_root: game.unwrap_or_default(),
                group: (!group.is_empty()).then(|| group.to_owned()),
                last_launch: number(&values, "lastLaunchTime"),
                supports_demo: supports_demo(&profile.version),
                version: Some(profile.version),
                supports_resource_packs: resource,
                supports_texture_packs: texture,
                icon_key: icon.to_owned(),
                loaders: profile.loaders.into_iter().map(str::to_owned).collect(),
                quick_play,
                instance_account_id: flag(&values, "UseAccountForInstance")
                    .then(|| crate::settings::canonical_account(&values["InstanceAccountId"])),
                show_time: flag(&values, "ShowGameTime"),
                count_game_time,
                play_time: playtime,
                play_time_label: duration(playtime, without_days),
                last_play_time: elapsed.unwrap_or_else(|| number(&values, "lastTimePlayed")),
                max_mib: memory("MaxMemAlloc"),
                min_mib: memory("MinMemAlloc"),
                window_size,
                launch_maximized: maximum,
                global_data_packs_enabled: flag(&values, "GlobalDataPacksEnabled"),
                console: flag(&values, "OverrideConsole").then(|| {
                    [
                        flag(&values, "ShowConsole"),
                        flag(&values, "ShowConsoleOnError"),
                        flag(&values, "AutoCloseConsole"),
                    ]
                }),
                locked,
                running,
                file_system: filesystem,
                can_link: link,
                can_hard_link: hard_link,
                can_clone: clone,
            });
        }
        let mode = &global["InstSortMode"];
        rows.sort_by(|a, b| SortKey::of(a).compare(&SortKey::of(b), mode));
        Ok(Library {
            instances: rows,
            groups: groups.names(),
            group_icons: groups.icons(),
            can_undo_trash: self.library.trash.lock().unwrap().can_undo(),
            system_memory_mib: system_memory(),
            default_min_mib: number(&global, "MinMemAlloc"),
            default_max_mib: number(&global, "MaxMemAlloc"),
            mods_directory: Some(self.data.join(&global["CentralModsDir"])),
            skins_directory: Some(self.data.join(&global["SkinsDir"])),
            show_mod_issues: flag(&global, "ShowModIncompat")
                && !flag(&global, "ModMetadataDisabled"),
            refresh_after_launch: mode == "LastLaunch",
            custom_icons: icons,
            global_playtime: (flag(&global, "ShowGlobalGameTime") && total > 0)
                .then(|| duration(total, without_days)),
        })
    }
}

use super::{flag, jvm_args, number, system_memory};
use crate::{
    Config, Engine, Reply,
    library::{LOADERS, Profile, safe_game},
    read_config,
};
use serde_json::{Map, Value, json};
use std::{collections::HashSet, path::Path};

pub type SettingsValues = Map<String, Value>;

#[cfg_attr(test, derive(Debug))]
pub struct ProfileChoice {
    pub id: String,
    pub name: String,
}

#[cfg_attr(test, derive(Debug))]
#[derive(Default)]
pub struct InstanceCapabilities {
    pub pane_window_managed: bool,
    pub legacy_window_maximize: bool,
    pub account_selection: bool,
    pub quick_play_singleplayer: bool,
    pub performance: bool,
    pub java_downloader: bool,
    pub game_mode: bool,
    pub mango_hud: bool,
}

#[cfg_attr(test, derive(Debug))]
#[derive(Default)]
pub struct InstanceSettings {
    pub values: SettingsValues,
    pub defaults: SettingsValues,
    pub mod_loaders: Vec<(&'static str, &'static str)>,
    pub accounts: Vec<ProfileChoice>,
    pub system_memory_mib: u64,
    pub capabilities: InstanceCapabilities,
}

const JAVA_METADATA: &[&str] = &[
    "JavaSignature",
    "JavaArchitecture",
    "JavaRealArchitecture",
    "JavaVersion",
    "JavaVendor",
];

const WINDOW_KEYS: &[&str] = &[
    "LaunchMaximized",
    "MinecraftWinWidth",
    "MinecraftWinHeight",
    "CloseAfterLaunch",
    "QuitAfterGameStop",
];

const GATES: &[(&str, &[&str])] = &[
    (
        "OverrideJavaLocation",
        &["JavaPath", "IgnoreJavaCompatibility"],
    ),
    ("OverrideJavaArgs", &["JvmArgs"]),
    (
        "OverrideMemory",
        &["MinMemAlloc", "MaxMemAlloc", "LowMemWarning"],
    ),
    ("OverrideWindow", WINDOW_KEYS),
    (
        "OverrideConsole",
        &[
            "ShowConsole",
            "ShowConsoleOnError",
            "AutoCloseConsole",
            "LogPrePostOutput",
        ],
    ),
    (
        "OverrideCommands",
        &[
            "PreLoadCommand",
            "PreLaunchCommand",
            "WrapperCommand",
            "PostExitCommand",
        ],
    ),
    ("OverrideEnv", &["Env"]),
    (
        "OverrideNativeWorkarounds",
        &[
            "UseNativeOpenAL",
            "CustomOpenALPath",
            "UseNativeGLFW",
            "CustomGLFWPath",
            "UseNativeSDL",
            "CustomSDLPath",
        ],
    ),
    (
        "OverridePerformance",
        &[
            "EnableFeralGamemode",
            "EnableMangoHud",
            "UseDiscreteGpu",
            "UseZink",
        ],
    ),
    (
        "OverrideGameTime",
        &["ShowGameTime", "RecordGameTime", "CountGameTime"],
    ),
    ("OverrideLegacySettings", &["OnlineFixes"]),
    (
        "JoinServerOnLaunch",
        &["JoinServerOnLaunchAddress", "JoinWorldOnLaunch"],
    ),
    ("GlobalDataPacksEnabled", &["GlobalDataPacksPath"]),
    ("OverrideModDownloadLoaders", &["ModDownloadLoaders"]),
    ("UseAccountForInstance", &["InstanceAccountId"]),
];

fn defaults(global: &Config, profile: &Profile) -> Config {
    let mut fields = Config::new();
    for &(gate, keys) in GATES {
        fields.insert(gate.into(), "false".into());
        for &key in keys {
            fields.insert(key.into(), global.get(key).cloned().unwrap_or_default());
        }
    }
    for (key, value) in [
        ("EnableFeralGamemode", "false"),
        ("EnableMangoHud", "false"),
        ("UseDiscreteGpu", "false"),
        ("UseZink", "false"),
        ("CountGameTime", "true"),
        ("UseLatestMinecraftVersion", "false"),
        ("UseLatestMinecraftVersionType", "release"),
    ] {
        fields.insert(key.into(), value.into());
    }
    fields.insert(
        "ModDownloadLoaders".into(),
        json!(profile.supported_loaders()).to_string(),
    );
    fields
}

fn effective(raw: &Config, defaults: &Config) -> Config {
    let mut values = defaults.clone();
    for &(gate, keys) in GATES {
        if flag(raw, gate) {
            values.insert(gate.into(), "true".into());
        }
        for &key in keys {
            let source = match key {
                "CloseAfterLaunch" | "QuitAfterGameStop" => "OverrideMiscellaneous",
                _ => gate,
            };
            if (key == "CountGameTime" || flag(raw, source))
                && let Some(value) = raw.get(key)
            {
                values.insert(key.into(), value.clone());
            }
        }
    }
    values.insert("Env".into(), super::environment_text(&values["Env"]));
    for key in ["UseLatestMinecraftVersion", "UseLatestMinecraftVersionType"] {
        if let Some(value) = raw.get(key) {
            values.insert(key.into(), value.clone());
        }
    }
    values
}

pub(crate) fn canonical_account(value: &str) -> String {
    if value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit()) && value != "0".repeat(32)
    {
        value.to_ascii_lowercase()
    } else {
        String::new()
    }
}

fn is_flag(key: &str) -> bool {
    key.starts_with("Override")
        || matches!(
            key,
            "CountGameTime"
                | "EnableFeralGamemode"
                | "EnableMangoHud"
                | "UseDiscreteGpu"
                | "UseZink"
                | "UseLatestMinecraftVersion"
                | "JoinServerOnLaunch"
                | "GlobalDataPacksEnabled"
                | "UseAccountForInstance"
        )
        || super::GLOBAL
            .iter()
            .any(|&(name, default)| name == key && matches!(default, "true" | "false"))
}

fn ordered_memory(values: &Config) -> (u64, u64) {
    let min = number(values, "MinMemAlloc");
    let max = number(values, "MaxMemAlloc");
    (min.min(max), min.max(max))
}

fn editor_values(fields: &Config, values: &Config) -> SettingsValues {
    let mut result = SettingsValues::new();
    for key in fields.keys() {
        let value = &values[key];
        result.insert(
            key.clone(),
            match key.as_str() {
                "MinMemAlloc" | "MaxMemAlloc" | "MinecraftWinWidth" | "MinecraftWinHeight" => {
                    json!(number(values, key))
                }
                "Env" => serde_json::from_str::<Value>(value)
                    .ok()
                    .filter(Value::is_object)
                    .unwrap_or_else(|| json!({})),
                "ModDownloadLoaders" => serde_json::from_str::<Value>(value)
                    .ok()
                    .filter(Value::is_array)
                    .unwrap_or_else(|| json!([])),
                "UseLatestMinecraftVersionType" => {
                    json!(if value == "release" { "release" } else { "any" })
                }
                "InstanceAccountId" => json!(canonical_account(value)),
                _ if is_flag(key) => json!(flag(values, key)),
                _ => json!(value),
            },
        );
    }
    let (min, max) = ordered_memory(values);
    result.insert("MinMemAlloc".into(), json!(min));
    result.insert("MaxMemAlloc".into(), json!(max));
    result
}

fn text(value: &Value) -> Result<&str, String> {
    value
        .as_str()
        .filter(|s| s.len() <= 65536 && !s.contains('\0'))
        .ok_or_else(|| "Expected text of at most 64 KiB.".into())
}

pub(super) fn validate_environment(value: &Value) -> Result<(), String> {
    let env = value
        .as_object()
        .filter(|v| v.len() <= 256 && value.to_string().len() <= 65536)
        .ok_or("Expected at most 256 environment variables in a 64 KiB object.")?;
    if env.iter().any(|(key, value)| {
        key.is_empty() || key.contains(['=', '\0', '\r', '\n']) || text(value).is_err()
    }) {
        return Err("Environment variable names must be nonempty and values must be text.".into());
    }
    Ok(())
}

fn validate(engine: &Engine, key: &str, value: &Value) -> Result<String, String> {
    match key {
        "MinMemAlloc" | "MaxMemAlloc" => {
            if value.as_u64().is_none_or(|n| !(8..=1048576).contains(&n)) {
                return Err("Enter a whole number between 8 and 1048576 MiB.".into());
            }
        }
        "MinecraftWinWidth" | "MinecraftWinHeight" => {
            if value.as_u64().is_none_or(|n| !(1..=65536).contains(&n)) {
                return Err("Enter a whole number between 1 and 65536 pixels.".into());
            }
        }
        "Env" => validate_environment(value)?,
        "ModDownloadLoaders" => {
            let list = value
                .as_array()
                .filter(|v| v.len() <= LOADERS.len())
                .ok_or("Expected an array of supported mod loader IDs.")?;
            let mut seen = HashSet::new();
            for item in list {
                let name = item.as_str().unwrap_or_default();
                if !LOADERS.iter().any(|(id, _, _)| *id == name) || !seen.insert(name) {
                    return Err("Choose distinct supported mod loader IDs.".into());
                }
            }
        }
        "UseLatestMinecraftVersionType" => {
            if !matches!(value.as_str(), Some("release" | "any")) {
                return Err("Choose releases or any Minecraft version.".into());
            }
            return Ok(text(value)?.into());
        }
        "InstanceAccountId" => {
            let input = text(value)?;
            let account = canonical_account(input);
            if account.is_empty() && !input.is_empty() {
                return Err("Choose a saved Microsoft account.".into());
            }
            return Ok(account);
        }
        "JvmArgs" => return jvm_args(text(value)?),
        "JavaPath" | "JoinServerOnLaunchAddress" | "JoinWorldOnLaunch" => {
            let input = text(value)?;
            if input.contains(['\r', '\n']) {
                return Err("Expected one line of text.".into());
            }
            if key == "JoinWorldOnLaunch" {
                if !input.is_empty() && !crate::safe_name(input) {
                    return Err("Choose a world folder by name.".into());
                }
                return Ok(input.into());
            }
            let input = input.trim();
            if key == "JavaPath" && !input.is_empty() && engine.resolve_java(input).is_none() {
                return Err("Choose an existing Java executable.".into());
            }
            return Ok(input.into());
        }
        "GlobalDataPacksPath" => {
            let path = text(value)?;
            if !path.is_empty() && path.split('/').any(|part| !crate::safe_name(part)) {
                return Err("Use a relative data pack path inside the game directory.".into());
            }
            return Ok(path.into());
        }
        _ if is_flag(key) => {
            if !value.is_boolean() {
                return Err("Expected a boolean.".into());
            }
        }
        _ => return Ok(text(value)?.into()),
    }
    Ok(value.to_string())
}

impl Engine {
    pub(crate) fn effective_settings(&self, path: &Path) -> Result<Config, String> {
        let raw = read_config(&path.join("instance.cfg"))?;
        Ok(Self::effective_for_profile(
            &raw,
            self.effective_global()?,
            &self.local_profile(path),
        ))
    }

    pub(crate) fn effective_for_profile(
        raw: &Config,
        mut values: Config,
        profile: &Profile,
    ) -> Config {
        let defaults = defaults(&values, profile);
        let local_java = flag(raw, "OverrideJavaLocation");
        for (key, value) in raw {
            if super::GLOBAL.iter().any(|(name, _)| key == name)
                || (!local_java && JAVA_METADATA.contains(&key.as_str()))
            {
                continue;
            }
            values.insert(key.clone(), value.clone());
        }
        values.extend(effective(raw, &defaults));
        values
    }

    fn saved_profiles(&self) -> Reply<Vec<ProfileChoice>> {
        let snapshot = self.account_snapshot()?;
        Ok(snapshot
            .accounts
            .into_iter()
            .filter_map(|account| {
                let id = canonical_account(&account.id);
                if id.is_empty() {
                    return None;
                }
                let name = account.name;
                let name = if account.offline {
                    format!("{name} (Offline)")
                } else {
                    name
                };
                Some(ProfileChoice { id, name })
            })
            .collect())
    }

    fn prepare_settings(
        &self,
        id: &str,
        raw: &mut Config,
        defaults: &Config,
        profile: &Profile,
        accounts: &[ProfileChoice],
        changes: &Map<String, Value>,
    ) -> Result<(), String> {
        let mut updates = Config::new();
        for (key, value) in changes {
            if !defaults.contains_key(key) {
                return Err(format!("Unknown instance setting {key}."));
            }
            let checked = validate(self, key, value).map_err(|e| format!("{key}: {e}"))?;
            updates.insert(key.clone(), checked);
        }
        let server = updates
            .get("JoinServerOnLaunchAddress")
            .is_some_and(|v| !v.is_empty());
        let world = updates
            .get("JoinWorldOnLaunch")
            .is_some_and(|v| !v.is_empty());
        if server && world {
            return Err("Choose a server or a world for Quick Play.".into());
        }
        if server || world {
            let other = if server {
                "JoinWorldOnLaunch"
            } else {
                "JoinServerOnLaunchAddress"
            };
            updates.insert(other.into(), String::new());
        }
        if updates.contains_key("OverrideWindow")
            || WINDOW_KEYS.iter().any(|key| updates.contains_key(*key))
        {
            let enabled = if updates.contains_key("OverrideWindow") {
                flag(&updates, "OverrideWindow")
            } else {
                flag(raw, "OverrideWindow") || flag(raw, "OverrideMiscellaneous")
            };
            if enabled {
                let prior = effective(raw, defaults);
                for &key in WINDOW_KEYS {
                    raw.insert(key.into(), prior[key].clone());
                }
                raw.insert("OverrideWindow".into(), "true".into());
                raw.insert("OverrideMiscellaneous".into(), "true".into());
            } else if updates.contains_key("OverrideWindow") {
                raw.insert("OverrideMiscellaneous".into(), "false".into());
            }
        }
        if updates.contains_key("MinMemAlloc") || updates.contains_key("MaxMemAlloc") {
            let (min, max) = ordered_memory(&effective(raw, defaults));
            let min = changes
                .get("MinMemAlloc")
                .and_then(Value::as_u64)
                .unwrap_or(min);
            let max = changes
                .get("MaxMemAlloc")
                .and_then(Value::as_u64)
                .unwrap_or(max);
            updates.insert("MinMemAlloc".into(), min.min(max).to_string());
            updates.insert("MaxMemAlloc".into(), min.max(max).to_string());
        }
        let mut draft = raw.clone();
        draft.extend(updates.clone());
        let values = effective(&draft, defaults);
        for &(gate, keys) in GATES {
            if !flag(&values, gate) {
                for &key in keys {
                    updates.remove(key);
                    if updates.contains_key(gate) {
                        raw.remove(key);
                    }
                }
            }
        }
        raw.extend(updates.clone());
        if flag(&values, "OverrideJavaLocation") && updates.contains_key("JavaPath") {
            raw.insert("AutomaticJava".into(), "false".into());
        }
        if flag(&values, "UseAccountForInstance")
            && (updates.contains_key("UseAccountForInstance")
                || updates.contains_key("InstanceAccountId"))
            && !accounts
                .iter()
                .any(|a| a.id == canonical_account(&values["InstanceAccountId"]))
        {
            return Err("Choose a saved Minecraft account for this instance.".into());
        }
        if flag(&values, "JoinServerOnLaunch")
            && values["JoinServerOnLaunchAddress"].is_empty()
            && [
                "JoinServerOnLaunch",
                "JoinWorldOnLaunch",
                "JoinServerOnLaunchAddress",
            ]
            .iter()
            .any(|k| updates.contains_key(*k))
        {
            let target = &values["JoinWorldOnLaunch"];
            if target.is_empty() || !profile.quick_play() {
                return Err(
                    "Choose a saved world or enter a server address for Quick Play.".into(),
                );
            }
            let worlds = self.content_for(id, &crate::content::ContentFolder::Worlds)?;
            if !worlds.items.iter().any(|world| world.id == *target) {
                return Err(
                    "The Quick Play world is no longer available. Choose a saved world.".into(),
                );
            }
        }
        Ok(())
    }

    fn settings_snapshot(
        &self,
        changes: Option<&SettingsValues>,
        save: bool,
    ) -> Reply<InstanceSettings> {
        let id = self.editor_id()?;
        let _guard = save.then(|| self.library_mutation()).transpose()?;
        let instance = save.then(|| self.locked_instance(id)).transpose()?;
        let (path, mut raw) = match &instance {
            Some(item) => (item.path.clone(), item.config.clone()),
            None => {
                let path = self.instance(id)?;
                safe_game(&path)?;
                let raw = read_config(&path.join("instance.cfg"))?;
                self.check_editor(id, &path, &raw)?;
                (path, raw)
            }
        };
        let profile = self.local_profile(&path);
        let defaults = defaults(&self.effective_global()?, &profile);
        let accounts = self.saved_profiles().unwrap_or_default();
        if let Some(changes) = changes {
            self.prepare_settings(id, &mut raw, &defaults, &profile, &accounts, changes)?;
            if let Some(item) = &instance {
                if !item.current() {
                    return Err("The instance directory is no longer available.".into());
                }
                super::save_settings(&path.join("instance.cfg"), &item.config, &raw)?;
                self.changed();
            }
        }
        let mut values = effective(&raw, &defaults);
        if flag(&raw, "OverrideMiscellaneous") {
            values.insert("OverrideWindow".into(), "true".into());
        }
        Ok(InstanceSettings {
            values: editor_values(&defaults, &values),
            defaults: editor_values(&defaults, &defaults),
            accounts,
            mod_loaders: LOADERS.iter().map(|&(id, label, _)| (id, label)).collect(),
            system_memory_mib: system_memory(),
            capabilities: InstanceCapabilities {
                pane_window_managed: true,
                legacy_window_maximize: profile.traits.contains("legacyLaunch")
                    || profile.traits.contains("alphaLaunch"),
                account_selection: true,
                quick_play_singleplayer: profile.quick_play(),
                performance: cfg!(target_os = "linux"),
                java_downloader: true,
                game_mode: false,
                mango_hud: false,
            },
        })
    }

    pub fn instances_settings(&self, _: ()) -> Reply<InstanceSettings> {
        self.settings_snapshot(None, false)
    }

    pub fn instances_settings_update(&self, changes: SettingsValues) -> Reply<InstanceSettings> {
        self.settings_snapshot(Some(&changes), true)
    }

    pub(crate) fn instance_settings_preview(
        &self,
        changes: &SettingsValues,
    ) -> Reply<InstanceSettings> {
        self.settings_snapshot(Some(changes), false)
    }
}

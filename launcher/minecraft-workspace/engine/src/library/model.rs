use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomIcon {
    pub key: String,
    pub path: PathBuf,
    pub replaceable: bool,
    pub(crate) revision: crate::icons::IconRevision,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Library {
    pub system_memory_mib: u64,
    pub default_min_mib: u64,
    pub default_max_mib: u64,
    pub can_undo_trash: bool,
    pub instances: Vec<Instance>,
    pub global_playtime: Option<String>,
    pub groups: Vec<String>,
    pub group_icons: BTreeMap<String, String>,
    pub mods_directory: Option<PathBuf>,
    pub skins_directory: Option<PathBuf>,
    pub refresh_after_launch: bool,
    pub custom_icons: Vec<CustomIcon>,
    pub show_mod_issues: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum QuickPlay {
    World(String),
    #[serde(skip)]
    SelectedWorld {
        name: String,
        identity: String,
    },
    Server(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Instance {
    pub uuid: String,
    pub ambiguous_uuid: bool,
    pub id: String,
    pub(super) directory_identity: (u64, u64),
    pub name: String,
    pub icon_key: String,
    pub path: PathBuf,
    pub game_root: PathBuf,
    pub instance_account_id: Option<String>,
    pub quick_play: Option<QuickPlay>,
    pub window_size: Option<[u32; 2]>,
    pub launch_maximized: bool,
    pub global_data_packs_enabled: bool,
    pub supports_resource_packs: bool,
    pub supports_texture_packs: bool,
    pub supports_demo: bool,
    pub locked: bool,
    pub max_mib: Option<u64>,
    pub min_mib: Option<u64>,
    pub play_time: u64,
    pub play_time_label: String,
    pub show_time: bool,
    pub count_game_time: bool,
    pub last_play_time: u64,
    pub loaders: Vec<String>,
    pub running: bool,
    pub last_launch: u64,
    pub console: Option<[bool; 3]>,
    pub version: Option<String>,
    pub group: Option<String>,
    pub can_link: bool,
    pub can_hard_link: bool,
    pub can_clone: bool,
    pub file_system: String,
}

impl Instance {
    pub fn same_instance(&self, other: &Self) -> bool {
        self.id == other.id
            && self.uuid == other.uuid
            && self.path == other.path
            && self.directory_identity == other.directory_identity
    }
}

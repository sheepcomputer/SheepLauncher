use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldSelection {
    pub id: String,
    pub identity: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentFolder {
    Mods,
    CoreMods,
    NilMods,
    ResourcePacks,
    TexturePacks,
    ShaderPacks,
    DataPacks(Option<WorldSelection>),
    Worlds,
    Screenshots,
}

impl ContentFolder {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Mods => "mods",
            Self::CoreMods => "coremods",
            Self::NilMods => "nilmods",
            Self::ResourcePacks => "resourcepacks",
            Self::TexturePacks => "texturepacks",
            Self::ShaderPacks => "shaderpacks",
            Self::DataPacks(_) => "datapacks",
            Self::Worlds => "worlds",
            Self::Screenshots => "screenshots",
        }
    }

    pub(super) fn world(&self) -> Option<&WorldSelection> {
        match self {
            Self::DataPacks(world) => world.as_ref(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum WorldAction {
    Copy(String),
    Rename(String),
    Export,
    ResetIcon,
    LaunchTool(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSelection {
    pub id: String,
    pub revision: String,
}

#[derive(Clone, Debug)]
pub enum FileEdit {
    Add(Vec<PathBuf>),
    RenameScreenshot {
        file: FileSelection,
        name: String,
    },
    TrashScreenshots {
        files: Vec<FileSelection>,
        allow_permanent_delete: bool,
    },
    TrashWorlds(Vec<WorldSelection>),
    World(WorldSelection, WorldAction),
}

#[derive(Clone, Debug, Default)]
pub struct ContentItem {
    pub id: String,
    pub revision: String,
    pub name: String,
    pub path: PathBuf,
    pub detail: Option<String>,
    pub icon_path: Option<PathBuf>,
    pub resource_icon: Option<Vec<u8>>,
    pub seed: Option<String>,
    pub world_identity: Option<String>,
    pub size: u64,
    pub last_played: Option<u64>,
    pub modified: i64,
    pub resource_details: Option<ResourceDetails>,
    pub resource_ranks: Vec<i32>,
    pub resource_cells: Vec<String>,
    pub kind: &'static str,
    pub can_toggle: bool,
    pub update_locked: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ResourceDetails {
    pub version: Option<String>,
    pub description: Option<String>,
    pub authors: Option<String>,
    pub license: Option<String>,
    pub homepage: Option<String>,
    pub provider: Option<String>,
    pub pack_format: Option<u64>,
}

#[derive(Debug)]
pub struct ResourceColumn {
    pub key: String,
    pub label: String,
    pub hideable: bool,
    pub shown: bool,
}

#[derive(Debug, PartialEq)]
pub struct ResourceSort {
    pub column: String,
    pub descending: bool,
    pub manual_order: Vec<String>,
}

#[derive(Debug, Default)]
pub struct ResourceColumnPreferences {
    pub resource_columns: Vec<ResourceColumn>,
    pub override_resource_columns: bool,
    pub resource_sort: Option<ResourceSort>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ModFolders {
    pub coremods: bool,
    pub nilmods: bool,
}

#[derive(Debug, Default)]
pub struct ContentListing {
    pub directory: PathBuf,
    pub config_directory: Option<PathBuf>,
    pub items: Vec<ContentItem>,
    pub mod_folders: Option<ModFolders>,
    pub update_channel: Option<String>,
    pub mod_update_checks_enabled: bool,
    pub column_preferences: ResourceColumnPreferences,
}

impl ContentItem {
    pub fn file_selection(&self) -> FileSelection {
        FileSelection {
            id: self.id.clone(),
            revision: self.revision.clone(),
        }
    }
}

#[derive(Debug)]
pub enum ColumnEdit {
    Override(bool),
    Visibility { column: String, visible: bool },
}

#[derive(Debug)]
pub enum SortEdit {
    Column { column: String, descending: bool },
    Manual(Vec<String>),
}

#[derive(Debug)]
pub struct ResourceExport {
    pub ids: Vec<String>,
    pub format: String,
    pub fields: u64,
    pub template: String,
}

#[derive(Debug)]
pub struct ModMetadataSave {
    pub path: PathBuf,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ResetMetadata {
    pub files: Vec<FileSelection>,
    pub confirmation: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MetadataResult {
    Confirm(String),
    Removed(u64),
}

#[derive(Debug, Clone, Copy)]
pub enum ResourceAction {
    Enable(bool),
    Trash,
}

#[derive(Debug, Clone)]
pub struct ResourceEdit {
    pub files: Vec<FileSelection>,
    pub action: ResourceAction,
    pub confirmation: Option<RelatedChoice>,
}

#[derive(Debug, Clone)]
pub struct RelatedChoice {
    pub token: String,
    pub apply: bool,
}

#[derive(Debug)]
pub enum ResourceResult {
    Confirm {
        token: String,
        related: Vec<String>,
        enable: bool,
    },
    Toggled(ResourceToggleResult),
    Trashed,
}

#[derive(Debug)]
pub struct ResourceToggleResult {
    pub resource_changes: Vec<ResourceToggleChange>,
    pub filename_order: Vec<String>,
    pub status_order: Vec<String>,
}

#[derive(Debug)]
pub struct ResourceToggleChange {
    pub from: String,
    pub revision: String,
    pub to: String,
    pub enabled: bool,
}

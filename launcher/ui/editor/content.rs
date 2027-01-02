use super::super::QuickPlay;
use super::super::view::disabled_control;
use super::navigation::{card, muted};
use super::*;
use crate::backend::Backend;
use crate::workspace::drag_preview::{DragWithGrab, insertion_line};
use gpui::AccessibleAction;
use sheep_engine::content::{
    ColumnEdit, ContentFolder, ContentListing, FileEdit, FileSelection, MetadataResult, ModFolders,
    RelatedChoice, ResetMetadata, ResourceAction, ResourceColumn, ResourceColumnPreferences,
    ResourceDetails, ResourceEdit, ResourceResult, ResourceToggleResult, SortEdit, WorldAction,
    WorldSelection,
};
use sheep_engine::{ServerEdit, ServerMove, ServerPolicy};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::workspace) enum Section {
    #[default]
    Mods,
    CoreMods,
    NilMods,
    ResourcePacks,
    TexturePacks,
    ShaderPacks,
    DataPacks,
    Worlds,
    Screenshots,
    Servers,
    Logs,
}
use Section::*;

struct ResourceColumnsChanged(gpui::EntityId, Section);

impl gpui::Global for ResourceColumnsChanged {}

impl Section {
    pub(super) fn info(self) -> (&'static str, &'static str) {
        match self {
            Mods => ("Mods", "mods"),
            CoreMods => ("Core Mods", "core-mods"),
            NilMods => ("Nil Mods", "nil-mods"),
            ResourcePacks => ("Resource Packs", "resource-packs"),
            TexturePacks => ("Texture Packs", "texture-packs"),
            ShaderPacks => ("Shader Packs", "shader-packs"),
            DataPacks => ("Data Packs", "data-packs"),
            Worlds => ("Worlds", "worlds"),
            Screenshots => ("Screenshots", "screenshots"),
            Servers => ("Servers", "servers"),
            Logs => ("Other Logs", "logs"),
        }
    }
    fn folder(self) -> Option<ContentFolder> {
        Some(match self {
            Mods => ContentFolder::Mods,
            CoreMods => ContentFolder::CoreMods,
            NilMods => ContentFolder::NilMods,
            ResourcePacks => ContentFolder::ResourcePacks,
            TexturePacks => ContentFolder::TexturePacks,
            ShaderPacks => ContentFolder::ShaderPacks,
            DataPacks => ContentFolder::DataPacks(None),
            Worlds => ContentFolder::Worlds,
            Screenshots => ContentFolder::Screenshots,
            Servers | Logs => return None,
        })
    }

    pub(super) fn key(self) -> &'static str {
        self.folder()
            .map_or_else(|| self.info().1, |folder| folder.key())
    }

    fn uses_file_table(self) -> bool {
        self.is_mod() || self.uses_pack_rows()
    }

    fn uses_local_table(self) -> bool {
        matches!(self, Worlds | Servers | Screenshots)
    }

    fn uses_pack_rows(self) -> bool {
        self.uses_pack_table() || self == DataPacks
    }

    pub(super) fn uses_pack_table(self) -> bool {
        matches!(self, ResourcePacks | TexturePacks | ShaderPacks)
    }

    fn uses_installed_download_toolbar(self) -> bool {
        self == Mods || self.uses_pack_table()
    }

    pub(super) fn is_mod(self) -> bool {
        matches!(self, Mods | CoreMods | NilMods)
    }

    fn is_resource(self) -> bool {
        self.is_mod() || matches!(self, ResourcePacks | TexturePacks | ShaderPacks | DataPacks)
    }

    fn resource_accessibility_id(self, control: &str) -> String {
        let prefix = match self {
            Screenshots => "screenshot",
            Mods => "mod",
            CoreMods => "core-mod",
            NilMods => "nil-mod",
            ResourcePacks => "resource-pack",
            TexturePacks => "texture-pack",
            ShaderPacks => "shader-pack",
            DataPacks => "data-pack",
            _ => self.info().1,
        };
        format!("{prefix}-{control}")
    }
}

#[derive(Default, Clone)]
struct Item {
    log_selection: Option<sheep_engine::LogSelection>,
    revision: String,
    active: bool,
    id: String,
    name: String,
    path: Option<PathBuf>,
    detail: Option<String>,
    address: Option<String>,
    resource_policy: ServerPolicy,
    icon_path: Option<PathBuf>,
    server_icon: Option<std::sync::Arc<gpui::Image>>,
    resource_icon: Option<std::sync::Arc<gpui::Image>>,
    seed: Option<String>,
    world_identity: Option<String>,
    size: Option<u64>,
    last_played: Option<u64>,
    modified: Option<i64>,
    resource_details: Option<ResourceDetails>,
    resource_ranks: Vec<i32>,
    resource_cells: Vec<String>,
    kind: String,
    can_toggle: bool,
    update_locked: bool,
    enabled: bool,
}

impl Item {
    fn file_selection(&self) -> FileSelection {
        FileSelection {
            id: self.id.clone(),
            revision: self.revision.clone(),
        }
    }

    fn world_selection(&self) -> WorldSelection {
        WorldSelection {
            id: self.id.clone(),
            identity: self.world_identity.clone().unwrap_or_default(),
        }
    }
}

trait ColumnLayout {
    fn control_id(&self, control: &str) -> String;
    fn available_in(&self, section: Section) -> bool;
    fn width(&self) -> Pixels;
}

impl ColumnLayout for ResourceColumn {
    fn control_id(&self, control: &str) -> String {
        format!(
            "{control}-{}",
            self.key.to_ascii_lowercase().replace(' ', "-")
        )
    }

    fn available_in(&self, section: Section) -> bool {
        !section.is_mod() || !matches!(self.key.as_str(), "Enable" | "Requires" | "Required By")
    }

    fn width(&self) -> Pixels {
        px(match self.key.as_str() {
            "Name" => 184.,
            "Pack Format" => 224.,
            "Last Modified" | "Minecraft Versions" | "File Name" => 148.,
            "Enable" => 88.,
            _ => 108.,
        })
    }
}

#[derive(Default)]
struct Listing {
    log_folders: Option<sheep_engine::LogFolders>,
    log_watch_error: Option<String>,
    directory: PathBuf,
    config_directory: Option<PathBuf>,
    items: Vec<Item>,
    mod_folders: Option<ModFolders>,
    update_channel: Option<String>,
    mod_update_checks_enabled: bool,
    column_preferences: ResourceColumnPreferences,
}

impl Listing {
    fn selected_files(&self, ids: &[String]) -> Option<Vec<FileSelection>> {
        ids.iter()
            .map(|id| {
                self.items
                    .iter()
                    .find(|item| &item.id == id)
                    .map(Item::file_selection)
            })
            .collect()
    }
}

impl From<ContentListing> for Listing {
    fn from(list: ContentListing) -> Self {
        let items = list
            .items
            .into_iter()
            .map(|item| Item {
                id: item.id,
                revision: item.revision,
                name: item.name,
                path: Some(item.path),
                detail: item.detail,
                icon_path: item.icon_path,
                resource_icon: item.resource_icon.map(|bytes| {
                    std::sync::Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes))
                }),
                seed: item.seed,
                world_identity: item.world_identity,
                size: Some(item.size),
                last_played: item.last_played,
                modified: Some(item.modified),
                resource_details: item.resource_details,
                resource_ranks: item.resource_ranks,
                resource_cells: item.resource_cells,
                kind: item.kind.into(),
                can_toggle: item.can_toggle,
                update_locked: item.update_locked,
                enabled: item.enabled,
                ..Default::default()
            })
            .collect();
        Self {
            directory: list.directory,
            config_directory: list.config_directory,
            items,
            mod_folders: list.mod_folders,
            update_channel: list.update_channel,
            mod_update_checks_enabled: list.mod_update_checks_enabled,
            column_preferences: list.column_preferences,
            ..Default::default()
        }
    }
}

trait FolderVisibility {
    fn shows(self, section: Section) -> bool;
}

impl FolderVisibility for ModFolders {
    fn shows(self, section: Section) -> bool {
        match section {
            CoreMods => self.coremods,
            NilMods => self.nilmods,
            _ => true,
        }
    }
}

struct ModRowMenu {
    index: usize,
    generation: u64,
    position: gpui::Point<Pixels>,
}

enum ModEditConfirmation {
    Trash(String),
    Related {
        enable: bool,
        names: Vec<String>,
        remaining: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModEditChoice {
    Apply,
    ApplyRelated,
}

struct ModEditPrompt {
    confirmation: ModEditConfirmation,
    response: async_channel::Sender<ModEditChoice>,
}

struct Draft {
    section: Section,
    action: &'static str,
    id: Option<String>,
    file_revision: String,
    world_identity: Option<String>,
    name: Entity<TextInput>,
    address: Entity<TextInput>,
    policy: ServerPolicy,
    original: (String, String, ServerPolicy),
}

impl Draft {
    fn is_popup(&self) -> bool {
        matches!(
            (self.section, self.action),
            (Worlds, "copy" | "rename") | (Servers, "add")
        )
    }
}

mod export_metadata;
mod logs;
mod servers;
mod updates;
mod upload;
mod verify_dependencies;
use export_metadata::ModExport;
use logs::LogFile;
use servers::ServerView;
use upload::Upload;
use verify_dependencies::DependencyVerification;

pub(super) struct Content {
    pub(super) launcher_logs: bool,
    section: Section,
    listing: Listing,
    mod_folders: ModFolders,
    mod_row_menu: Option<ModRowMenu>,
    mod_edit_prompt: Option<ModEditPrompt>,
    query: Entity<TextInput>,
    selected: BTreeSet<usize>,
    anchor: Option<usize>,
    world: Option<(String, String, String)>,
    draft: Option<Draft>,
    log: Option<LogFile>,
    log_history: Vec<String>,
    servers: ServerView,
    screenshot_rows: bool,
    screenshot_layout_open: bool,
    upload: Upload,
    content_upload_focus: gpui::FocusHandle,
    content_upload_return_focus: Option<gpui::FocusHandle>,
    notice: Option<String>,
    no_world_tools: bool,
    metadata_removed: Option<u64>,
    updates: updates::Updates,
    mod_updates: updates::ModUpdates,
    applying_updates: bool,
    loading: bool,
    resource_view_saving: bool,
    resource_columns_open: bool,
    resource_directory_watch: Option<Task<()>>,
    mod_export: Option<ModExport>,
    export_generation: u64,
    dependency_verification: Option<DependencyVerification>,
    mod_popup_focus: gpui::FocusHandle,
    mod_popup_return_focus: Option<gpui::FocusHandle>,
    verification_generation: u64,
    pub(super) saving: bool,
    in_place_resource_edit: bool,
    pending_resource_toggles: BTreeMap<String, bool>,
    generation: u64,
    scroll: UniformListScrollHandle,
    resource_scroll: gpui::ScrollHandle,
}

impl Content {
    pub(super) fn viewing_world_data_packs(&self) -> bool {
        self.world.is_some()
    }

    pub(super) fn show_saving(&self) -> bool {
        self.saving && !self.in_place_resource_edit
    }

    fn current_world(&self, id: &str, generation: u64) -> bool {
        self.section == Worlds
            && generation == self.generation
            && self.selected.len() == 1
            && self.selection().next().is_some_and(|item| item.id == id)
    }

    pub(super) fn new(cx: &mut Context<Editor>) -> Self {
        let query = cx.new(|cx| {
            TextInput::search(cx)
                .inline()
                .accessible_label("Filter items")
                .accessible_id("instance-content-filter")
        });
        cx.observe(&query, |e, _, cx| {
            e.cancel_upload_confirmation(cx);
            e.dismissed_mod_status.clear();
            e.content.selected.clear();
            e.content.anchor = None;
            e.content
                .scroll
                .scroll_to_item(0, gpui::ScrollStrategy::Top);
            cx.notify();
        })
        .detach();
        Self {
            launcher_logs: false,
            section: Mods,
            listing: Listing::default(),
            mod_folders: ModFolders::default(),
            mod_row_menu: None,
            mod_edit_prompt: None,
            query,
            selected: BTreeSet::new(),
            anchor: None,
            world: None,
            draft: None,
            log: None,
            log_history: Vec::new(),
            servers: ServerView::default(),
            screenshot_rows: false,
            screenshot_layout_open: false,
            upload: Upload::Idle,
            content_upload_focus: cx.focus_handle(),
            content_upload_return_focus: None,
            notice: None,
            no_world_tools: false,
            metadata_removed: None,
            updates: updates::Updates::Closed,
            mod_updates: updates::ModUpdates::default(),
            applying_updates: false,
            loading: false,
            resource_view_saving: false,
            resource_columns_open: false,
            resource_directory_watch: None,
            mod_export: None,
            export_generation: 0,
            dependency_verification: None,
            mod_popup_focus: cx.focus_handle(),
            mod_popup_return_focus: None,
            verification_generation: 0,
            saving: false,
            in_place_resource_edit: false,
            pending_resource_toggles: BTreeMap::new(),
            generation: 0,
            scroll: Default::default(),
            resource_scroll: gpui::ScrollHandle::new(),
        }
    }

    pub(super) fn draft_section(&self) -> Option<Section> {
        self.draft.as_ref().map(|d| d.section)
    }
    pub(super) fn dirty(&self, cx: &Context<Editor>) -> bool {
        self.draft.as_ref().is_some_and(|d| {
            d.name.read(cx).value() != d.original.0
                || d.address.read(cx).value() != d.original.1
                || d.policy != d.original.2
        })
    }

    fn selection(&self) -> impl Iterator<Item = &Item> {
        self.selected
            .iter()
            .filter_map(|&i| self.listing.items.get(i))
    }
    pub(super) fn selected_file(&self, id: &str) -> Option<FileSelection> {
        self.listing
            .items
            .iter()
            .find(|item| item.id == id)
            .map(Item::file_selection)
    }

    fn folder(&self) -> Option<ContentFolder> {
        if self.section == DataPacks
            && let Some((id, _, identity)) = &self.world
        {
            return Some(ContentFolder::DataPacks(Some(WorldSelection {
                id: id.clone(),
                identity: identity.clone(),
            })));
        }
        self.section.folder()
    }
    fn resource_count(&self, visible_count: usize, cx: &Context<Editor>) -> String {
        if self.listing.directory.as_os_str().is_empty() {
            return "Resource counts unavailable".into();
        }
        let selected_count = self.selected.len();
        if selected_count > 1 {
            return format!("{selected_count} items selected");
        }
        if !self.query.read(cx).value().trim().is_empty() {
            return if visible_count == 1 {
                "1 search result".into()
            } else {
                format!("{visible_count} search results")
            };
        }
        self.installed_count()
    }

    fn displayed_resource_enabled(&self, item: &Item) -> bool {
        self.pending_resource_toggles
            .get(&item.id)
            .copied()
            .unwrap_or(item.enabled)
    }

    fn installed_count(&self) -> String {
        let installed_count = self.listing.items.len();
        let enabled_count = self
            .listing
            .items
            .iter()
            .filter(|item| self.displayed_resource_enabled(item))
            .count();
        if installed_count == enabled_count {
            format!("{installed_count} installed and enabled")
        } else {
            format!("{installed_count} installed, {enabled_count} enabled")
        }
    }

    fn visible(&self, cx: &Context<Editor>) -> Vec<usize> {
        let q = self.query.read(cx).value().trim().to_lowercase();
        let mut visible: Vec<_> = self
            .listing
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                (q.is_empty()
                    || [
                        item.name.as_str(),
                        item.id.as_str(),
                        item.detail.as_deref().unwrap_or_default(),
                    ]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&q)))
                .then_some(i)
            })
            .collect();
        if let Some(sort) = &self.listing.column_preferences.resource_sort
            && sort.column == "Manual"
        {
            let mut ranks = BTreeMap::new();
            let mut renamed_ranks = BTreeMap::new();
            for (rank, id) in sort.manual_order.iter().enumerate() {
                ranks.insert(id.as_str(), rank);
                renamed_ranks.entry(mod_order_key(id)).or_insert(rank);
            }
            visible.sort_by_key(|&index| {
                let id = self.listing.items[index].id.as_str();
                ranks
                    .get(id)
                    .or_else(|| renamed_ranks.get(mod_order_key(id)))
                    .copied()
                    .unwrap_or(usize::MAX)
            });
            return visible;
        }
        if let Some(sort) = &self.listing.column_preferences.resource_sort
            && let Some(column) = self
                .listing
                .column_preferences
                .resource_columns
                .iter()
                .position(|c| c.key == sort.column)
        {
            visible.sort_by_key(|&index| {
                let rank = self.listing.items[index]
                    .resource_ranks
                    .get(column)
                    .copied()
                    .unwrap_or_default();
                if sort.descending { -rank } else { rank }
            });
        }
        visible
    }

    fn shown_columns(&self) -> impl Iterator<Item = (usize, &ResourceColumn)> {
        let columns = self
            .listing
            .column_preferences
            .resource_columns
            .iter()
            .enumerate()
            .filter(|(_, column)| column.shown && column.available_in(self.section));
        let status_at_end = self.section.uses_pack_rows();
        columns
            .clone()
            .filter(move |(_, column)| !status_at_end || column.key != "Enable")
            .chain(columns.filter(move |(_, column)| status_at_end && column.key == "Enable"))
    }
}

#[derive(Clone)]
struct FileRowDrag {
    editor: gpui::EntityId,
    generation: u64,
    index: usize,
    position: usize,
    name: String,
}

fn mod_order_key(id: &str) -> &str {
    id.strip_suffix(".disabled").unwrap_or(id)
}

const RESOURCE_SELECTION_WIDTH: f32 = 32.;
const MOD_ARTWORK_SIZE: f32 = 28.;
const MOD_NAME_GAP: f32 = 8.;
const MOD_ACTIONS_WIDTH: f32 = 92.;
const MOD_UPDATE_WIDTH: f32 = 66.;

fn mod_actions_width(section: Section) -> Pixels {
    px(MOD_ACTIONS_WIDTH
        + if section == Mods {
            MOD_UPDATE_WIDTH
        } else {
            0.
        })
}

fn resource_row_icon_button(
    id: &str,
    label: impl Into<SharedString>,
    icon: &'static str,
    enabled: bool,
) -> Stateful<Div> {
    div()
        .id(id.to_owned())
        .role(Role::Button)
        .aria_label(label)
        .size(px(25.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .hover(|style| style.bg(color("window.accent").opacity(0.28)))
        .when(enabled, |button| {
            button
                .focusable()
                .tab_stop(true)
                .cursor_pointer()
                .focus_visible(|style| style.bg(color("window.accent").opacity(0.28)))
        })
        .when(!enabled, |button| button.opacity(theme::DISABLED_OPACITY))
        .child(crate::icons::inherited_glyph(icon).size(px(15.)))
}

pub(super) fn resource_checkbox(
    id: &str,
    state: accesskit::Toggled,
    enabled: bool,
) -> Stateful<Div> {
    use accesskit::Toggled;
    div()
        .id(id.to_owned())
        .role(Role::CheckBox)
        .aria_toggled(state)
        .border_1()
        .border_color(gpui::transparent_black())
        .flex()
        .items_center()
        .gap_2()
        .rounded_sm()
        .when(enabled, |row| {
            row.focusable()
                .tab_stop(true)
                .cursor_pointer()
                .focus_visible(|row| row.border_color(color("controls.focus")))
        })
        .when(!enabled, |row| row.opacity(theme::DISABLED_OPACITY))
        .child(
            div()
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .border_color(color("controls.divider"))
                .when(state != Toggled::False, |mark| {
                    mark.border_color(color("window.accent"))
                        .bg(color("window.accent"))
                        .child(if state == Toggled::Mixed {
                            div()
                                .w(px(8.))
                                .h(px(2.))
                                .bg(color("controls.primaryText"))
                                .into_any_element()
                        } else {
                            glyph("check", color("controls.primaryText").into())
                                .size(px(12.))
                                .into_any_element()
                        })
                }),
        )
}

fn screenshot_stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn local_file_columns(section: Section) -> [(&'static str, f32); 4] {
    match section {
        Servers => [
            ("Name", 0.),
            ("Address", 106.),
            ("Player Count", 94.),
            ("Actions", 96.),
        ],
        Screenshots => [
            ("Name", 0.),
            ("Size", 72.),
            ("Last Modified", 104.),
            ("Actions", 96.),
        ],
        _ => [
            ("Name", 0.),
            ("Game Mode", 96.),
            ("Last Played", 96.),
            ("Actions", 96.),
        ],
    }
}

fn local_file_cells(section: Section) -> [Div; 4] {
    let [name, detail, status, actions] = local_file_columns(section)
        .map(|(_, width)| div().when(width > 0., |cell| cell.w(px(width)).flex_none()));
    [
        name.min_w_0().flex_1(),
        detail,
        status,
        actions.text_right(),
    ]
}

fn resource_table_cell(column: &ResourceColumn, flexible_name: bool) -> Div {
    div()
        .pr_2()
        .when(flexible_name && column.key == "Name", |cell| {
            cell.flex_1().min_w(column.width())
        })
        .when(!flexible_name || column.key != "Name", |cell| {
            cell.w(column.width()).flex_none()
        })
}

fn resource_count_status(text: String) -> Stateful<Div> {
    muted(text.clone())
        .id("resource-count")
        .accessibility_id("resource-count")
        .role(Role::Status)
        .aria_label(text)
}

#[derive(PartialEq, Eq)]
enum ResourceStamp {
    Resource(u64, Option<SystemTime>),
    Screenshot(String),
}

type ResourceDirectorySnapshot = BTreeMap<String, ResourceStamp>;

fn resource_directory_snapshot(
    path: &Path,
    section: Section,
) -> std::io::Result<ResourceDirectorySnapshot> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_dir() => return Ok(BTreeMap::new()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let lower = name.to_ascii_lowercase();
        let enabled_name = lower.strip_suffix(".disabled").unwrap_or(&lower);
        let supported_file = if section == Screenshots {
            [".png", ".jpg", ".jpeg"]
                .iter()
                .any(|suffix| lower.ends_with(suffix))
        } else {
            enabled_name.ends_with(".zip")
                || (section.is_mod()
                    && [".jar", ".litemod", ".nilmod"]
                        .iter()
                        .any(|suffix| enabled_name.ends_with(suffix)))
        };
        if (section != Screenshots && metadata.is_dir()) || (metadata.is_file() && supported_file) {
            let stamp = if section == Screenshots {
                #[cfg(windows)]
                let revision = sheep_engine::content::entry_revision(&entry)?;
                #[cfg(not(windows))]
                let revision = sheep_engine::content::revision(&metadata);
                ResourceStamp::Screenshot(revision)
            } else {
                ResourceStamp::Resource(metadata.len(), metadata.modified().ok())
            };
            files.insert(name, stamp);
        }
    }
    Ok(files)
}

impl Editor {
    pub(super) fn stop_resource_directory_watch(&mut self) {
        self.content.resource_directory_watch = None;
    }

    fn watch_resource_directory(&mut self, section: Section, cx: &mut Context<Self>) {
        let directory = self.instance.game_root.join(section.key());
        self.content.resource_directory_watch = Some(cx.spawn(async move |editor, cx| {
            let mut previous: Option<ResourceDirectorySnapshot> = None;
            loop {
                let path = directory.clone();
                let current = cx
                    .background_executor()
                    .spawn(async move { resource_directory_snapshot(&path, section) })
                    .await;
                let Ok(active) = editor.update(cx, |editor, cx| {
                    let content = &editor.content;
                    if editor.page != Page::Files(section) {
                        return false;
                    }
                    if !content.loading
                        && !content.saving
                        && !content.resource_view_saving
                        && content.mod_row_menu.is_none()
                        && (section != Screenshots || content.draft.is_none())
                        && content.dependency_verification.is_none()
                        && !editor.downloads.version_popup
                        && matches!(content.updates, updates::Updates::Closed)
                        && let Ok(current) = current
                        && previous.as_ref() != Some(&current)
                    {
                        let visible: BTreeMap<_, _> = content
                            .listing
                            .items
                            .iter()
                            .map(|item| (item.id.as_str(), &item.revision))
                            .collect();
                        let changed: Vec<_> = current
                            .iter()
                            .filter_map(|(name, stamp)| {
                                let changed = if let Some(old) =
                                    previous.as_ref().and_then(|files| files.get(name))
                                {
                                    old != stamp
                                } else if let ResourceStamp::Screenshot(revision) = stamp {
                                    !visible.get(name.as_str()).is_some_and(|listed| {
                                        *listed == revision
                                            || (cfg!(windows)
                                                && listed
                                                    .rsplit_once(':')
                                                    .is_some_and(|(stamp, _)| stamp == revision))
                                    })
                                } else {
                                    !visible.contains_key(name.as_str())
                                };
                                changed.then_some(name.as_str())
                            })
                            .chain(
                                visible
                                    .keys()
                                    .copied()
                                    .filter(|name| !current.contains_key(*name)),
                            )
                            .map(str::to_owned)
                            .collect();
                        if !changed.is_empty() {
                            if section == Screenshots {
                                for name in &changed {
                                    gpui::ImageSource::from(directory.join(name)).remove_asset(cx);
                                }
                            }
                            editor.refresh_resources_in_place(changed, cx);
                        }
                        previous = Some(current);
                    }
                    true
                }) else {
                    return;
                };
                if !active {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        }));
    }

    pub(super) fn applying_resource_updates(&self) -> bool {
        self.content.applying_updates
    }

    pub(super) fn holds_resource_update_outcome(&self) -> bool {
        self.applying_resource_updates()
            || matches!(self.content.updates, updates::Updates::Finished { .. })
    }

    fn can_refresh_content(&self, section: Section) -> bool {
        self.page == Page::Files(section)
            && self.available
            && self.backend.is_some()
            && !self.content.loading
            && !self.content.saving
            && !self.applying_resource_updates()
    }

    fn refresh_content(&mut self, section: Section, cx: &mut Context<Self>) {
        if self.can_refresh_content(section) {
            self.load_content(section, false, cx);
        }
    }

    pub(super) fn select_global_data_packs(&mut self, cx: &mut Context<Self>) {
        if !self.instance.global_data_packs_enabled || self.applying_resource_updates() {
            return;
        }
        if self.content.world.take().is_some() && self.page == Page::Files(DataPacks) {
            self.load_content(DataPacks, true, cx);
        } else {
            self.select(Page::Files(DataPacks), cx);
        }
    }

    pub(super) fn load_content(&mut self, section: Section, changed: bool, cx: &mut Context<Self>) {
        if self.applying_resource_updates() || (section == Logs && self.content.saving && !changed)
        {
            return;
        }
        self.cancel_upload_confirmation(cx);
        self.dismissed_mod_status.clear();
        if !changed
            && section.uses_pack_table()
            && self.content.section == section
            && !self.content.listing.directory.as_os_str().is_empty()
        {
            if !self.content.loading && !self.content.saving {
                self.content.notice = None;
                self.refresh_resources_in_place(Vec::new(), cx);
            }
            return;
        }
        let c = &mut self.content;
        c.generation += 1;
        let generation = c.generation;
        if changed || section != c.section {
            c.resource_columns_open = false;
            c.query.update(cx, |q, cx| q.set_value(String::new(), cx));
            c.listing = Listing::default();
            c.scroll = Default::default();
            if section != DataPacks {
                c.world = None;
            }
        }
        c.section = section;
        c.screenshot_layout_open = false;
        c.mod_row_menu = None;
        c.mod_edit_prompt = None;
        c.pending_resource_toggles.clear();
        c.dependency_verification = None;
        c.notice = None;
        c.no_world_tools = false;
        c.metadata_removed = None;
        c.updates = updates::Updates::Closed;
        c.mod_updates = updates::ModUpdates::default();
        c.selected.clear();
        c.anchor = None;
        c.log = None;
        c.servers = ServerView::default();
        c.loading = false;
        c.resource_view_saving = false;
        let Some(backend) = self.backend.clone() else {
            cx.notify();
            return;
        };
        let query = c.folder();
        let log_source = c.log_source();
        c.loading = true;
        if self.content.resource_directory_watch.is_none() {
            if section == Servers {
                self.watch_server_list(cx);
            } else if section.uses_file_table() || section == Screenshots {
                self.watch_resource_directory(section, cx);
            }
        }
        cx.spawn(async move |view, cx| {
            let result = match query {
                Some(folder) => backend
                    .run(Backend::list_content, folder)
                    .await
                    .map(Listing::from),
                None if section == Servers => backend
                    .run(Backend::list_servers, ())
                    .await
                    .map(Listing::from),
                None => backend
                    .run(Backend::list_logs, log_source)
                    .await
                    .map(Listing::from),
            };
            let _ = view.update(cx, |e, cx| {
                let c = &mut e.content;
                if generation != c.generation {
                    return;
                }
                c.loading = false;
                match result {
                    Ok(listing) => {
                        if let Some(folders) = listing.mod_folders {
                            c.mod_folders = folders;
                            if !folders.shows(section) {
                                e.show_page(Page::Files(Mods), cx);
                                return;
                            }
                        }
                        let check_status = section == Servers;
                        let mut listing = listing;
                        if section == Screenshots {
                            listing
                                .items
                                .sort_by_key(|item| std::cmp::Reverse(item.modified));
                            for path in listing.items.iter().filter_map(|item| item.path.clone()) {
                                gpui::ImageSource::from(path).remove_asset(cx);
                            }
                        }
                        c.listing = listing;
                        if section == Logs {
                            e.watch_log_folders(cx);
                        }
                        if check_status {
                            e.load_server_status(generation, cx);
                        }
                        if section == Mods {
                            e.check_mod_updates(cx);
                        }
                    }
                    Err(error) => {
                        c.listing = Listing::default();
                        c.notice = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn change_files(&mut self, edit: FileEdit, cx: &mut Context<Self>) {
        if !self.editable() || self.content.saving || self.content.loading {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let Some(folder) = self.content.folder() else {
            return;
        };
        let finish_draft = matches!(
            edit,
            FileEdit::RenameScreenshot { .. }
                | FileEdit::World(_, WorldAction::Rename(_) | WorldAction::Copy(_))
        );
        let section = self.content.section;
        let generation = self.content.generation;
        self.content.saving = true;
        self.content.in_place_resource_edit = section.uses_pack_table() || section == Screenshots;
        self.content.notice = None;
        cx.spawn(async move |view, cx| {
            let result = backend.run(Backend::edit_files, (folder, edit)).await;
            let _ = view.update(cx, |e, cx| {
                e.content.saving = false;
                e.content.in_place_resource_edit = false;
                if (section.uses_pack_table() || section == Screenshots)
                    && e.content.generation != generation
                {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(result) => {
                        if let Some(path) = result {
                            cx.reveal_path(&path);
                        }
                        if e.content.draft_section() == Some(section) && finish_draft {
                            e.content.draft = None;
                        }
                        if e.content.section == section {
                            if section.uses_pack_table() || section == Screenshots {
                                e.refresh_resources_in_place(Vec::new(), cx);
                            } else {
                                e.load_content(section, false, cx);
                            }
                        }
                    }
                    Err(error) => e.content.notice = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_resource_toggle(&mut self, result: ResourceToggleResult, cx: &mut Context<Self>) {
        let c = &mut self.content;
        let changed: BTreeMap<_, _> = result
            .resource_changes
            .into_iter()
            .map(|change| (change.from.clone(), change))
            .collect();
        let columns = &c.listing.column_preferences.resource_columns;
        let filename_column = columns.iter().position(|column| column.key == "File Name");
        let ranked_columns = [
            ("File Name", &result.filename_order),
            ("Enable", &result.status_order),
        ];
        let ranks = ranked_columns.map(|(key, order)| {
            let column = columns.iter().position(|column| column.key == key);
            let ranks: BTreeMap<_, _> = order
                .iter()
                .enumerate()
                .map(|(rank, name)| (name.as_str(), rank as i32))
                .collect();
            (column, ranks)
        });
        for item in &mut c.listing.items {
            if let Some(change) = changed.get(&item.id) {
                item.id.clone_from(&change.to);
                item.revision.clone_from(&change.revision);
                item.enabled = change.enabled;
                if let Some(path) = &mut item.path {
                    path.set_file_name(&change.to);
                }
                if let Some(cell) =
                    filename_column.and_then(|column| item.resource_cells.get_mut(column))
                {
                    cell.clone_from(&change.to);
                }
            }
            for (column, order) in &ranks {
                if let Some((rank, value)) = column
                    .and_then(|column| item.resource_ranks.get_mut(column))
                    .zip(order.get(item.id.as_str()))
                {
                    *rank = *value;
                }
            }
        }
        if c.section == Mods && !changed.is_empty() {
            for change in changed.values() {
                c.mod_updates
                    .rename_check(&change.from, &change.to, &change.revision);
            }
            self.resume_mod_update_checks(cx);
        }
    }

    fn refresh_resources_in_place(&mut self, reset_ids: Vec<String>, cx: &mut Context<Self>) {
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let c = &mut self.content;
        let generation = c.generation;
        let Some(folder) = c.folder() else { return };
        c.saving = true;
        c.in_place_resource_edit = true;
        cx.spawn(async move |view, cx| {
            let result = backend
                .run(Backend::list_content, folder)
                .await
                .map(Listing::from);
            let _ = view.update(cx, |editor, cx| {
                let c = &mut editor.content;
                c.saving = false;
                c.in_place_resource_edit = false;
                if c.generation != generation {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(mut listing) => {
                        if c.section == Screenshots {
                            listing
                                .items
                                .sort_by_key(|item| std::cmp::Reverse(item.modified));
                        }
                        if let Some(folders) = listing.mod_folders {
                            c.mod_folders = folders;
                            if !folders.shows(c.section) {
                                editor.show_page(Page::MODS, cx);
                                return;
                            }
                        }
                        let matches = |old: &Item, item: &Item| {
                            old.id == item.id
                                && (c.section != Screenshots || old.revision == item.revision)
                        };
                        let selected: BTreeMap<_, _> =
                            c.selection().map(|item| (&item.id, item)).collect();
                        let anchor = c
                            .anchor
                            .and_then(|index| c.listing.items.get(index))
                            .and_then(|old| {
                                listing.items.iter().position(|item| matches(old, item))
                            });
                        if c.section.is_mod() {
                            let icons: BTreeMap<_, _> = c
                                .listing
                                .items
                                .iter()
                                .filter_map(|item| Some((&item.id, item.resource_icon.as_ref()?)))
                                .collect();
                            for item in &mut listing.items {
                                if let Some(incoming) = &item.resource_icon
                                    && let Some(icon) = icons.get(&item.id)
                                    && incoming.bytes == icon.bytes
                                {
                                    item.resource_icon = Some((*icon).clone());
                                }
                            }
                        }
                        c.selected = listing
                            .items
                            .iter()
                            .enumerate()
                            .filter_map(|(index, item)| {
                                selected
                                    .get(&item.id)
                                    .is_some_and(|old| matches(old, item))
                                    .then_some(index)
                            })
                            .collect();
                        c.anchor = anchor;
                        c.listing = listing;
                        if c.section == Mods && !reset_ids.is_empty() {
                            c.mod_updates
                                .forget_checks(reset_ids.iter().map(String::as_str));
                            editor.resume_mod_update_checks(cx);
                        }
                    }
                    Err(error) => {
                        if c.notice.is_none() {
                            c.notice = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn change_resources(
        &mut self,
        ids: Vec<String>,
        action: ResourceAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() || self.content.saving || self.content.loading {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let Some(folder) = self.content.folder() else {
            return;
        };
        if ids.is_empty() {
            return;
        }
        let section = self.content.section;
        let generation = self.content.generation;
        let Some(files) = self.content.listing.selected_files(&ids) else {
            return;
        };
        let trash = matches!(action, ResourceAction::Trash);
        let update_resource_rows = section.uses_file_table() && !trash;
        let mut mod_trash_prompt = None;
        let initial_prompt = if trash {
            let title = if let [id] = ids.as_slice() {
                let Some(item) = self
                    .content
                    .listing
                    .items
                    .iter()
                    .find(|item| id == &item.id)
                else {
                    return;
                };
                if section.is_mod() {
                    format!("'{}'", item.name)
                } else {
                    format!("“{}”", item.name)
                }
            } else {
                format!("{} items", ids.len())
            };
            if section.is_mod() {
                let heading = format!("Remove {title} from mod list?");
                mod_trash_prompt =
                    Some(self.open_mod_edit_prompt(ModEditConfirmation::Trash(heading), cx));
                None
            } else {
                Some(window.prompt(
                    PromptLevel::Warning,
                    &format!("Move {title} to the Trash?"),
                    None,
                    &["Cancel", "Move to Trash"],
                    cx,
                ))
            }
        } else {
            None
        };
        if update_resource_rows && let ResourceAction::Enable(enabled) = action {
            self.content
                .pending_resource_toggles
                .extend(ids.iter().map(|id| (id.clone(), enabled)));
        }
        let mut edit = ResourceEdit {
            files,
            action,
            confirmation: None,
        };
        self.content.saving = true;
        self.content.in_place_resource_edit = section.uses_file_table();
        self.content.notice = None;
        cx.spawn_in(window, async move |view, cx| {
            let result = async {
                if let Some(prompt) = mod_trash_prompt
                    && prompt.recv().await != Ok(ModEditChoice::Apply)
                {
                    return Ok(None);
                }
                if let Some(prompt) = initial_prompt
                    && prompt.await != Ok(1)
                {
                    return Ok(None);
                }
                loop {
                    let result = backend
                        .run(Backend::edit_resources, (folder.clone(), edit.clone()))
                        .await?;
                    let ResourceResult::Confirm {
                        token,
                        enable,
                        related,
                    } = result
                    else {
                        return Ok::<_, String>(Some(result));
                    };
                    let remaining = related.len().saturating_sub(12);
                    let names = related.into_iter().take(12).collect();
                    let prompt = view
                        .update(cx, |editor, cx| {
                            if editor.content.generation != generation
                                || editor.page != Page::Files(section)
                                || !editor.editable()
                            {
                                return None;
                            }
                            Some(editor.open_mod_edit_prompt(
                                ModEditConfirmation::Related {
                                    enable,
                                    names,
                                    remaining,
                                },
                                cx,
                            ))
                        })
                        .ok()
                        .flatten();
                    let Some(prompt) = prompt else {
                        return Ok(None);
                    };
                    let Ok(choice) = prompt.recv().await else {
                        return Ok(None);
                    };
                    edit.confirmation = Some(RelatedChoice {
                        token,
                        apply: choice == ModEditChoice::ApplyRelated,
                    });
                }
            }
            .await;
            let _ = view.update(cx, |editor, cx| {
                editor.content.saving = false;
                editor.content.in_place_resource_edit = false;
                editor.content.pending_resource_toggles.clear();
                if editor.content.generation == generation {
                    match result {
                        Ok(Some(ResourceResult::Toggled(result))) if update_resource_rows => {
                            editor.finish_resource_toggle(result, cx)
                        }
                        Ok(Some(_)) if section.uses_file_table() => {
                            editor.refresh_resources_in_place(Vec::new(), cx)
                        }
                        Ok(Some(_)) => editor.load_content(section, false, cx),
                        Ok(None) => {}
                        Err(error) => {
                            if section.uses_file_table() {
                                editor.refresh_resources_in_place(Vec::new(), cx);
                            } else {
                                editor.load_content(section, false, cx);
                            }
                            editor.content.notice = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn mod_status_notification(&self, cx: &Context<Self>) -> Option<Div> {
        use super::super::notification::Notification;

        let mut messages = self.download_notification_messages();
        let section = self.content.section;
        let installed_content = self.page == Page::Files(section);
        let installed_mods = installed_content && section.is_mod();
        let installed_packs = installed_content && section.uses_pack_rows();
        let no_world_tools = installed_content && section == Worlds && self.content.no_world_tools;
        if no_world_tools {
            messages.push(Notification::status(
                "world-tools-unconfigured",
                translate("No world tools configured"),
            ));
        }
        let error_id = if matches!(self.page, Page::ArchivedLog(_)) {
            Some("archived-log-error".into())
        } else if installed_content
            && (section.uses_file_table()
                || !self.content.draft.as_ref().is_some_and(Draft::is_popup))
        {
            Some(match section {
                Worlds => "instance-worlds-error".into(),
                Servers => "instance-servers-error".into(),
                Screenshots => "instance-screenshots-error".into(),
                Logs => "instance-content-error".into(),
                _ => section.resource_accessibility_id("error"),
            })
        } else {
            None
        };
        let notice = self.content.notice.as_ref().or_else(|| {
            self.content
                .listing
                .log_watch_error
                .as_ref()
                .filter(|_| self.page == Page::Files(Logs))
        });
        if let (Some(id), Some(message)) = (&error_id, notice) {
            messages.push(Notification::new(id.clone(), message.clone()));
        }
        if self.page == Page::ModExport
            && let Some(export) = &self.content.mod_export
        {
            messages.extend(export.notification());
        }
        if installed_mods {
            let content = &self.content;
            if let Some(count) = content.metadata_removed {
                let text = if count == 0 {
                    "No saved update metadata to reset."
                } else {
                    "Update metadata reset."
                };
                messages.push(Notification::status(
                    section.resource_accessibility_id("reset-status"),
                    translate(text),
                ));
            }
            let status = if content.loading
                || (content.saving && !content.in_place_resource_edit)
                || content.notice.is_some()
                || content.listing.items.is_empty()
            {
                None
            } else if !content.query.read(cx).value().trim().is_empty()
                && content.visible(cx).is_empty()
            {
                Some("No matching mods.")
            } else {
                None
            };
            if let Some(status) = status {
                messages.push(Notification::status(
                    "installed-mods-status",
                    translate(status),
                ));
            }
        }
        messages.retain(|message| !self.dismissed_mod_status.contains(message));
        if messages.is_empty() {
            return None;
        }

        let show_loader_action = self.editable()
            && messages
                .iter()
                .any(|message| message.id.as_ref() == "download-missing-loader");
        let label = self.downloads.notice.as_ref().map_or(
            match section {
                TexturePacks if installed_packs => "Texture Packs notification",
                ShaderPacks if installed_packs => "Shader Packs notification",
                ResourcePacks if installed_packs => "Resource Packs notification",
                DataPacks if installed_packs => "Data Packs notification",
                Worlds => "Worlds notification",
                Servers => "Servers notification",
                Screenshots => "Screenshots notification",
                Logs => "Logs notification",
                _ => "Mods notification",
            },
            |notice| notice.title,
        );
        let dismissed = messages.clone();
        let id = "mods-status-notification";
        let close = self.dismissals.close(
            id,
            &messages,
            self.notification_duration(cx),
            move |editor: &mut Self, cx| {
                for message in &dismissed {
                    if message.id.as_ref() == "download-status" {
                        editor.downloads.notice = None;
                    } else if message.id.as_ref() == "world-tools-unconfigured" {
                        editor.content.no_world_tools = false;
                    } else if error_id.as_deref() == Some(message.id.as_ref()) {
                        if editor.content.notice.as_deref() == Some(message.text.as_ref()) {
                            editor.content.notice = None;
                        } else if editor.content.listing.log_watch_error.as_deref()
                            == Some(message.text.as_ref())
                        {
                            editor.content.listing.log_watch_error = None;
                        }
                    } else if message.id == "mod-metadata-export-status" {
                        if let Some(export) = &mut editor.content.mod_export {
                            export.dismiss(message);
                        }
                    } else if installed_mods
                        && message.id == section.resource_accessibility_id("reset-status")
                    {
                        editor.content.metadata_removed = None;
                    } else if !editor.dismissed_mod_status.contains(message) {
                        editor.dismissed_mod_status.push(message.clone());
                    }
                }
                cx.notify();
            },
        );
        let actions = div()
            .flex()
            .gap_2()
            .when(show_loader_action, |actions| {
                actions.child(self.resource_button(
                    "download-install-loader".into(),
                    "Go to Version".into(),
                    true,
                    cx,
                    |editor, _, cx| editor.go_to_download_loader(cx),
                ))
            })
            .child(self.resource_button(
                "download-status-close".into(),
                "Close".into(),
                true,
                cx,
                move |editor, _, cx| close(editor, cx),
            ));
        Some(self.dismissals.popup(
            id,
            translate(label),
            self.notification_position(cx),
            messages,
            actions,
        ))
    }

    pub(super) fn metadata_reset_notification(&self, cx: &Context<Self>) -> Option<Div> {
        use super::super::notification::Notification;

        let section = self.content.section;
        if section.is_mod() || self.page != Page::Files(section) {
            return None;
        }
        let count = self.content.metadata_removed?;
        let message = if count == 0 {
            "No saved update metadata to reset."
        } else {
            "Update metadata reset."
        };
        let id = "resource-metadata-reset-notification";
        let messages = vec![Notification::status(
            section.resource_accessibility_id("reset-status"),
            translate(message),
        )];
        let close = self.dismissals.close(
            id,
            &messages,
            self.notification_duration(cx),
            |editor: &mut Self, cx| {
                editor.content.metadata_removed = None;
                cx.notify();
            },
        );
        Some(self.dismissals.popup(
            id,
            translate("Settings notification"),
            self.notification_position(cx),
            messages,
            self.resource_button(
                "resource-metadata-reset-dismiss".into(),
                "Close".into(),
                true,
                cx,
                move |editor, _, cx| close(editor, cx),
            ),
        ))
    }

    fn reset_update_metadata(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let section = self.content.section;
        if !section.is_resource() || !self.editable() || self.content.loading || self.content.saving
        {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let ids = self
            .content
            .selection()
            .map(|item| item.id.clone())
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return;
        }
        let generation = self.content.generation;
        let selection_count = ids.len();
        let Some(folder) = self.content.folder() else {
            return;
        };
        let Some(files) = self.content.listing.selected_files(&ids) else {
            return;
        };
        let mut request = ResetMetadata {
            files,
            confirmation: None,
        };
        self.content.saving = true;
        self.content.in_place_resource_edit = section.uses_file_table();
        self.content.notice = None;
        self.content.metadata_removed = None;
        cx.spawn_in(window, async move |view, cx| {
            let result = async {
                let mut response = backend.run(Backend::reset_resource_metadata,(folder.clone(),request.clone())).await?;
                if let MetadataResult::Confirm(token)=response {
                    let prompt = cx
                        .update(|window, app| {
                            view.update(app, |editor, cx| {
                                if editor.content.generation != generation || !editor.editable() {
                                    return None;
                                }
                                Some(window.prompt(
                                    PromptLevel::Warning,
                                    &format!("Reset update metadata for {selection_count} selected items?"),
                                    Some("The installed items will stay in place."),
                                    &["Cancel", "Reset Update Metadata"],
                                    cx,
                                ))
                            })
                            .ok()
                            .flatten()
                        })
                        .ok()
                        .flatten();
                    let Some(prompt) = prompt else {
                        return Ok(None);
                    };
                    if prompt.await != Ok(1)
                        || !view
                            .update(cx, |editor, _| {
                                editor.content.generation == generation && editor.editable()
                            })
                            .unwrap_or(false)
                    {
                        return Ok(None);
                    }
                    request.confirmation=Some(token);
                    response=backend.run(Backend::reset_resource_metadata,(folder,request)).await?;
                }
                match response {
                    MetadataResult::Removed(count)=>Ok(Some(count)),
                    MetadataResult::Confirm(_)=>Err("The selected content or update metadata changed. Select the items again.".to_string()),
                }
            }
            .await;
            let _ = view.update(cx, |editor, cx| {
                editor.content.saving = false;
                editor.content.in_place_resource_edit = false;
                if editor.content.generation == generation {
                    match result {
                        Ok(Some(count)) => {
                            if section.uses_file_table() {
                                if count > 0 {
                                    editor.refresh_resources_in_place(ids, cx);
                                }
                            } else {
                                editor.load_content(section, false, cx);
                            }
                            editor.content.metadata_removed = Some(count);
                        }
                        Ok(None) => {}
                        Err(error) => {
                            if section.uses_file_table() {
                                editor.refresh_resources_in_place(ids, cx);
                            } else {
                                editor.load_content(section, false, cx);
                            }
                            editor.content.notice = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn choose_world_tool(
        &mut self,
        world: &Item,
        position: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() || self.content.saving || self.content.loading {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let id = world.id.clone();
        let selected_world = world.world_selection();
        let generation = self.content.generation;
        cx.spawn_in(window, async move |view, cx| {
            let result = backend.settings().await;
            let _ = cx.update(|window, app| {
                view.update(app, |editor, cx| {
                    if editor.page != Page::Files(Worlds)
                        || !editor.content.current_world(&id, generation)
                        || !editor.editable()
                    {
                        return;
                    }
                    let command_map = match result {
                        Ok(result) => result
                            .values
                            .get("WorldTools")
                            .and_then(|value| {
                                serde_json::from_str::<BTreeMap<String, String>>(value).ok()
                            })
                            .unwrap_or_default(),
                        Err(error) => {
                            editor.content.notice = Some(error);
                            cx.notify();
                            return;
                        }
                    };
                    let names: Vec<_> = command_map
                        .into_iter()
                        .filter(|(name, command)| {
                            !name.trim().is_empty() && !command.trim().is_empty()
                        })
                        .map(|(name, _)| name)
                        .collect();
                    editor.content.no_world_tools = names.is_empty();
                    cx.notify();
                    if names.is_empty() {
                        return;
                    }
                    use crate::workspace::view::context_menu::{Item, Popup};
                    let items = names
                        .iter()
                        .enumerate()
                        .map(|(index, name)| {
                            Item::new(index.to_string(), name.clone(), "external-tools", true)
                        })
                        .collect();
                    editor.popup_menu = Popup::open(
                        "world-tools-menu",
                        translate("World Tools…"),
                        position,
                        items,
                        window,
                        cx,
                        move |editor, index, _, cx| {
                            if editor.editable()
                                && editor.page == Page::Files(Worlds)
                                && editor.content.current_world(&id, generation)
                            {
                                editor.change_files(
                                    FileEdit::World(
                                        selected_world.clone(),
                                        WorldAction::LaunchTool(names[index].clone()),
                                    ),
                                    cx,
                                );
                            }
                        },
                    );
                })
            });
        })
        .detach();
    }

    fn add_files(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.editable() || self.content.saving || self.content.loading {
            return;
        }
        let section = self.content.section;
        let generation = self.content.generation;
        if section.is_mod()
            && let Ok(owner) = self.home.read(cx)
            && let Some(folder) = &owner.sheep.mods_directory
        {
            let pick = match crate::platform::pick_files_in(cx, window, folder, true) {
                Ok(pick) => pick,
                Err(error) => {
                    self.content.notice = Some(error.to_string());
                    cx.notify();
                    return;
                }
            };
            cx.spawn(async move |view, cx| {
                if let Ok(paths) = pick.recv().await
                    && !paths.is_empty()
                {
                    let _ = view.update(cx, |editor, cx| {
                        if editor.content.generation == generation {
                            editor.change_files(FileEdit::Add(paths), cx);
                        }
                    });
                }
            })
            .detach();
            return;
        }
        let pick = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: section != Screenshots,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |view, cx| {
            let result = pick.await;
            let _ = view.update(cx, |e, cx| {
                if e.content.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(Some(paths))) => e.change_files(FileEdit::Add(paths), cx),
                    Ok(Err(error)) => e.content.notice = Some(error.to_string()),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn trash_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self
            .content
            .selection()
            .map(|item| item.id.clone())
            .collect();
        self.trash_items(ids, window, cx);
    }

    fn trash_items(&mut self, ids: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let c = &self.content;
        let generation = c.generation;
        if ids.is_empty() {
            return;
        }
        if !matches!(c.section, Worlds | Screenshots | Servers | Logs) {
            self.change_resources(ids, ResourceAction::Trash, window, cx);
            return;
        }
        let title = if let [id] = ids.as_slice() {
            let Some(item) = c.listing.items.iter().find(|item| item.id == *id) else {
                return;
            };
            format!("“{}”", item.name)
        } else {
            format!("{} items", ids.len())
        };
        if c.section == Logs {
            return self.confirm_log_trash(title, ids, window, cx);
        }
        let (question, confirm) = if c.section == Servers {
            (format!("Remove {title} from the server list?"), "Remove")
        } else if c.section == Worlds {
            (format!("Delete {title}?"), "Delete")
        } else {
            (format!("Move {title} to the Trash?"), "Move to Trash")
        };
        enum Removal {
            Files(FileEdit),
            Servers(ServerEdit),
        }
        let removal = match c.section {
            Servers => Removal::Servers(ServerEdit::Remove(ids)),
            Worlds => {
                let mut worlds = Vec::new();
                for id in ids {
                    let Some(item) = c.listing.items.iter().find(|item| item.id == id) else {
                        return;
                    };
                    worlds.push(item.world_selection());
                }
                Removal::Files(FileEdit::TrashWorlds(worlds))
            }
            Screenshots => {
                let Some(files) = c.listing.selected_files(&ids) else {
                    return;
                };
                Removal::Files(FileEdit::TrashScreenshots {
                    files,
                    allow_permanent_delete: true,
                })
            }
            _ => return,
        };
        let prompt = window.prompt(
            PromptLevel::Warning,
            &question,
            match c.section {
                Worlds => {
                    Some("The selected worlds and their player data will be moved to the Trash.")
                }
                Screenshots => {
                    Some("If an image can’t be moved to the Trash, it will be permanently deleted.")
                }
                _ => None,
            },
            &["Cancel", confirm],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if prompt.await == Ok(1) {
                let _ = view.update(cx, |e, cx| {
                    if generation == e.content.generation {
                        match removal {
                            Removal::Files(edit) => e.change_files(edit, cx),
                            Removal::Servers(edit) => e.change_servers(edit, cx),
                        }
                    }
                });
            }
        })
        .detach();
    }

    fn edit_file(&mut self, action: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.content.dirty(cx) {
            if let Some(section) = self.content.draft_section() {
                self.select(Page::Files(section), cx);
            }
            return;
        }
        let section = self.content.section;
        let item = self.content.selection().next().cloned();
        let policy = if action == "edit" {
            item.as_ref().map(|i| i.resource_policy).unwrap_or_default()
        } else {
            ServerPolicy::Ask
        };
        let file_revision = item
            .as_ref()
            .map(|item| item.revision.clone())
            .unwrap_or_default();
        let world_identity = item.as_ref().and_then(|item| item.world_identity.clone());
        let (id, old, addr) = if action == "add" {
            (None, String::new(), String::new())
        } else if let Some(item) = item {
            (
                Some(item.id),
                if action == "copy" {
                    format!("{} Copy", item.name)
                } else if section == Screenshots {
                    screenshot_stem(&item.name).to_owned()
                } else {
                    item.name
                },
                item.address.unwrap_or_default(),
            )
        } else {
            return;
        };
        let name = cx.new(|cx| {
            let input = TextInput::new(&old, "Name", cx).accessible_label("Name");
            match (section, action) {
                (Worlds, "copy") => input.inset().accessible_id("world-copy-name"),
                (Worlds, "rename") => input.inset().accessible_id("world-rename-name"),
                (Servers, "add") => input.inset().accessible_id("server-add-name"),
                (Servers, "edit") => input.accessible_id("server-edit-name"),
                (Screenshots, "rename") => input.inset().accessible_id("screenshot-rename-name"),
                _ => input,
            }
        });
        let address = cx.new(|cx| {
            let input =
                TextInput::new(&addr, "Server address", cx).accessible_label("Server address");
            match (section, action) {
                (Servers, "add") => input.inset().accessible_id("server-add-address"),
                (Servers, "edit") => input.accessible_id("server-edit-address"),
                _ => input,
            }
        });
        cx.observe(&name, |_, _, cx| cx.notify()).detach();
        cx.observe(&address, |_, _, cx| cx.notify()).detach();
        window.focus(&name.read(cx).focus_handle(), cx);
        self.content.draft = Some(Draft {
            section,
            id,
            file_revision,
            world_identity,
            name,
            address,
            action,
            policy,
            original: (old, addr, policy),
        });
        cx.notify();
    }

    fn file_form(&self, d: &Draft, cx: &Context<Self>) -> Div {
        let title = match d.action {
            "add" => "Add Server",
            "edit" => "Edit Server",
            "rename" => "Rename World",
            _ => "Copy World",
        };
        let can_save = self.editable()
            && !self.content.saving
            && !self.content.loading
            && !d.name.read(cx).value().trim().is_empty()
            && (d.section != Servers || !d.address.read(cx).value().trim().is_empty());
        card()
            .p_4()
            .gap_3()
            .child(section_title(title))
            .when(!d.is_popup(), |form| {
                form.child("Name").child(d.name.clone())
            })
            .when(d.is_popup(), |form| {
                form.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(translate("Name"))
                        .child(d.name.clone()),
                )
            })
            .when(d.is_popup(), |form| {
                let error_id = if d.section == Servers {
                    "server-add-error"
                } else {
                    "world-edit-error"
                };
                form.children(self.content.notice.as_ref().map(|message| {
                    div()
                        .id(error_id)
                        .accessibility_id(error_id)
                        .role(Role::Alert)
                        .aria_label(message.clone())
                        .text_color(color("window.danger"))
                        .child(message.clone())
                }))
            })
            .when(d.section == Servers, |col| {
                col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(translate("Server address"))
                        .child(d.address.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child("Resource packs")
                        .children(
                            [
                                ("ask", "Ask", ServerPolicy::Ask),
                                ("always", "Always download", ServerPolicy::Always),
                                ("never", "Never download", ServerPolicy::Never),
                            ]
                            .map(|(key, label, policy)| {
                                let selected = d.policy == policy;
                                self.resource_button(
                                    format!("server-resource-packs/{key}"),
                                    translate(label).to_string(),
                                    !self.content.saving,
                                    cx,
                                    move |editor, _, cx| {
                                        if let Some(draft) = &mut editor.content.draft {
                                            draft.policy = policy;
                                            cx.notify();
                                        }
                                    },
                                )
                                .role(Role::RadioButton)
                                .aria_toggled(if selected {
                                    accesskit::Toggled::True
                                } else {
                                    accesskit::Toggled::False
                                })
                                .when(selected, |button| {
                                    button
                                        .bg(color("window.selection"))
                                        .border_color(color("window.accent"))
                                })
                            }),
                        ),
                )
            })
            .when(d.section == Worlds, |col| {
                col.child(muted("This name is also used for the world folder."))
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .justify_end()
                    .child(self.resource_button(
                        "cancel-file-edit".into(),
                        "Cancel".into(),
                        !self.content.saving,
                        cx,
                        |editor, _, cx| {
                            editor.content.draft = None;
                            editor.content.notice = None;
                            cx.notify();
                        },
                    ))
                    .child(self.resource_control(
                        primary("save-file-edit", title, can_save),
                        "save-file-edit".into(),
                        can_save,
                        cx,
                        |editor, _, cx| {
                            if let Some(draft) = &editor.content.draft {
                                if draft.section == Servers {
                                    let edit = ServerEdit::Save {
                                        id: draft.id.clone(),
                                        name: draft.name.read(cx).value().to_string(),
                                        address: draft.address.read(cx).value().to_string(),
                                        policy: Some(draft.policy),
                                    };
                                    editor.change_servers(edit, cx);
                                    return;
                                }
                                let Some(id) = draft.id.clone() else { return };
                                let name = draft.name.read(cx).value().to_owned();
                                let edit = match (draft.section, draft.action) {
                                    (Worlds, "copy" | "rename") => FileEdit::World(
                                        WorldSelection {
                                            id,
                                            identity: draft
                                                .world_identity
                                                .clone()
                                                .unwrap_or_default(),
                                        },
                                        if draft.action == "copy" {
                                            WorldAction::Copy(name)
                                        } else {
                                            WorldAction::Rename(name)
                                        },
                                    ),
                                    (Screenshots, "rename") => FileEdit::RenameScreenshot {
                                        file: FileSelection {
                                            id,
                                            revision: draft.file_revision.clone(),
                                        },
                                        name,
                                    },
                                    _ => return,
                                };
                                editor.change_files(edit, cx);
                            }
                        },
                    )),
            )
    }

    pub(super) fn file_edit_popup(&self, cx: &Context<Self>) -> Option<Div> {
        let draft = self.content.draft.as_ref()?;
        if self.page != Page::Files(draft.section) || !draft.is_popup() {
            return None;
        }
        let (id, title) = match draft.action {
            "add" => ("server-add-dialog", "Add Server"),
            "rename" => ("world-rename-dialog", "Rename World"),
            _ => ("world-copy-dialog", "Copy World"),
        };
        let dialog = self
            .file_form(draft, cx)
            .w(px(420.))
            .max_w_full()
            .bg(color("window.surface"))
            .text_size(px(13.))
            .line_height(px(18.))
            .id(id)
            .accessibility_id(id)
            .role(Role::Dialog)
            .aria_label(translate(title))
            .a11y_synthetic_children(|tree| tree.parent_node().set_modal())
            .tab_group()
            .on_key_down(
                cx.listener(|editor, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && !editor.content.saving {
                        editor.content.draft = None;
                        editor.content.notice = None;
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            );
        Some(super::modal(dialog))
    }

    fn select_file(
        &mut self,
        index: usize,
        shift: bool,
        extend_selection: bool,
        cx: &mut Context<Self>,
    ) {
        self.cancel_upload_confirmation(cx);
        let c = &mut self.content;
        if c.listing.items[index].active {
            return;
        }
        if shift && let Some(start) = c.anchor {
            let displayed = c.visible(cx);
            let start = displayed.iter().position(|&row| row == start);
            let end = displayed.iter().position(|&row| row == index);
            if let (Some(start), Some(end)) = (start, end) {
                c.selected = displayed[start.min(end)..=start.max(end)]
                    .iter()
                    .filter(|&&i| !c.listing.items[i].active)
                    .copied()
                    .collect();
            }
        } else {
            if !extend_selection {
                c.selected.clear();
            }
            if !c.selected.insert(index) {
                c.selected.remove(&index);
            }
            c.anchor = Some(index);
        }
        cx.notify();
    }

    fn resource_button<F>(
        &self,
        id: String,
        label: String,
        enabled: bool,
        cx: &Context<Self>,
        action: F,
    ) -> Stateful<Div>
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + Clone + 'static,
    {
        self.resource_control(button(id.clone(), label, enabled), id, enabled, cx, action)
    }

    fn resource_control<F>(
        &self,
        control: Stateful<Div>,
        id: String,
        enabled: bool,
        cx: &Context<Self>,
        action: F,
    ) -> Stateful<Div>
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + Clone + 'static,
    {
        let editor = cx.weak_entity();
        control
            .accessibility_id(id)
            .when(!enabled, disabled_control)
            .when(enabled, |button| {
                let press = action.clone();
                let key = action.clone();
                button
                    .on_click(cx.listener(move |e, _, window, cx| {
                        cx.stop_propagation();
                        action(e, window, cx);
                    }))
                    .on_key_down(
                        cx.listener(move |e, event: &gpui::KeyDownEvent, window, cx| {
                            if matches!(event.keystroke.key.as_str(), "space" | "enter")
                                && !event.keystroke.modifiers.modified()
                            {
                                if !event.is_held {
                                    key(e, window, cx);
                                }
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                        }),
                    )
                    .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                        let _ = editor.update(cx, |e, cx| press(e, window, cx));
                    })
            })
    }

    fn sort_resources(&mut self, column: String, cx: &mut Context<Self>) {
        let c = &mut self.content;
        if c.loading || c.saving || c.resource_view_saving || !c.section.is_resource() {
            return;
        }
        let descending = c
            .listing
            .column_preferences
            .resource_sort
            .as_ref()
            .is_some_and(|previous| previous.column == column && !previous.descending);
        self.save_resource_sort(SortEdit::Column { column, descending }, true, cx);
    }

    fn save_resource_sort(&mut self, edit: SortEdit, scroll_to_top: bool, cx: &mut Context<Self>) {
        let c = &mut self.content;
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let generation = c.generation;
        let Some(folder) = c.folder() else {
            return;
        };
        c.resource_view_saving = true;
        c.notice = None;
        cx.spawn(async move |view, cx| {
            let result = backend
                .run(Backend::save_resource_sort, (folder, edit))
                .await;
            let _ = view.update(cx, |editor, cx| {
                let c = &mut editor.content;
                if c.generation != generation {
                    return;
                }
                c.resource_view_saving = false;
                match result {
                    Ok(sort) => {
                        c.listing.column_preferences.resource_sort = Some(sort);
                        if scroll_to_top {
                            c.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
                        }
                    }
                    Err(error) => c.notice = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn observe_resource_columns(cx: &mut Context<Self>) {
        cx.observe_global::<ResourceColumnsChanged>(|editor, cx| {
            let change = cx.global::<ResourceColumnsChanged>();
            let c = &editor.content;
            if cx.entity_id() == change.0
                || c.section != change.1
                || c.listing.column_preferences.override_resource_columns
            {
                return;
            }
            let Some(backend) = editor.backend.clone() else {
                return;
            };
            let generation = c.generation;
            let Some(folder) = c.folder() else { return };
            cx.spawn(async move |view, cx| {
                let result = backend.run(Backend::resource_columns, folder).await;
                let _ = view.update(cx, |editor, cx| {
                    let c = &mut editor.content;
                    if c.generation != generation
                        || c.listing.column_preferences.override_resource_columns
                    {
                        return;
                    }
                    match result {
                        Ok(preferences) => c.listing.column_preferences = preferences,
                        Err(error) => c.notice = Some(error),
                    }
                    cx.notify();
                });
            })
            .detach();
        })
        .detach();
    }

    fn save_resource_columns(&mut self, change: ColumnEdit, cx: &mut Context<Self>) {
        let c = &mut self.content;
        if !c.section.is_resource()
            || !c.resource_columns_open
            || c.loading
            || c.saving
            || c.resource_view_saving
        {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let generation = c.generation;
        let Some(folder) = c.folder() else { return };
        let section = c.section;
        let visibility = matches!(change, ColumnEdit::Visibility { .. });
        c.resource_view_saving = true;
        c.notice = None;
        cx.spawn(async move |view, cx| {
            let result = backend
                .run(Backend::save_resource_columns, (folder, change))
                .await;
            let _ = view.update(cx, |editor, cx| {
                if visibility
                    && result
                        .as_ref()
                        .is_ok_and(|prefs| !prefs.override_resource_columns)
                {
                    let source = cx.entity_id();
                    cx.set_global(ResourceColumnsChanged(source, section));
                }
                let c = &mut editor.content;
                if c.generation != generation {
                    return;
                }
                c.resource_view_saving = false;
                match result {
                    Ok(preferences) => {
                        if c.listing.column_preferences.resource_sort != preferences.resource_sort {
                            c.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
                        }
                        c.listing.column_preferences = preferences;
                    }
                    Err(error) => c.notice = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn column_toggle<F>(
        &self,
        id: String,
        label: String,
        checked: bool,
        cx: &Context<Self>,
        action: F,
    ) -> Stateful<Div>
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + Clone + 'static,
    {
        let enabled = self.editable()
            && !self.content.saving
            && !self.content.loading
            && !self.content.resource_view_saving;
        let show_enabled = enabled
            || (self.content.section.uses_pack_table()
                && self.editable()
                && !self.content.loading
                && !self.content.show_saving());
        let state = if checked {
            accesskit::Toggled::True
        } else {
            accesskit::Toggled::False
        };
        let control = if self.content.section.uses_file_table() {
            resource_checkbox(&id, state, show_enabled)
                .px_2()
                .py_1()
                .child(div().min_w_0().truncate().child(translate(&label)))
        } else {
            let mark = if checked { "✓" } else { "□" };
            button(id.clone(), format!("{mark} {label}"), enabled)
        };
        self.resource_control(control, id, enabled, cx, action)
            .role(Role::CheckBox)
            .aria_label(label)
            .aria_toggled(state)
    }

    fn resource_column_picker(&self, cx: &Context<Self>) -> Stateful<Div> {
        let preferences = &self.content.listing.column_preferences;
        let instance_only = preferences.override_resource_columns;
        div()
            .id("installed-resource-column-picker")
            .accessibility_id("installed-resource-column-picker")
            .role(Role::Group)
            .aria_label("Installed resource columns")
            .flex()
            .flex_none()
            .when(self.content.section.uses_file_table(), |menu| {
                menu.flex_col().gap_1()
            })
            .when(!self.content.section.uses_file_table(), |picker| {
                picker
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .bg(color("controls.card"))
                    .rounded_md()
            })
            .when(!self.content.section.uses_file_table(), |picker| {
                picker.child(self.column_toggle(
                    "installed-resource-columns-override".into(),
                    "Only in this instance".into(),
                    instance_only,
                    cx,
                    move |editor, _, cx| {
                        editor.save_resource_columns(ColumnEdit::Override(!instance_only), cx)
                    },
                ))
            })
            .children(
                preferences
                    .resource_columns
                    .iter()
                    .filter(|column| column.hideable && column.available_in(self.content.section))
                    .map(|column| {
                        let key = column.key.clone();
                        let visible = !column.shown;
                        self.column_toggle(
                            column.control_id("installed-resource-column"),
                            column.label.clone(),
                            column.shown,
                            cx,
                            move |editor, _, cx| {
                                editor.save_resource_columns(
                                    ColumnEdit::Visibility {
                                        column: key.clone(),
                                        visible,
                                    },
                                    cx,
                                )
                            },
                        )
                    }),
            )
    }

    fn resource_selection_checkbox(&self, index: Option<usize>, cx: &Context<Self>) -> Div {
        use accesskit::Toggled;
        let c = &self.content;
        let section = c.section;
        let (id, label, state, has_rows) = if let Some(index) = index {
            (
                section.resource_accessibility_id(&format!("select/{index}")),
                format!("Select {}", c.listing.items[index].name),
                if c.selected.contains(&index) {
                    Toggled::True
                } else {
                    Toggled::False
                },
                !c.listing.items[index].active,
            )
        } else {
            let mut visible = c.visible(cx);
            visible.retain(|&i| !c.listing.items[i].active);
            let selected = visible
                .iter()
                .filter(|index| c.selected.contains(index))
                .count();
            let state = if selected == 0 {
                Toggled::False
            } else if selected == visible.len() {
                Toggled::True
            } else {
                Toggled::Mixed
            };
            (
                section.resource_accessibility_id("select-all"),
                if section.is_mod() {
                    "Select all visible mods".to_owned()
                } else {
                    format!("Select all visible {}", section.info().0.to_lowercase())
                },
                state,
                !visible.is_empty(),
            )
        };
        let enabled = has_rows && !c.loading && !c.show_saving();
        let generation = c.generation;
        let control = resource_checkbox(&id, state, enabled)
            .aria_label(label)
            .p_1();
        div()
            .w(px(RESOURCE_SELECTION_WIDTH))
            .flex_none()
            .flex()
            .items_center()
            .child(
                self.resource_control(control, id, enabled, cx, move |editor, _, cx| {
                    if editor.content.generation != generation || editor.content.show_saving() {
                        return;
                    }
                    if let Some(index) = index {
                        editor.select_file(index, false, true, cx);
                    } else {
                        let mut visible = editor.content.visible(cx);
                        visible.retain(|&i| !editor.content.listing.items[i].active);
                        if visible
                            .iter()
                            .all(|index| editor.content.selected.contains(index))
                        {
                            editor.content.selected.clear();
                        } else {
                            editor.content.selected = visible.into_iter().collect();
                        }
                        editor.content.anchor = None;
                        cx.notify();
                    }
                }),
            )
    }

    fn resource_status_toggle(&self, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let c = &self.content;
        let item = &c.listing.items[index];
        let editable = self.editable() && !c.show_saving() && !c.loading;
        let toggle_available = editable && item.can_toggle;
        let can_toggle = toggle_available && !c.saving;
        let generation = c.generation;
        let status_id = c
            .section
            .resource_accessibility_id(&format!("status/{index}"));
        let status = shell::launcher_toggle(
            status_id.clone(),
            format!("Enabled: {}", item.name).into(),
            c.displayed_resource_enabled(item),
            toggle_available,
        );
        let item_id = item.id.clone();
        let turn_on = !item.enabled;
        self.resource_control(
            status,
            status_id,
            can_toggle,
            cx,
            move |editor, window, cx| {
                if editor.content.generation == generation {
                    editor.change_resources(
                        vec![item_id.clone()],
                        ResourceAction::Enable(turn_on),
                        window,
                        cx,
                    );
                }
            },
        )
    }

    fn resource_trash_button(&self, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let c = &self.content;
        let item = &c.listing.items[index];
        let visible_enabled = self.editable() && !c.loading && !c.show_saving();
        let enabled = visible_enabled && !c.saving;
        let generation = c.generation;
        let id = c
            .section
            .resource_accessibility_id(&format!("trash/{index}"));
        let item_id = item.id.clone();
        self.resource_control(
            super::super::account_window::hint_below(
                resource_row_icon_button(
                    &id,
                    format!("Move {} to Trash", item.name),
                    "delete",
                    visible_enabled,
                ),
                translate("Remove"),
            ),
            id,
            enabled,
            cx,
            move |editor, window, cx| {
                if editor.content.generation == generation {
                    editor.change_resources(
                        vec![item_id.clone()],
                        ResourceAction::Trash,
                        window,
                        cx,
                    );
                }
            },
        )
    }

    fn mod_row_actions(&self, index: usize, cx: &Context<Self>) -> Div {
        let section = self.content.section;
        div()
            .w(mod_actions_width(section))
            .flex_none()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .when(section == Mods, |row| {
                row.child(self.mod_update_icon(index, cx))
                    .child(self.mod_update_lock(index, cx))
            })
            .child(self.resource_status_toggle(index, cx))
            .child(self.resource_trash_button(index, cx))
    }

    fn resource_header(&self, cx: &Context<Self>) -> Div {
        let c = &self.content;
        let enabled = self.editable() && !c.show_saving() && !c.loading && !c.resource_view_saving;
        div()
            .flex()
            .flex_none()
            .h(px(32.))
            .items_center()
            .px_3()
            .when(c.section.uses_file_table(), |row| {
                row.px(px(super::super::table::CONTENT_INSET))
                    .mr(px(super::super::scrollbar::TRACK_WIDTH))
            })
            .border_b_1()
            .border_color(color("controls.divider"))
            .when(c.section.uses_file_table(), |row| {
                row.child(self.resource_selection_checkbox(None, cx))
            })
            .children(c.shown_columns().enumerate().map(|(index, (_, column))| {
                let sort = c
                    .listing
                    .column_preferences
                    .resource_sort
                    .as_ref()
                    .filter(|sort| sort.column == column.key);
                let label = match sort {
                    Some(sort) if sort.descending => format!("{} ↓", column.label),
                    Some(_) => format!("{} ↑", column.label),
                    None => column.label.clone(),
                };
                let accessible_label = match sort {
                    Some(sort) if sort.descending => format!("{}, descending", column.label),
                    Some(_) => format!("{}, ascending", column.label),
                    None => column.label.clone(),
                };
                let key = column.key.clone();
                let id = column.control_id("installed-resource-sort");
                let control = if c.section.uses_file_table() {
                    div()
                        .id(id.clone())
                        .role(Role::Button)
                        .flex()
                        .items_center()
                        .h(px(28.))
                        .when(column.key == "Name", |header| header.pl_2())
                        .rounded_md()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(color("controls.secondary"))
                        .when(enabled, |header| {
                            header
                                .focusable()
                                .tab_stop(true)
                                .cursor_pointer()
                                .hover(|style| style.text_color(color("window.text")))
                                .focus_visible(|style| style.bg(color("controls.rowHover")))
                        })
                        .child(div().truncate().child(label))
                } else {
                    button(id.clone(), label, enabled)
                };
                resource_table_cell(column, c.section.uses_file_table())
                    .relative()
                    .when(index > 0, |cell| {
                        cell.child(
                            super::super::table::header_divider()
                                .absolute()
                                .left(px(if c.section.uses_file_table() {
                                    -10.
                                } else {
                                    -4.
                                }))
                                .top(px(8.)),
                        )
                    })
                    .child(
                        self.resource_control(control, id, enabled, cx, move |e, _, cx| {
                            e.sort_resources(key.clone(), cx)
                        })
                        .aria_label(accessible_label)
                        .w_full()
                        .justify_start(),
                    )
            }))
            .when(c.section.is_mod(), |row| {
                row.child(
                    div()
                        .w(mod_actions_width(c.section))
                        .flex_none()
                        .text_right()
                        .pr_2()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(color("controls.secondary"))
                        .child(translate("Actions")),
                )
            })
    }

    fn can_reorder_mods(&self, cx: &Context<Self>) -> bool {
        let c = &self.content;
        self.editable()
            && c.section.is_mod()
            && !c.loading
            && !c.saving
            && !c.resource_view_saving
            && (2..=8192).contains(&c.listing.items.len())
            && c.query.read(cx).value().trim().is_empty()
    }

    fn move_mod_row(&mut self, source: usize, target: usize, cx: &mut Context<Self>) {
        if !self.can_reorder_mods(cx) {
            return;
        }
        let mut order = self.content.visible(cx);
        let Some(source) = order.iter().position(|&index| index == source) else {
            return;
        };
        let Some(target) = order.iter().position(|&index| index == target) else {
            return;
        };
        let item = order.remove(source);
        order.insert(target, item);
        let ids: Vec<_> = order
            .into_iter()
            .map(|index| self.content.listing.items[index].id.clone())
            .collect();
        self.save_resource_sort(SortEdit::Manual(ids), false, cx);
    }

    fn join_server_row(&self, index: usize, cx: &mut Context<Self>) {
        if self.page == Page::Files(Servers)
            && self.editable()
            && !self.content.loading
            && !self.content.saving
            && let Some(address) = self
                .content
                .listing
                .items
                .get(index)
                .and_then(|item| item.address.as_ref())
                .filter(|address| !address.is_empty())
        {
            self.play(Some(QuickPlay::Server(address.clone())), cx);
        }
    }

    fn can_reorder_servers(&self) -> bool {
        self.page == Page::Files(Servers)
            && self.editable()
            && !self.content.loading
            && !self.content.saving
            && self.content.listing.items.len() > 1
    }

    fn move_server_row(&mut self, drag: &FileRowDrag, target: usize, cx: &mut Context<Self>) {
        if drag.editor != cx.entity_id()
            || drag.generation != self.content.generation
            || drag.index == target
            || !self.can_reorder_servers()
        {
            return;
        }
        let items = &self.content.listing.items;
        if let (Some(source), Some(target)) = (items.get(drag.index), items.get(target)) {
            self.change_servers(
                ServerEdit::Move {
                    id: source.id.clone(),
                    direction: ServerMove::To(target.id.clone()),
                },
                cx,
            );
        }
    }

    fn file_row_insertion(
        &self,
        row: Stateful<Div>,
        index: usize,
        position: usize,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let editor = cx.entity_id();
        let generation = self.content.generation;
        row.drag_over::<FileRowDrag>(move |style, drag, _, _| {
            if drag.editor == editor && drag.generation == generation && drag.index != index {
                insertion_line(style, drag.position, position)
            } else {
                style
            }
        })
    }

    fn draggable_file(
        &self,
        name: Div,
        index: usize,
        position: usize,
        section: Section,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let file = &self.content.listing.items[index];
        let icon = if section == Section::Servers {
            self.content.servers.icon(file)
        } else {
            file.resource_icon.clone()
        }
        .map_or(
            super::versions::RowDragIcon::Glyph(section.info().1),
            super::versions::RowDragIcon::Image,
        );
        let item = FileRowDrag {
            editor: cx.entity_id(),
            generation: self.content.generation,
            index,
            position,
            name: file.name.clone(),
        };
        name.id(("file-drag", index))
            .cursor(gpui::CursorStyle::OpenHand)
            .on_grab_drag(item, move |drag, grab, _, cx| {
                cx.new(|_| super::versions::RowDragPreview {
                    name: drag.name.clone(),
                    grab,
                    icon: Some(icon.clone()),
                })
            })
    }

    fn open_mod_row_menu(
        &mut self,
        index: usize,
        position: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let c = &self.content;
        if self.page != Page::Files(c.section)
            || (!c.section.uses_file_table() && !c.section.uses_local_table())
            || c.loading
            || c.saving
            || index >= c.listing.items.len()
        {
            return;
        }
        if !c.selected.contains(&index) {
            self.select_file(index, false, false, cx);
        }
        self.content.mod_row_menu = Some(ModRowMenu {
            index,
            position,
            generation: self.content.generation,
        });
        cx.notify();
    }

    pub(super) fn mod_row_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let c = &self.content;
        let menu = c.mod_row_menu.as_ref()?;
        if self.page != Page::Files(c.section) || menu.generation != c.generation {
            return None;
        }
        let item = c.listing.items.get(menu.index)?;
        let section = c.section;
        let id = item.id.clone();
        let can_change = self.editable() && !c.loading && !c.saving;
        let single_world = section == Worlds && c.current_world(&id, menu.generation);
        let generation = menu.generation;
        let position = menu.position;
        let single = c.selected.len() == 1 && c.selected.contains(&menu.index);
        let server_actions = [
            ("server-edit", "Edit", can_change && single),
            (
                "server-up",
                "Move Up",
                can_change && single && menu.index > 0,
            ),
            (
                "server-down",
                "Move Down",
                can_change && single && menu.index + 1 < c.listing.items.len(),
            ),
            ("remove", "Remove", can_change),
        ];
        let screenshot_actions = [
            ("screenshot-view", "View", single && item.path.is_some()),
            ("screenshot-rename", "Rename", can_change && single),
            (
                "screenshot-copy-image",
                "Copy Image",
                single && item.path.is_some(),
            ),
            ("screenshot-copy-files", "Copy File", true),
            (
                "open-folder",
                "Open in Folder",
                single && item.path.is_some(),
            ),
            ("remove", "Delete", can_change),
        ];
        let world_actions = [
            ("world-tools", "World Tools…", can_change && single_world),
            ("world-rename", "Rename", can_change && single_world),
            ("world-copy", "Copy", can_change && single_world),
            ("world-export", "Export ZIP", can_change && single_world),
            ("world-data-packs", "Data Packs", single_world),
            (
                "world-reveal",
                "Open in Folder",
                single_world && item.path.is_some(),
            ),
            (
                "world-reset-icon",
                "Reset Icon",
                can_change && single_world && item.icon_path.is_some(),
            ),
            (
                "world-copy-seed",
                "Copy Seed",
                single_world && item.seed.is_some(),
            ),
            ("remove", "Delete", can_change),
        ];
        let modrinth_url = item
            .resource_details
            .as_ref()
            .and_then(|details| details.homepage.as_deref())
            .and_then(|homepage| url::Url::parse(homepage).ok())
            .filter(|url| {
                url.scheme() == "https"
                    && matches!(url.host_str(), Some("modrinth.com" | "www.modrinth.com"))
                    && url
                        .path()
                        .strip_prefix(match section {
                            ShaderPacks => "/shader/",
                            TexturePacks => "/resourcepack/",
                            _ => "/mod/",
                        })
                        .is_some_and(|project| !project.is_empty())
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.port().is_none()
            });
        let mod_actions = [
            ("open-modrinth", "Open on Modrinth…", modrinth_url.is_some()),
            (
                "mod-verify-dependencies-open",
                "Verify Dependencies…",
                self.available,
            ),
            (
                "check-resource",
                "Check Version…",
                can_change && item.can_toggle,
            ),
            ("reset-metadata", "Reset Update Metadata", can_change),
        ];
        let pack_actions = [
            ("open-modrinth", "Open on Modrinth…", modrinth_url.is_some()),
            ("open-folder", "Open in Folder…", item.path.is_some()),
            (
                "check-resource",
                "Check Version…",
                can_change && item.can_toggle,
            ),
            ("reset-metadata", "Reset Update Metadata", can_change),
            ("remove", "Remove", can_change),
        ];
        let actions: &[_] = if section == Worlds {
            &world_actions
        } else if section == Servers {
            &server_actions
        } else if section == Screenshots {
            &screenshot_actions
        } else if section.uses_pack_rows() {
            &pack_actions
        } else {
            &mod_actions
        };
        let menu_id = if section.uses_local_table() || section.uses_pack_rows() {
            section.resource_accessibility_id("row-menu")
        } else {
            "mod-row-menu".into()
        };
        use super::super::view::context_menu;
        let popup = context_menu::surface(
            menu_id.clone(),
            menu_id,
            format!("Actions for {}", item.name),
            212.,
        )
        .on_mouse_down_out(cx.listener(|editor, _, _, cx| {
            editor.dismiss_mod_row_menu(cx);
        }))
        .children(
            actions
                .iter()
                .copied()
                .filter(|(action, _, _)| {
                    if section == ResourcePacks && *action == "open-modrinth" {
                        return false;
                    }
                    if section == DataPacks {
                        return *action != "open-modrinth"
                            && (*action != "check-resource" || c.world.is_none());
                    }
                    section.uses_local_table()
                        || section.uses_installed_download_toolbar()
                        || matches!(*action, "open-modrinth" | "reset-metadata")
                })
                .map(|(action, label, enabled)| {
                    let item_id = id.clone();
                    let homepage = modrinth_url.clone();
                    let path = item.path.clone();
                    let world = (section == Worlds).then(|| item.clone());
                    let control_id = if section.uses_pack_rows()
                        || (section.uses_local_table() && action == "remove")
                        || matches!(action, "open-modrinth" | "reset-metadata")
                    {
                        section.resource_accessibility_id(action)
                    } else {
                        action.into()
                    };
                    let control = context_menu::row(control_id.clone(), translate(label), enabled)
                        .child(translate(label));
                    self.resource_control(
                        control,
                        control_id,
                        enabled,
                        cx,
                        move |editor, window, cx| {
                            editor.dismiss_mod_row_menu(cx);
                            if let Some(world) = &world {
                                if editor.content.generation == generation
                                    && editor.page == Page::Files(Worlds)
                                {
                                    if action == "remove" {
                                        editor.trash_selected(window, cx);
                                    } else if editor.content.current_world(&world.id, generation) {
                                        editor
                                            .run_world_action(action, world, position, window, cx);
                                    }
                                }
                                return;
                            }
                            if matches!(section, Servers | Screenshots)
                                && (editor.content.generation != generation
                                    || editor.page != Page::Files(section))
                            {
                                return;
                            }
                            match action {
                                "server-edit" => editor.edit_file("edit", window, cx),
                                "server-up" | "server-down" => {
                                    let direction = if action == "server-up" {
                                        ServerMove::Up
                                    } else {
                                        ServerMove::Down
                                    };
                                    editor.change_servers(
                                        ServerEdit::Move {
                                            id: item_id.clone(),
                                            direction,
                                        },
                                        cx,
                                    );
                                }
                                "screenshot-view" => {
                                    if let Some(path) = &path {
                                        cx.open_with_system(path);
                                    }
                                }
                                "screenshot-rename" => editor.edit_file("rename", window, cx),
                                "screenshot-copy-image" => editor.copy_pictures(true, cx),
                                "screenshot-copy-files" => editor.copy_pictures(false, cx),
                                "open-modrinth" => {
                                    if let Some(url) = &homepage {
                                        cx.open_url(url.as_str());
                                    }
                                }
                                "open-folder" => {
                                    if let Some(path) = &path {
                                        cx.reveal_path(path);
                                    }
                                }
                                "remove" => editor.trash_selected(window, cx),
                                "mod-verify-dependencies-open" => {
                                    editor.begin_dependency_verification(cx)
                                }
                                "check-resource" if section.uses_pack_rows() => {
                                    editor.confirm_resource_version_lookup(
                                        section,
                                        item_id.clone(),
                                        window,
                                        cx,
                                    );
                                }
                                "check-resource" => {
                                    editor.check_download(section.key(), item_id.clone(), cx);
                                }
                                _ => editor.reset_update_metadata(window, cx),
                            }
                        },
                    )
                }),
        );
        Some(context_menu::at(menu.position, popup))
    }

    fn run_world_action(
        &mut self,
        action: &str,
        world: &Item,
        position: gpui::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            "world-tools" => self.choose_world_tool(world, position, window, cx),
            "world-rename" => self.edit_file("rename", window, cx),
            "world-copy" => self.edit_file("copy", window, cx),
            "world-export" => self.change_files(
                FileEdit::World(world.world_selection(), WorldAction::Export),
                cx,
            ),
            "world-data-packs" => {
                self.content.world = Some((
                    world.id.clone(),
                    world.name.clone(),
                    world.world_identity.clone().unwrap_or_default(),
                ));
                self.select(Page::Files(DataPacks), cx);
            }
            "world-reveal" => {
                if let Some(path) = &world.path {
                    cx.reveal_path(path);
                }
            }
            "world-copy-seed" => {
                if let Some(seed) = &world.seed {
                    cx.write_to_clipboard(ClipboardItem::new_string(seed.clone()));
                }
            }
            "world-reset-icon" => {
                let reply = window.prompt(
                    PromptLevel::Warning,
                    "Move the world icon to the Trash?",
                    Some("Minecraft will create a new icon when you play."),
                    &["Cancel", "Reset Icon"],
                    cx,
                );
                let selected_world = world.world_selection();
                let generation = self.content.generation;
                cx.spawn(async move |view, cx| {
                    if reply.await == Ok(1) {
                        let _ = view.update(cx, |editor, cx| {
                            if editor.content.generation == generation {
                                editor.change_files(
                                    FileEdit::World(selected_world, WorldAction::ResetIcon),
                                    cx,
                                );
                            }
                        });
                    }
                })
                .detach();
            }
            _ => {}
        }
    }

    pub(super) fn dismiss_mod_row_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let dismissed = self.content.mod_row_menu.take().is_some();
        if dismissed {
            cx.notify();
        }
        dismissed
    }

    fn open_mod_edit_prompt(
        &mut self,
        confirmation: ModEditConfirmation,
        cx: &mut Context<Self>,
    ) -> async_channel::Receiver<ModEditChoice> {
        let (response, receiver) = async_channel::bounded(1);
        self.content.mod_edit_prompt = Some(ModEditPrompt {
            confirmation,
            response,
        });
        cx.notify();
        receiver
    }

    pub(super) fn dismiss_mod_edit_prompt(&mut self) {
        self.content.mod_edit_prompt = None;
    }

    fn answer_mod_edit_prompt(
        &mut self,
        choice: ModEditChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(prompt) = self.content.mod_edit_prompt.take() {
            let _ = prompt.response.try_send(choice);
        }
        self.close_mod_popup(window, cx);
    }

    fn mod_edit_prompt_body(&self, prompt: &ModEditPrompt, cx: &Context<Self>) -> Div {
        let (details, related_action) = match &prompt.confirmation {
            ModEditConfirmation::Trash(_) => (None, None),
            ModEditConfirmation::Related {
                enable,
                names,
                remaining,
            } => (
                Some((names, *remaining)),
                Some(if *enable {
                    "Enable Required Mods"
                } else {
                    "Disable Dependent Mods"
                }),
            ),
        };
        let primary_label = related_action.unwrap_or("Remove");
        let primary_choice = if related_action.is_some() {
            ModEditChoice::ApplyRelated
        } else {
            ModEditChoice::Apply
        };
        let id = "mod-edit-confirm";
        div()
            .flex()
            .flex_col()
            .gap_3()
            .min_h_0()
            .when(matches!(prompt.confirmation, ModEditConfirmation::Related { enable: false, .. }), |body| {
                body.child(muted(translate(
                    "One or more mods are dependent on your selection. Are you sure you want to disable these mods?",
                )))
            })
            .when_some(details, |body, (names, remaining)| {
                body.child(
                    div()
                        .id("mod-edit-related-mods")
                        .accessibility_id("mod-edit-related-mods")
                        .role(Role::List)
                        .aria_label(translate("Related mods"))
                        .overflow_y_scroll()
                        .max_h(px(174.))
                        .text_color(color("window.mutedText"))
                        .children(names.iter().enumerate().map(|(index, name)| {
                            div()
                                .id(("mod-edit-related-item", index))
                                .accessibility_id(format!("mod-edit-related-item/{index}"))
                                .role(Role::ListItem)
                                .aria_label(name.clone())
                                .flex()
                                .gap_2()
                                .child(div().flex_none().child("•"))
                                .child(div().min_w_0().child(name.clone()))
                        }))
                        .when(remaining > 0, |list| {
                            list.child(div().pl_4().child(format!("…and {remaining} more")))
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .child(self.resource_button(
                        "mod-edit-cancel".into(),
                        "Cancel".into(),
                        true,
                        cx,
                        |editor, window, cx| editor.close_mod_popup(window, cx),
                    ))
                    .when(related_action.is_some(), |actions| {
                        actions.child(self.resource_button(
                            "mod-edit-only-selected".into(),
                            "Only Selected".into(),
                            true,
                            cx,
                            |editor, window, cx| {
                                editor.answer_mod_edit_prompt(ModEditChoice::Apply, window, cx)
                            },
                        ))
                    })
                    .child(self.resource_control(
                        primary(id, primary_label, true),
                        id.into(),
                        true,
                        cx,
                        move |editor, window, cx| {
                            editor.answer_mod_edit_prompt(primary_choice, window, cx)
                        },
                    )),
            )
    }

    pub(super) fn close_mod_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.applying_resource_updates()
            || self.download_review_busy()
            || !self.close_mod_version_popup()
        {
            return;
        }
        if matches!(self.page, Page::Files(section) if section.uses_installed_download_toolbar()) {
            self.close_updates(cx);
        }
        self.close_download_review();
        self.close_download_version_picker();
        self.content.dependency_verification = None;
        self.dismiss_mod_edit_prompt();
        if let Some(focus) = self.content.mod_popup_return_focus.take() {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    pub(super) fn mod_content_popup(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let checking_version = self.downloads.version_popup;
        let confirming_edit = self.content.mod_edit_prompt.is_some()
            && self.page == Page::Files(self.content.section);
        let reviewing_downloads = self.reviewing_selected_downloads();
        let choosing_download_version = self.download_version_picker_body(cx);
        let resource_updates =
            matches!(self.page, Page::Files(section) if section.uses_installed_download_toolbar())
                .then(|| self.updates_panel(cx))
                .flatten();
        let visible = choosing_download_version.is_some()
            || resource_updates.is_some()
            || reviewing_downloads
            || confirming_edit
            || (self.page == Page::MODS
                && (checking_version || self.content.dependency_verification.is_some()));
        if !visible {
            if let Some(focus) = self.content.mod_popup_return_focus.take() {
                window.focus(&focus, cx);
            }
            return None;
        }
        let focus = self.content.mod_popup_focus.clone();
        if self.content.mod_popup_return_focus.is_none() {
            self.content.mod_popup_return_focus =
                Some(window.focused(cx).unwrap_or_else(|| self.focus.clone()));
            window.focus(&focus, cx);
        }
        let (id, title, width, body) = if let Some(prompt) = &self.content.mod_edit_prompt {
            let title = match &prompt.confirmation {
                ModEditConfirmation::Trash(heading) => heading.as_str(),
                ModEditConfirmation::Related { enable: true, .. } => {
                    "Enable the required mods too?"
                }
                ModEditConfirmation::Related { enable: false, .. } => {
                    "Disabling these mods may break the game."
                }
            };
            (
                "mod-edit-confirmation",
                title,
                490.,
                self.mod_edit_prompt_body(prompt, cx),
            )
        } else if let Some(version_picker) = choosing_download_version {
            (
                "download-version-popup",
                "Choose Version",
                520.,
                version_picker,
            )
        } else if let Some(updates) = resource_updates {
            (
                match self.content.section {
                    TexturePacks => "texture-pack-updates-popup",
                    ShaderPacks => "shader-pack-updates-popup",
                    ResourcePacks => "resource-pack-updates-popup",
                    _ => "mod-updates-popup",
                },
                "Check for Updates",
                620.,
                updates,
            )
        } else if reviewing_downloads {
            (
                "download-review-popup",
                "Review Downloads",
                620.,
                self.selected_downloads_review_body(cx),
            )
        } else if checking_version {
            (
                "mod-check-version-popup",
                "Check Version",
                720.,
                self.mod_version_popup_body(cx),
            )
        } else {
            (
                "mod-verify-dependencies-popup",
                "Verify Dependencies",
                580.,
                div().flex().flex_col().flex_1().min_h_0().child(
                    self.dependency_verification_panel(
                        self.content.dependency_verification.as_ref()?,
                        cx,
                    ),
                ),
            )
        };
        let close = !self.mod_version_popup_busy();
        let dialog = div()
            .id(id)
            .accessibility_id(id)
            .role(Role::Dialog)
            .aria_label(translate(title))
            .a11y_synthetic_children(|tree| tree.parent_node().set_modal())
            .track_focus(&focus)
            .tab_group()
            .on_key_down(
                cx.listener(|editor, event: &gpui::KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "escape" => editor.close_mod_popup(window, cx),
                        "tab"
                            if !event.keystroke.modifiers.modified()
                                || event.keystroke.modifiers.shift =>
                        {
                            if event.keystroke.modifiers.shift {
                                window.focus_prev(cx);
                            } else {
                                window.focus_next(cx);
                            }
                            if !editor.content.mod_popup_focus.contains_focused(window, cx) {
                                window.focus(&editor.content.mod_popup_focus, cx);
                            }
                        }
                        _ => return,
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }),
            )
            .w(px(width))
            .max_w(gpui::relative(0.90))
            .when(!confirming_edit, |dialog| {
                dialog
                    .h(gpui::relative(if checking_version { 0.78 } else { 0.64 }))
                    .max_h(px(if checking_version {
                        680.
                    } else if reviewing_downloads {
                        400.
                    } else {
                        480.
                    }))
            })
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(px(12.))
            .border_1()
            .border_color(color("window.border"))
            .bg(color("window.surface"))
            .when(theme::shadows(), |dialog| dialog.shadow_lg())
            .child(super::section_title(title))
            .child(body)
            .when(checking_version, |dialog| {
                dialog.child(div().flex().justify_end().child(self.resource_button(
                    "mod-check-version-close".into(),
                    "Close".into(),
                    close,
                    cx,
                    |editor, window, cx| editor.close_mod_popup(window, cx),
                )))
            });
        Some(if confirming_edit {
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .child(dialog)
        } else {
            super::modal(dialog)
        })
    }

    fn confirm_resource_version_lookup(
        &mut self,
        section: Section,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.content.generation;
        let request = window.prompt(
            PromptLevel::Info,
            "Look up this file on Modrinth?",
            Some("Only the file’s SHA-512 hash is sent to identify the project."),
            &["Cancel", "Check Version"],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if request.await == Ok(1) {
                let _ = view.update(cx, |editor, cx| {
                    if editor.content.generation == generation
                        && editor.page == Page::Files(section)
                    {
                        editor.check_download(section.key(), id, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn view_screenshot(&self, index: usize, cx: &mut Context<Self>) {
        if self.page == Page::Files(Screenshots)
            && let Some(path) = self
                .content
                .listing
                .items
                .get(index)
                .and_then(|item| item.path.as_ref())
        {
            cx.open_with_system(path);
        }
    }

    fn screenshot_name(&self, item: &Item, cx: &Context<Self>) -> Div {
        let Some(draft) = self.content.draft.as_ref().filter(|draft| {
            draft.section == Screenshots && draft.id.as_deref() == Some(item.id.as_str())
        }) else {
            return div()
                .truncate()
                .child(screenshot_stem(&item.name).to_owned());
        };

        div()
            .w_full()
            .child(draft.name.clone())
            .on_key_down(
                cx.listener(|editor, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified()
                        || event.is_held
                        || editor.content.saving
                    {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            editor.content.draft = None;
                            editor.content.notice = None;
                            cx.notify();
                        }
                        "enter" => {
                            if let Some(draft) = &editor.content.draft {
                                let name = draft.name.read(cx).value().trim();
                                if !name.is_empty() {
                                    let extension = draft
                                        .id
                                        .as_deref()
                                        .and_then(|id| id.rsplit_once('.'))
                                        .map_or("png", |(_, extension)| extension);
                                    editor.change_files(
                                        FileEdit::RenameScreenshot {
                                            file: FileSelection {
                                                id: draft.id.clone().unwrap_or_default(),
                                                revision: draft.file_revision.clone(),
                                            },
                                            name: format!("{name}.{extension}"),
                                        },
                                        cx,
                                    );
                                }
                            }
                        }
                        _ => return,
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }),
            )
    }

    fn screenshot_layout_control(&self, cx: &Context<Self>) -> Stateful<Div> {
        use super::super::view::add::{dropdown_menu, menu_choice};

        let open = self.content.screenshot_layout_open;
        let selected_rows = self.content.screenshot_rows;
        let label = if selected_rows { "Rows" } else { "Grid" };
        let trigger = self
            .resource_control(
                button("screenshots-layout", label, true)
                    .gap_2()
                    .child(crate::icons::inherited_glyph("chevron-down").size(px(14.))),
                "screenshots-layout".into(),
                true,
                cx,
                |editor, _, cx| {
                    editor.content.screenshot_layout_open = !editor.content.screenshot_layout_open;
                    cx.notify();
                },
            )
            .aria_label(format!("Screenshot layout: {}", translate(label)))
            .aria_expanded(open);

        dropdown_menu(
            trigger,
            open.then(|| {
                div().flex().flex_col().gap_1().p_1().children(
                    [(false, "Grid"), (true, "Rows")].map(|(rows, label)| {
                        let id = format!("screenshots-layout/{}", label.to_lowercase());
                        self.resource_control(
                            menu_choice(id.clone(), translate(label), selected_rows == rows),
                            id,
                            true,
                            cx,
                            move |editor, _, cx| {
                                editor.content.screenshot_layout_open = false;
                                if editor.content.screenshot_rows != rows {
                                    editor.content.screenshot_rows = rows;
                                    editor.content.scroll = Default::default();
                                }
                                cx.notify();
                            },
                        )
                        .role(Role::RadioButton)
                    }),
                )
            }),
            112.,
            cx,
            |editor, cx| {
                editor.content.screenshot_layout_open = false;
                cx.notify();
            },
        )
        .id("screenshots-layout-menu")
        .flex_none()
        .on_key_down(
            cx.listener(|editor, event: &gpui::KeyDownEvent, window, cx| {
                if editor.content.screenshot_layout_open && event.keystroke.key == "escape" {
                    editor.content.screenshot_layout_open = false;
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            }),
        )
    }

    fn file_row(&self, index: usize, position: usize, cx: &Context<Self>) -> Stateful<Div> {
        let c = &self.content;
        let item = &c.listing.items[index];
        let selected = c.selected.contains(&index);
        let comfortable = (c.section.is_resource() || c.section.uses_local_table())
            && super::super::table::is_comfortable(cx);
        let resource_artwork_size = px(MOD_ARTWORK_SIZE + if comfortable { 8. } else { 0. });
        let subtitle = match c.section {
            Servers | Logs => item.detail.clone(),
            _ if c.section.is_mod() && item.detail.is_some() => item.detail.clone(),
            _ if item.kind == "directory" => Some("Folder".into()),
            _ => item.size.map(|bytes| {
                if bytes >= 1024 * 1024 {
                    format!("{:.1} MiB", bytes as f64 / (1024. * 1024.))
                } else {
                    format!("{} KiB", bytes.div_ceil(1024))
                }
            }),
        };
        let row = div()
            .id(("file-row", index))
            .w_full()
            .role(Role::Button)
            .aria_label(item.name.clone())
            .aria_selected(selected)
            .flex()
            .items_center()
            .h(if c.section.is_resource() || c.section.uses_local_table() {
                super::super::table::row_size(
                    cx,
                    if c.section == Screenshots { 62. } else { 54. },
                    if c.section == Screenshots {
                        48.
                    } else if c.section.uses_file_table() || c.section.uses_local_table() {
                        42.
                    } else {
                        38.
                    },
                )
            } else {
                px(54.)
            })
            .px_3()
            .when(comfortable, |row| row.text_base())
            .when(
                c.section.uses_file_table() || c.section.uses_local_table(),
                |row| row.px(px(super::super::table::CONTENT_INSET)),
            )
            .gap_3()
            .cursor_pointer()
            .when(selected, |row| row.bg(color("window.selection")))
            .when(
                !selected && (!c.section.is_resource() || c.section.uses_file_table()),
                |row| row.hover(|s| s.bg(color("controls.rowHover"))),
            )
            .on_click(cx.listener(move |e, event: &gpui::ClickEvent, _, cx| {
                let mods = event.modifiers();
                if e.content.section == Screenshots && e.content.draft.is_some() {
                    return;
                }
                if (e.content.section.uses_file_table() || e.content.section.uses_local_table())
                    && !cfg!(windows)
                    && mods.control
                    && !event.is_keyboard()
                {
                    e.open_mod_row_menu(index, event.position(), cx);
                } else if e.content.section == Servers
                    && event.click_count() == 2
                    && !mods.modified()
                {
                    e.join_server_row(index, cx);
                } else if e.content.section == Screenshots
                    && event.click_count() == 2
                    && !mods.modified()
                {
                    e.view_screenshot(index, cx);
                } else {
                    e.select_file(index, mods.shift, mods.secondary(cx), cx);
                }
            }))
            .when(matches!(c.section, Servers | Screenshots), |row| {
                row.on_key_down(cx.listener(
                    move |editor, event: &gpui::KeyDownEvent, window, cx| {
                        let key = &event.keystroke;
                        if editor.content.section == Screenshots && editor.content.draft.is_none() {
                            let modifiers = key.modifiers;
                            let action = match key.key.as_str() {
                                "c" if modifiers == gpui::Modifiers::secondary_key(cx) => {
                                    Some("copy")
                                }
                                "backspace" | "delete" if !modifiers.modified() => Some("trash"),
                                "f2" if !modifiers.modified() => Some("rename"),
                                _ => None,
                            };
                            if let Some(action) = action {
                                if !event.is_held {
                                    if !editor.content.selected.contains(&index) {
                                        editor.select_file(index, false, false, cx);
                                    }
                                    match action {
                                        "copy" => editor.copy_pictures(false, cx),
                                        "trash" => editor.trash_selected(window, cx),
                                        "rename" if editor.editable() && !editor.content.saving => {
                                            editor.edit_file("rename", window, cx);
                                        }
                                        _ => {}
                                    }
                                }
                                window.prevent_default();
                                cx.stop_propagation();
                                return;
                            }
                        }
                        if key.key == "enter" && !key.modifiers.modified() {
                            if !event.is_held {
                                if editor.content.section == Servers {
                                    editor.join_server_row(index, cx);
                                } else {
                                    editor.view_screenshot(index, cx);
                                }
                            }
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    },
                ))
            })
            .when(
                c.section.is_resource() || c.section.uses_local_table(),
                |row| {
                    let editor = cx.weak_entity();
                    let generation = c.generation;
                    row.accessibility_id(
                        c.section.resource_accessibility_id(&format!("row/{index}")),
                    )
                    .role(Role::ListBoxOption)
                    .focusable()
                    .tab_stop(true)
                    .on_a11y_action(
                        AccessibleAction::Click,
                        move |_, _, cx| {
                            let _ = editor.update(cx, |editor, cx| {
                                if editor.content.generation == generation
                                    && !editor.content.show_saving()
                                {
                                    editor.select_file(index, false, false, cx);
                                }
                            });
                        },
                    )
                },
            );
        let row = row.when(
            c.section.uses_file_table() || c.section.uses_local_table(),
            |row| {
                let anchor = std::rc::Rc::new(std::cell::Cell::new(gpui::Point::default()));
                let track = anchor.clone();
                let keyboard_anchor = anchor.clone();
                let editor = cx.weak_entity();
                row.relative()
                    .child(
                        gpui::canvas(
                            move |bounds, _, _| track.set(bounds.origin),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .on_aux_click(cx.listener(move |editor, event: &gpui::ClickEvent, _, cx| {
                        if event.is_right_click() {
                            cx.stop_propagation();
                            editor.open_mod_row_menu(index, event.position(), cx);
                        }
                    }))
                    .on_key_down(cx.listener(
                        move |editor, event: &gpui::KeyDownEvent, window, cx| {
                            let key = &event.keystroke;
                            if !event.is_held
                                && key.key == "f10"
                                && key.modifiers.shift
                                && !key.modifiers.platform
                                && !key.modifiers.alt
                                && !key.modifiers.control
                            {
                                editor.open_mod_row_menu(index, keyboard_anchor.get(), cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                        },
                    ))
                    .on_a11y_action(AccessibleAction::ShowContextMenu, move |_, _, cx| {
                        let _ = editor.update(cx, |editor, cx| {
                            editor.open_mod_row_menu(index, anchor.get(), cx)
                        });
                    })
            },
        );
        if c.section.is_resource() && !c.listing.column_preferences.resource_columns.is_empty() {
            let reorder = self.can_reorder_mods(cx);
            let row = row.when(reorder, |row| {
                self.file_row_insertion(row, index, position, cx)
                    .on_drop(cx.listener(move |editor, drag: &FileRowDrag, _, cx| {
                        if drag.editor == cx.entity_id()
                            && drag.generation == editor.content.generation
                            && drag.index != index
                        {
                            cx.stop_propagation();
                            editor.move_mod_row(drag.index, index, cx);
                        }
                    }))
                    .aria_keyshortcuts("Alt+ArrowUp Alt+ArrowDown")
                    .on_key_down(cx.listener(
                        move |editor, event: &gpui::KeyDownEvent, window, cx| {
                            let mods = event.keystroke.modifiers;
                            if !mods.alt || mods.platform || mods.control || mods.shift {
                                return;
                            }
                            let visible = editor.content.visible(cx);
                            let Some(position) = visible.iter().position(|&item| item == index)
                            else {
                                return;
                            };
                            let target = match event.keystroke.key.as_str() {
                                "up" => position.checked_sub(1),
                                "down" => Some(position + 1),
                                _ => None,
                            };
                            if let Some(target) = target.and_then(|position| visible.get(position))
                            {
                                editor.move_mod_row(index, *target, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                        },
                    ))
            });
            return row
                .gap_0()
                .when(c.section.uses_file_table(), |row| {
                    row.child(self.resource_selection_checkbox(Some(index), cx))
                })
                .children(c.shown_columns().map(|(column_index, column)| {
                    let value = item
                        .resource_cells
                        .get(column_index)
                        .filter(|value| !value.is_empty())
                        .map(String::as_str)
                        .unwrap_or("—");
                    let cell = resource_table_cell(column, c.section.uses_file_table());
                    if c.section.uses_pack_rows() && column.key == "Enable" {
                        return cell
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.resource_status_toggle(index, cx))
                            .child(self.resource_trash_button(index, cx));
                    }
                    let text = div().min_w_0().flex_1().truncate().child(value.to_owned());
                    let cell = if c.section.uses_file_table() && column.key == "Name" {
                        let image = if let Some(icon) = &item.resource_icon {
                            gpui::img(gpui::ImageSource::Image(icon.clone()))
                                .size(resource_artwork_size)
                                .rounded_md()
                                .object_fit(gpui::ObjectFit::Contain)
                                .into_any_element()
                        } else {
                            glyph(c.section.info().1, color("window.mutedText").into())
                                .size(px(if comfortable { 21. } else { 17. }))
                                .into_any_element()
                        };
                        cell.flex().items_center().gap(px(MOD_NAME_GAP)).child(
                            div()
                                .id(("resource-artwork", index))
                                .size(resource_artwork_size)
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(item.resource_icon.is_some(), |icon| {
                                    icon.accessibility_id(
                                        c.section
                                            .resource_accessibility_id(&format!("artwork/{index}")),
                                    )
                                    .role(Role::Image)
                                    .aria_label(translate(
                                        if c.section.is_mod() {
                                            "Mod artwork"
                                        } else {
                                            "Pack artwork"
                                        },
                                    ))
                                })
                                .child(image),
                        )
                    } else {
                        cell
                    };
                    if column.key == "Name" {
                        let name = cell.child(div().flex_1().min_w_0().child(text).when_some(
                            item.detail.clone(),
                            |cell, detail| {
                                cell.child(
                                    muted(detail).text_color(color("window.warning")).truncate(),
                                )
                            },
                        ));
                        return if reorder {
                            div()
                                .flex_1()
                                .min_w(column.width())
                                .child(self.draggable_file(name, index, position, c.section, cx))
                        } else {
                            name
                        };
                    }
                    let cell = cell.text_color(color("window.mutedText"));
                    if matches!(
                        column.key.as_str(),
                        "Pack Format"
                            | "Provider"
                            | "Side"
                            | "Loaders"
                            | "Release Type"
                            | "Size"
                            | "Version"
                    ) {
                        let key = column.key.to_ascii_lowercase().replace(' ', "-");
                        let label = if column.key == "Pack Format" {
                            "Pack format"
                        } else {
                            column.label.as_str()
                        };
                        let id: SharedString = c
                            .section
                            .resource_accessibility_id(&format!("{key}/{index}"))
                            .into();
                        return cell.child(
                            text.id(id.clone())
                                .accessibility_id(id)
                                .role(Role::Label)
                                .aria_label(format!("{label} {value}")),
                        );
                    }
                    cell.child(text)
                }))
                .when(c.section.is_mod(), |row| {
                    row.child(self.mod_row_actions(index, cx))
                });
        }
        if c.section == Screenshots && !c.screenshot_rows {
            return row
                .h(px(136.))
                .w_full()
                .min_w_0()
                .flex_col()
                .items_center()
                .gap_1()
                .p_2()
                .border_0()
                .rounded_md()
                .child(
                    div()
                        .w_full()
                        .h(px(98.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when_some(item.path.clone(), |image, path| {
                            image.child(
                                gpui::img(path)
                                    .size_full()
                                    .rounded_md()
                                    .object_fit(gpui::ObjectFit::Contain),
                            )
                        }),
                )
                .child(self.screenshot_name(item, cx).w_full().text_center());
        }
        if c.section.uses_local_table() {
            let section = c.section;
            let artwork_size = px(if comfortable { 40. } else { 32. });
            let [name, detail, status, actions] = local_file_cells(section);
            let fallback = || {
                glyph(section.info().1, color("window.mutedText").into())
                    .size(px(20.))
                    .into_any_element()
            };
            let artwork = match section {
                Screenshots => item.path.as_ref().map_or_else(fallback, |path| {
                    gpui::img(path.clone())
                        .w(px(68.))
                        .h(px(40.))
                        .rounded_md()
                        .object_fit(gpui::ObjectFit::Contain)
                        .into_any_element()
                }),
                Servers => c.servers.icon(item).map_or_else(fallback, |image| {
                    div()
                        .id(("server-icon", index))
                        .accessibility_id(format!("instance-server-icon/{index}"))
                        .role(Role::Image)
                        .aria_label(translate("Server icon"))
                        .child(
                            gpui::img(gpui::ImageSource::Image(image))
                                .size(artwork_size)
                                .rounded_md(),
                        )
                        .into_any_element()
                }),
                _ => div()
                    .id(("world-artwork", index))
                    .accessibility_id(format!("worlds-artwork/{index}"))
                    .role(Role::Image)
                    .aria_label(translate("World icon"))
                    .flex()
                    .items_center()
                    .child(item.icon_path.as_ref().map_or_else(fallback, |path| {
                        gpui::img(path.clone())
                            .size(artwork_size)
                            .rounded_md()
                            .object_fit(gpui::ObjectFit::Contain)
                            .into_any_element()
                    }))
                    .into_any_element(),
            };
            let detail = detail.truncate().child(if section == Screenshots {
                subtitle.unwrap_or_else(|| "—".into())
            } else {
                item.detail.clone().unwrap_or_else(|| "—".into())
            });
            let status = match section {
                Servers => status.child(c.servers.player_count(item, index)),
                _ => status.truncate().child(
                    (if section == Screenshots {
                        item.modified.and_then(|time| u64::try_from(time).ok())
                    } else {
                        item.last_played
                    })
                    .and_then(last_launch_label)
                    .unwrap_or_else(|| "—".into()),
                ),
            };
            let target = match section {
                Servers => item
                    .address
                    .as_ref()
                    .filter(|address| !address.is_empty())
                    .map(|address| QuickPlay::Server(address.clone())),
                Screenshots => None,
                _ => item
                    .world_identity
                    .as_ref()
                    .map(|identity| QuickPlay::SelectedWorld {
                        name: item.id.clone(),
                        identity: identity.clone(),
                    }),
            };
            let path = item.path.clone();
            let generation = c.generation;
            let can_change = self.editable() && !c.loading && !c.saving;
            let can_open = if section == Screenshots {
                path.is_some()
            } else {
                can_change && target.is_some()
            };
            let label = if section == Screenshots {
                "View"
            } else {
                "Join"
            };
            let join_id =
                section.resource_accessibility_id(&format!("{}/{index}", label.to_lowercase()));
            let join = self
                .resource_control(
                    primary(join_id.clone(), label, can_open),
                    join_id,
                    can_open,
                    cx,
                    move |editor, _, cx| {
                        if editor.page == Page::Files(section)
                            && editor.content.generation == generation
                        {
                            if let Some(target) = &target {
                                editor.play(Some(target.clone()), cx);
                            } else if let Some(path) = &path {
                                cx.open_with_system(path);
                            }
                        }
                    },
                )
                .aria_label(format!("{label} {}", item.name));
            let delete_id = section.resource_accessibility_id(&format!("delete/{index}"));
            let item_id = item.id.clone();
            let delete_label = if section == Servers {
                "Remove"
            } else {
                "Delete"
            };
            let delete = self.resource_control(
                super::super::account_window::hint_below(
                    resource_row_icon_button(
                        &delete_id,
                        format!("{delete_label} {}", item.name),
                        "delete",
                        can_change,
                    ),
                    translate(delete_label),
                ),
                delete_id,
                can_change,
                cx,
                move |editor, window, cx| {
                    if editor.page == Page::Files(section)
                        && editor.content.generation == generation
                        && editor.editable()
                        && !editor.content.loading
                        && !editor.content.saving
                    {
                        editor.trash_items(vec![item_id.clone()], window, cx);
                    }
                },
            );
            let name = name
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .w(px(if section == Screenshots { 68. } else { 42. }))
                        .flex_none()
                        .flex()
                        .items_center()
                        .child(artwork),
                )
                .child(if section == Screenshots {
                    self.screenshot_name(item, cx).flex_1().min_w_0()
                } else {
                    div().min_w_0().truncate().child(item.name.clone())
                });
            let reorder = section == Servers && self.can_reorder_servers();
            let secondary = super::super::table::row_text(selected, "window.mutedText");
            return row
                .when(selected, |row| row.text_color(color("window.accentText")))
                .when(reorder, |row| {
                    self.file_row_insertion(row, index, position, cx)
                        .on_drop(cx.listener(move |editor, drag: &FileRowDrag, _, cx| {
                            cx.stop_propagation();
                            editor.move_server_row(drag, index, cx);
                        }))
                })
                .child(if reorder {
                    self.draggable_file(name, index, position, section, cx)
                        .into_any_element()
                } else {
                    name.into_any_element()
                })
                .child(detail.text_color(secondary))
                .child(status.text_color(secondary))
                .child(
                    actions
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(join)
                        .child(delete),
                );
        }
        let row = row.child(
            glyph(
                if item.kind == "directory" {
                    "folder"
                } else {
                    c.section.info().1
                },
                color(if selected {
                    "window.accent"
                } else {
                    "window.mutedText"
                })
                .into(),
            )
            .size(px(17.)),
        );
        row.child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .when(!item.enabled, |r| r.text_color(color("window.mutedText")))
                        .child(item.name.clone()),
                )
                .when_some(subtitle, |d, v| {
                    d.child(
                        muted(v)
                            .truncate()
                            .when(c.section.is_mod() && item.detail.is_some(), |row| {
                                row.text_color(color("window.warning"))
                            }),
                    )
                }),
        )
        .when(item.can_toggle, |d| {
            d.child(
                muted(if item.enabled { "Enabled" } else { "Disabled" })
                    .when(item.enabled, |r| r.text_color(color("window.success"))),
            )
        })
    }

    fn resource_homepages(&self) -> BTreeSet<url::Url> {
        self.content
            .selection()
            .filter_map(|item| item.resource_details.as_ref()?.homepage.as_deref())
            .filter_map(|raw| url::Url::parse(raw).ok())
            .filter(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.host().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
            })
            .collect()
    }

    fn installed_resource_details(&self) -> Option<Stateful<Div>> {
        let c = &self.content;
        if !c.section.is_resource()
            || (c.section.uses_file_table() && c.section != DataPacks)
            || c.loading
            || c.saving
            || c.selected.len() != 1
        {
            return None;
        }
        let item = c.selection().next()?;
        let details = item.resource_details.as_ref()?;
        let version = details
            .version
            .as_ref()
            .map(|value| format!("Version {value}"));
        let authors = details.authors.as_ref().map(|value| format!("By {value}"));
        let license = details
            .license
            .as_ref()
            .map(|value| format!("License {value}"));
        let pack_format = details
            .pack_format
            .map(|value| format!("Pack format {value}"));
        let fields = [
            ("version", version),
            ("authors", authors),
            ("license", license),
            ("provider", details.provider.clone()),
            ("pack-format", pack_format),
            ("filename", Some(item.id.clone())),
        ];
        let heading = div()
            .id("installed-resource-details-name")
            .accessibility_id("installed-resource-details-name")
            .role(Role::Heading)
            .aria_label(item.name.clone())
            .font_weight(FontWeight::SEMIBOLD)
            .child(item.name.clone());
        Some(
            div()
                .id("installed-resource-details")
                .accessibility_id("installed-resource-details")
                .role(Role::Group)
                .aria_label("Resource details")
                .flex()
                .flex_col()
                .max_h(px(160.))
                .overflow_y_scroll()
                .gap_1()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(color("controls.card"))
                .child(heading)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x_3()
                        .children(fields.into_iter().filter_map(|(key, value)| {
                            value.map(|value| {
                                let id = format!("installed-resource-details-{key}");
                                muted(value.clone())
                                    .id(id.clone())
                                    .accessibility_id(id)
                                    .role(Role::Label)
                                    .aria_label(value)
                            })
                        })),
                )
                .when_some(details.description.clone(), |panel, description| {
                    panel.child(
                        div()
                            .id("installed-resource-details-description")
                            .accessibility_id("installed-resource-details-description")
                            .role(Role::Label)
                            .aria_label(description.clone())
                            .child(description),
                    )
                }),
        )
    }

    fn copy_pictures(&mut self, image: bool, cx: &mut Context<Self>) {
        let paths = self
            .content
            .selection()
            .filter_map(|item| item.path.clone())
            .collect::<Vec<_>>();
        self.content.notice = (!platform::copy_screenshots(&paths, image, cx))
            .then(|| "Couldn’t copy the selected screenshots.".to_string());
        cx.notify();
    }

    fn content_actions(&self, section: Section, visible_count: usize, cx: &Context<Self>) -> Div {
        let c = &self.content;
        let can_change = self.editable() && !c.loading && !c.saving;
        let ids = c
            .selection()
            .map(|item| item.id.clone())
            .collect::<Vec<_>>();
        let mut row = div().flex().flex_none().flex_wrap().gap_2().items_center();
        let resource = section.is_resource();
        if resource && !section.uses_file_table() && !c.loading && !c.saving {
            row = row.child(resource_count_status(c.resource_count(visible_count, cx)));
        }
        if resource && (!section.uses_file_table() || (section == ShaderPacks && ids.len() > 1)) {
            let enabled = !c.loading && !c.saving && !self.resource_homepages().is_empty();
            row = row.child(self.resource_button(
                "installed-resource-open-homepages".into(),
                "Open Homepages".into(),
                enabled,
                cx,
                |editor, _, cx| {
                    if !editor.content.loading && !editor.content.saving {
                        for url in editor.resource_homepages() {
                            cx.open_url(url.as_str());
                        }
                    }
                },
            ));
        }
        if ids.is_empty() {
            let hint = if cfg!(windows) {
                "Use Ctrl or Shift to select multiple items"
            } else {
                "Use ⌘ or ⇧ to select multiple items"
            };
            if resource {
                return row.when(
                    !section.uses_file_table() && visible_count > 1 && !c.loading && !c.saving,
                    |row| row.child(muted(hint)),
                );
            }
            return row.child(muted(if c.listing.items.is_empty() {
                String::new()
            } else if c.listing.items.len() == 1 {
                "1 item".into()
            } else {
                format!("{} items  ·  {hint}", c.listing.items.len())
            }));
        }
        if ids.len() == 1
            && let Some(item) = c.selection().next()
        {
            if !section.uses_file_table()
                && let Some(path) = item.path.clone()
            {
                row = row.child(
                    button("reveal-item", "Reveal", true)
                        .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&path))),
                );
            }
        } else if !resource {
            row = row.child(muted(format!("{} selected", ids.len())));
        }
        if resource && can_change && !section.uses_file_table() {
            let editor = cx.weak_entity();
            row = row.child(
                button("reset-update-metadata", "Reset Update Metadata", true)
                    .accessibility_id(section.resource_accessibility_id("reset-metadata"))
                    .on_click(cx.listener(|editor, _, window, cx| {
                        editor.reset_update_metadata(window, cx);
                    }))
                    .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                        let _ = editor.update(cx, |editor, cx| {
                            editor.reset_update_metadata(window, cx);
                        });
                    }),
            );
        }
        if !section.is_mod()
            && (!section.uses_pack_rows() || ids.len() > 1)
            && c.selection().all(|item| item.can_toggle)
        {
            for (enabled, label) in [(true, "Enable"), (false, "Disable")] {
                let changed = c
                    .selection()
                    .filter(|item| item.enabled != enabled)
                    .map(|item| item.id.clone())
                    .collect::<Vec<_>>();
                let id = section.resource_accessibility_id(if enabled {
                    "enable-selected"
                } else {
                    "disable-selected"
                });
                let show_enabled = if section.uses_pack_table() {
                    self.editable() && !c.loading && !c.show_saving()
                } else {
                    can_change
                } && !changed.is_empty();
                row = row.child(self.resource_control(
                    button(id.clone(), label, show_enabled),
                    id,
                    can_change && !changed.is_empty(),
                    cx,
                    move |editor, window, cx| {
                        editor.change_resources(
                            changed.clone(),
                            ResourceAction::Enable(enabled),
                            window,
                            cx,
                        );
                    },
                ));
            }
        }
        row.when(!section.uses_file_table(), |row| {
            row.child(
                button(
                    "remove-files",
                    if section == Servers {
                        "Remove"
                    } else {
                        "Move to Trash"
                    },
                    can_change,
                )
                .text_color(color("window.danger"))
                .on_click(cx.listener(|e, _, w, cx| e.trash_selected(w, cx))),
            )
        })
    }

    fn installed_file_actions(&self, section: Section, change: bool, cx: &Context<Self>) -> Div {
        let directory = &self.content.listing.directory;
        let config = self.content.listing.config_directory.as_deref();
        let is_pack = section.uses_pack_rows();
        let can_browse = section.uses_installed_download_toolbar() || section == DataPacks;
        let world = if section == DataPacks {
            self.content.world.clone()
        } else {
            None
        };
        let download_label = match section {
            ResourcePacks => "Download resource packs",
            TexturePacks => "Download texture packs",
            ShaderPacks => "Download shader packs",
            DataPacks => "Download data packs",
            _ => "Download mods",
        };
        let folders = [
            (
                if is_pack || section.uses_local_table() {
                    section.info().1
                } else {
                    "mods"
                },
                match section {
                    CoreMods => "Core Mods folder",
                    NilMods => "Nil Mods folder",
                    ResourcePacks => "Resource packs folder",
                    TexturePacks => "Texture packs folder",
                    ShaderPacks => "Shader packs folder",
                    DataPacks => "Data packs folder",
                    Worlds => "Worlds folder",
                    Screenshots => "Screenshots folder",
                    _ => "Mods folder",
                },
                Some(directory.as_path()),
                match section {
                    Worlds => "saves",
                    _ => section.key(),
                },
            ),
            ("config", "Config folder", config, "config"),
        ];
        let download_id = "instance-content-browse-downloads";
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .child(super::section_title("Files"))
            .child(
                shell::preferences_card()
                    .when(can_browse, |card| {
                        card.child(super::downloads::download_control(
                            shell::card_row(false)
                                .id("browse-downloads")
                                .role(Role::Button)
                                .aria_label(translate(download_label))
                                .mx(gpui::rems(-0.75))
                                .px_3()
                                .when(change, |row| {
                                    row.focusable()
                                        .tab_stop(true)
                                        .cursor_pointer()
                                        .active(|style| style.opacity(0.55))
                                        .focus_visible(|style| style.underline())
                                })
                                .child(
                                    shell::setting_row().child(translate(download_label)).child(
                                        crate::icons::inherited_glyph("chevron-right")
                                            .size(px(16.)),
                                    ),
                                ),
                            download_id,
                            change,
                            cx,
                            move |editor, _, cx| {
                                editor.browse_downloads(section.key(), world.clone(), cx)
                            },
                        ))
                    })
                    .when(section.uses_installed_download_toolbar(), |card| {
                        card.child(
                            shell::card_row(true).child(
                                shell::setting_row()
                                    .child(translate("Update channel"))
                                    .child(self.update_channel_dropdown(cx)),
                            ),
                        )
                    })
                    .children(
                        folders
                            .into_iter()
                            .take(if is_pack || section.uses_local_table() {
                                1
                            } else {
                                2
                            })
                            .enumerate()
                            .map(|(index, (key, label, path, fallback))| {
                                let path = path.filter(|path| !path.as_os_str().is_empty());
                                let display = path.map_or_else(
                                    || fallback.to_owned(),
                                    |path| {
                                        std::env::home_dir()
                                            .and_then(|home| path.strip_prefix(home).ok())
                                            .map_or_else(
                                                || path.to_string_lossy().into_owned(),
                                                |relative| format!("~/{}", relative.display()),
                                            )
                                    },
                                );
                                let name = path
                                    .and_then(|path| path.file_name())
                                    .and_then(|name| name.to_str())
                                    .unwrap_or(fallback);
                                let path = path.map(std::path::Path::to_path_buf);
                                let enabled = path.is_some() && self.available;
                                shell::card_row(index > 0 || can_browse).child(
                                    shell::setting_row()
                                        .child(div().min_w_0().child(translate(label)))
                                        .child(
                                            div()
                                                .w(gpui::relative(0.70))
                                                .min_w_0()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(shell::folder_path(
                                                    format!("instance-{key}-path"),
                                                    &display,
                                                    name,
                                                ))
                                                .child(
                                                    self.resource_button(
                                                        format!("instance-{key}-open-folder"),
                                                        "Open Folder".into(),
                                                        enabled,
                                                        cx,
                                                        move |editor, _, cx| {
                                                            if let Some(path) = path
                                                                .as_ref()
                                                                .filter(|path| path.is_dir())
                                                            {
                                                                cx.open_with_system(path);
                                                            } else {
                                                                editor.content.notice = Some(
                                                                "This folder does not exist yet."
                                                                    .into(),
                                                            );
                                                                cx.notify();
                                                            }
                                                        },
                                                    )
                                                    .aria_description(translate(label))
                                                    .w(px(96.)),
                                                ),
                                        ),
                                )
                            }),
                    )
                    .when(section == Screenshots, |card| {
                        card.child(
                            shell::card_row(true).child(
                                shell::setting_row()
                                    .child(translate("Share screenshots"))
                                    .child(self.upload_button(Screenshots, cx)),
                            ),
                        )
                    })
                    .when(section.is_mod(), |card| {
                        card.child(
                            shell::card_row(true).child(
                                shell::setting_row()
                                    .child(translate("Export mod metadata"))
                                    .child(
                                        self.resource_button(
                                            "mod-metadata-export-open".into(),
                                            "Export".into(),
                                            self.available
                                                && !self.content.loading
                                                && !self.content.show_saving()
                                                && !self.content.listing.items.is_empty(),
                                            cx,
                                            |editor, _, cx| editor.begin_mod_export(cx),
                                        )
                                        .w(px(96.)),
                                    ),
                            ),
                        )
                    }),
            )
    }

    fn resource_update_button(&self, change: bool, cx: &Context<Self>) -> Stateful<Div> {
        let c = &self.content;
        let enabled = change
            && self.can_start_resource_update()
            && if c.selected.is_empty() {
                c.listing.items.iter().any(|item| item.can_toggle)
            } else {
                c.selection().any(|item| item.can_toggle)
            };
        let label = if c.section.uses_installed_download_toolbar() {
            "Check for Updates"
        } else if c.selected.is_empty() {
            "Check All Updates…"
        } else {
            "Check Selected Updates…"
        };
        super::downloads::download_control(
            button("resource-update-open", label, enabled),
            "resource-update-open",
            enabled,
            cx,
            |editor, _, cx| editor.open_update_options(cx),
        )
    }

    pub(super) fn content_panel(&self, section: Section, width: f32, cx: &Context<Self>) -> Div {
        let c = &self.content;
        let screenshot_grid = section == Screenshots && !c.screenshot_rows;
        let change = self.editable() && !c.loading && !c.show_saving();
        let mut panel = div()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .flex_1()
            .gap_3()
            .px_5()
            .pt_2()
            .pb_4();
        panel = panel.children(self.upload_panel(section));
        if !section.uses_installed_download_toolbar()
            && let Some(updates) = self.updates_panel(cx)
        {
            return panel.child(updates);
        }
        if let Some(d) = &c.draft
            && d.section == section
            && !d.is_popup()
            && section != Screenshots
        {
            return panel.child(self.file_form(d, cx));
        }
        if section == Logs {
            return panel.child(self.archived_logs_table(cx));
        }
        if section.is_mod() && (c.mod_folders.coremods || c.mod_folders.nilmods) {
            panel = panel.child(
                div().flex().items_center().gap_1().children(
                    [Mods, CoreMods, NilMods]
                        .into_iter()
                        .filter(|&tab| c.mod_folders.shows(tab))
                        .map(|tab| {
                            let title = tab.info().0;
                            let editor = cx.weak_entity();
                            let id = tab.resource_accessibility_id("tab");
                            button(id.clone(), title, true)
                                .accessibility_id(id)
                                .aria_selected(section == tab)
                                .when(section == tab, |b| {
                                    b.aria_label(format!(
                                        "{}, {}",
                                        translate(title),
                                        translate("selected")
                                    ))
                                })
                                .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                                    let _ =
                                        editor.update(cx, |e, cx| e.select(Page::Files(tab), cx));
                                })
                                .when(section == tab, |b| {
                                    b.bg(color("window.selection"))
                                        .border_color(color("window.accent"))
                                })
                                .on_click(
                                    cx.listener(move |e, _, _, cx| e.select(Page::Files(tab), cx)),
                                )
                        }),
                ),
            );
        }
        if section.uses_file_table() || matches!(section, Worlds | Screenshots) {
            panel = panel.child(self.installed_file_actions(section, change, cx));
        }
        let world_name = if section == DataPacks {
            c.world.as_ref().map(|(_, name, _)| name.as_str())
        } else {
            None
        };
        if section == DataPacks && world_name.is_none() {
            panel = panel.child(muted(
                "Global packs · To edit one world’s packs, select it in Worlds and choose Data Packs.",
            ));
        }
        let mut column_control = section.is_resource().then(|| {
            let enabled = !c.listing.column_preferences.resource_columns.is_empty()
                && !c.loading
                && !c.show_saving();
            let id = "installed-resource-columns";
            let trigger = if section.uses_file_table() {
                button(id, "", enabled)
                    .w(px(29.))
                    .px_0()
                    .child(crate::icons::inherited_glyph("settings").size(px(15.)))
            } else {
                button(id, "Columns", enabled)
            };
            let trigger = self
                .resource_control(trigger, id.into(), enabled, cx, |editor, _, cx| {
                    editor.content.resource_columns_open = !editor.content.resource_columns_open;
                    cx.notify();
                })
                .aria_label(translate("Columns"))
                .aria_expanded(c.resource_columns_open);
            if section.uses_file_table() {
                super::super::view::add::dropdown_menu(
                    trigger,
                    c.resource_columns_open
                        .then(|| div().child(self.resource_column_picker(cx))),
                    212.,
                    cx,
                    |editor, cx| {
                        editor.content.resource_columns_open = false;
                        cx.notify();
                    },
                )
                .id("installed-resource-columns-popup")
                .on_key_down(
                    cx.listener(|editor, event: &gpui::KeyDownEvent, window, cx| {
                        if editor.content.resource_columns_open && event.keystroke.key == "escape" {
                            editor.content.resource_columns_open = false;
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }),
                )
                .into_any_element()
            } else {
                trigger.into_any_element()
            }
        });
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(
                if section.uses_installed_download_toolbar() || section == DataPacks {
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_1()
                        .min_w(px(120.))
                        .child(shell::search_field(c.query.clone()).flex_1().min_w_0())
                        .child(self.resource_update_button(change, cx))
                } else {
                    shell::search_field(c.query.clone()).flex_1().min_w_0()
                },
            )
            .when(matches!(section, Worlds | Servers), |r| {
                let enabled = self.can_refresh_content(section);
                let editor = cx.weak_entity();
                let (id, accessibility_id) = if section == Worlds {
                    ("worlds-refresh", "instance-worlds-refresh")
                } else {
                    ("servers-refresh", "instance-servers-refresh")
                };
                r.child(
                    button(id, "Refresh", enabled)
                        .accessibility_id(accessibility_id)
                        .when(!enabled, disabled_control)
                        .when(enabled, |b| {
                            b.on_click(
                                cx.listener(move |e, _, _, cx| e.refresh_content(section, cx)),
                            )
                            .on_key_down(cx.listener(
                                move |e, event: &gpui::KeyDownEvent, window, cx| {
                                    if matches!(event.keystroke.key.as_str(), "space" | "enter")
                                        && !event.keystroke.modifiers.modified()
                                    {
                                        if !event.is_held {
                                            e.refresh_content(section, cx);
                                        }
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                },
                            ))
                            .on_a11y_action(
                                gpui::AccessibleAction::Click,
                                move |_, _, cx| {
                                    let _ = editor.update(cx, |editor, cx| {
                                        editor.refresh_content(section, cx);
                                    });
                                },
                            )
                        }),
                )
            })
            .when(
                !section.uses_local_table() && !section.uses_file_table(),
                |r| {
                    r.child(
                        button(
                            "open-dir",
                            "Folder",
                            !c.listing.directory.as_os_str().is_empty(),
                        )
                        .on_click(cx.listener(|e, _, _, cx| {
                            let path = &e.content.listing.directory;
                            if path.is_dir() {
                                cx.open_with_system(path);
                            } else if !path.as_os_str().is_empty() {
                                e.content.notice =
                                    Some("Add an item to create this folder.".into());
                                cx.notify();
                            }
                        })),
                    )
                },
            )
            .when(section != Logs, |r| {
                let id = match section {
                    Worlds => "instance-worlds-import",
                    Servers => "instance-servers-add",
                    Screenshots => "instance-screenshots-add",
                    _ => "installed-resource-add",
                };
                r.child(
                    self.resource_button(
                        id.into(),
                        translate(match section {
                            Worlds => "Import…",
                            Servers => "Add Server",
                            _ => "Add Local…",
                        })
                        .to_string(),
                        change,
                        cx,
                        move |editor, window, cx| {
                            if section == Servers {
                                editor.edit_file("add", window, cx);
                            } else {
                                editor.add_files(window, cx);
                            }
                        },
                    ),
                )
            })
            .when(section == Screenshots, |r| {
                r.child(self.screenshot_layout_control(cx)).child(
                    super::super::table::padding_button_enabled(
                        "instance-screenshots",
                        !screenshot_grid,
                        cx,
                    ),
                )
            })
            .when(
                matches!(section, Worlds | Servers) || section.is_resource(),
                |r| {
                    let id = match section {
                        Worlds => "instance-worlds",
                        Servers => "instance-servers",
                        _ => "instance-resources",
                    };
                    r.child(super::super::table::padding_button(id, cx))
                },
            )
            .when(!section.uses_file_table(), |r| {
                r.children(column_control.take())
            })
            .when(
                !c.listing.items.is_empty() && section.is_resource() && !section.uses_file_table(),
                |r| {
                    r.child(self.resource_button(
                        "copy-items".into(),
                        "Copy List".into(),
                        true,
                        cx,
                        |editor, _, cx| {
                            let names = editor
                                .content
                                .listing
                                .items
                                .iter()
                                .map(|item| {
                                    format!(
                                        "{}{}",
                                        item.name,
                                        if item.enabled { "" } else { " (disabled)" }
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join("\n");
                            cx.write_to_clipboard(ClipboardItem::new_string(names));
                        },
                    ))
                },
            )
            .when(section == Logs && !c.listing.items.is_empty(), |r| {
                r.child(
                    button("all-log-files", "Select All", true).on_click(cx.listener(
                        |e, _, _, cx| {
                            e.content.selected = e.content.visible(cx).into_iter().collect();
                            cx.notify();
                        },
                    )),
                )
            })
            .when(section.uses_file_table(), |r| {
                r.children(column_control.take())
            });
        let visible = c.visible(cx);
        let visible_count = visible.len();
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .when(
                !section.uses_file_table() && !section.uses_local_table(),
                |body| {
                    body.border_1()
                        .border_color(color("controls.divider"))
                        .rounded(px(9.))
                        .bg(color("controls.card"))
                },
            )
            .overflow_hidden()
            .when(
                (section.is_resource() || section == Screenshots) && change,
                |body| {
                    body.drag_over(|style, _: &gpui::ExternalPaths, _, _| {
                        style
                            .bg(color("controls.rowHover"))
                            .border_color(color("window.accent"))
                    })
                    .on_drop(cx.listener(
                        move |e, paths: &gpui::ExternalPaths, _, cx| {
                            if e.content.section == section && !paths.paths().is_empty() {
                                e.change_files(FileEdit::Add(paths.paths().to_vec()), cx);
                            }
                        },
                    ))
                },
            );
        let screenshot_upload_busy = matches!(
            &c.upload,
            Upload::Preparing(Screenshots)
                | Upload::Confirm {
                    section: Screenshots,
                    ..
                }
                | Upload::Publishing(Screenshots)
        );
        let show_saving = c.show_saving() && !(section == Screenshots && screenshot_upload_busy);
        let replacing_rows = c.loading || show_saving;
        let body = if c.loading && !show_saving {
            let id = match section {
                Worlds => "instance-worlds-status",
                Mods | CoreMods | NilMods => "installed-mods-loading",
                ResourcePacks | TexturePacks | ShaderPacks | DataPacks => "resource-count",
                Screenshots => "instance-screenshots-loading",
                Servers => "instance-servers-loading",
                Logs => "archived-logs-status",
            };
            body.child(crate::workspace::view::loading::centered_loading(
                id,
                format!("Loading {}…", section.info().0.to_lowercase()).into(),
                cx,
            ))
        } else if visible.is_empty() || replacing_rows {
            let text = if show_saving {
                "Saving changes…".into()
            } else if !c.listing.items.is_empty() {
                "No matching items".into()
            } else if (section.is_resource() || section == Screenshots) && change {
                "Drop local files here or choose Add Local…".into()
            } else {
                format!("No {}", section.info().0.to_lowercase())
            };
            let body = body
                .items_center()
                .justify_center()
                .gap_3()
                .child(glyph(section.info().1, color("window.mutedText").into()).size(px(29.)));
            if section.is_mod() {
                body
            } else if section.is_resource() && replacing_rows {
                body.child(resource_count_status(text))
            } else if section == Worlds || section.uses_pack_rows() {
                let status_id = if section == Worlds {
                    "instance-worlds-status"
                } else {
                    "installed-resource-empty"
                };
                body.child(
                    muted(text.clone())
                        .id("instance-content-status")
                        .accessibility_id(status_id)
                        .role(Role::Status)
                        .aria_label(text),
                )
            } else {
                body.child(muted(text))
            }
        } else {
            let rows = if screenshot_grid {
                let columns = ((width / 158.).floor() as usize).max(1);
                uniform_list(
                    "screenshot-grid",
                    visible_count.div_ceil(columns),
                    cx.processor(move |editor, range: Range<usize>, _, cx| {
                        range
                            .map(|row| {
                                div()
                                    .id(("screenshot-grid-row", row))
                                    .w_full()
                                    .px(px(super::super::table::CONTENT_INSET))
                                    .py_1()
                                    .flex()
                                    .gap_2()
                                    .children((0..columns).map(|column| {
                                        let tile = visible
                                            .get(row * columns + column)
                                            .filter(|&&index| {
                                                index < editor.content.listing.items.len()
                                            })
                                            .map(|&index| {
                                                editor.file_row(index, row * columns + column, cx)
                                            });
                                        div()
                                            .id(("screenshot-grid-cell", column))
                                            .flex_1()
                                            .min_w_0()
                                            .h(px(136.))
                                            .children(tile)
                                    }))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
            } else {
                uniform_list(
                    "instance-files",
                    visible_count,
                    cx.processor(move |editor, range: Range<usize>, _, cx| {
                        range
                            .filter_map(|position| {
                                let &index = visible.get(position)?;
                                (index < editor.content.listing.items.len()).then(|| {
                                    editor.file_row(index, position, cx).when(
                                        position + 1 < visible_count,
                                        |row| {
                                            row.border_b_1().border_color(color("controls.divider"))
                                        },
                                    )
                                })
                            })
                            .collect::<Vec<_>>()
                    }),
                )
            }
            .track_scroll(&c.scroll)
            .size_full();
            if section.uses_file_table() || section.uses_local_table() {
                body.child(super::super::table::scroll_rows(
                    match section {
                        TexturePacks => "instance-texture-packs-scrollbar",
                        ShaderPacks => "instance-shader-packs-scrollbar",
                        ResourcePacks => "instance-resource-packs-scrollbar",
                        Worlds => "instance-worlds-scrollbar",
                        Servers => "instance-servers-scrollbar",
                        Screenshots => "instance-screenshots-scrollbar",
                        DataPacks => "instance-data-packs-scrollbar",
                        _ => "instance-mod-scrollbar",
                    },
                    &c.scroll.0.borrow().base_handle,
                    rows,
                ))
            } else {
                body.child(rows)
            }
        };
        let mut bar = Some(bar);
        let panel = panel
            .when(
                !section.uses_file_table() && !section.uses_local_table(),
                |panel| panel.children(bar.take()),
            )
            .when(section == Servers, |panel| {
                panel.children(c.servers.summary())
            })
            .when(
                section.is_resource() && !section.uses_file_table() && c.resource_columns_open,
                |panel| panel.child(self.resource_column_picker(cx)),
            )
            .when(
                c.resource_view_saving && !section.uses_file_table(),
                |panel| {
                    panel.child(
                        muted("Saving table preferences…")
                            .id("installed-resource-view-status")
                            .accessibility_id("installed-resource-view-status")
                            .role(Role::Status)
                            .aria_label("Saving table preferences…"),
                    )
                },
            );
        let panel = if section.is_resource() {
            let side_controls = if section.is_mod() {
                RESOURCE_SELECTION_WIDTH
                    + f32::from(mod_actions_width(section))
                    + super::super::scrollbar::TRACK_WIDTH
            } else if section.uses_pack_rows() {
                RESOURCE_SELECTION_WIDTH + super::super::scrollbar::TRACK_WIDTH
            } else {
                0.
            };
            let horizontal_padding = if section.uses_file_table() {
                2. * super::super::table::CONTENT_INSET
            } else {
                24.
            };
            let width = c.shown_columns().fold(
                px(horizontal_padding + side_controls),
                |total, (_, column)| total + column.width(),
            );
            let scroll = &c.resource_scroll;
            let table = super::super::scrollbar::horizontal_viewport(
                scroll,
                super::super::scrollbar::Axis::Horizontal
                    .region("installed-resource-list", scroll)
                    .accessibility_id("installed-resource-list")
                    .role(Role::Group)
                    .aria_label("Installed resources")
                    .min_h_0()
                    .flex_1()
                    .child(
                        div()
                            .size_full()
                            .min_w(width)
                            .flex()
                            .flex_col()
                            .when(
                                !c.listing.column_preferences.resource_columns.is_empty(),
                                |table| table.child(self.resource_header(cx)),
                            )
                            .child(body),
                    ),
            )
            .min_h_0()
            .flex_1()
            .child(super::super::scrollbar::horizontal_track(
                "installed-resource-horizontal",
                scroll,
            ));
            if section.uses_file_table() {
                panel
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_baseline()
                            .gap_2()
                            .child(
                                super::section_title(world_name.map_or_else(
                                    || section.info().0.to_owned(),
                                    |name| format!("{} {name}", translate("Data Packs for")),
                                ))
                                .min_w_0()
                                .truncate(),
                            )
                            .when(
                                !replacing_rows && !c.listing.directory.as_os_str().is_empty(),
                                |row| {
                                    let count = if section.is_mod() {
                                        c.installed_count()
                                    } else {
                                        c.resource_count(visible_count, cx)
                                    };
                                    row.child(resource_count_status(count))
                                },
                            )
                            .when(
                                world_name.is_some() && self.instance.global_data_packs_enabled,
                                |row| {
                                    row.child(
                                        self.resource_button(
                                            "all-data-packs".into(),
                                            "Global Packs".into(),
                                            true,
                                            cx,
                                            |editor, _, cx| editor.select_global_data_packs(cx),
                                        )
                                        .ml_auto()
                                        .flex_none(),
                                    )
                                },
                            ),
                    )
                    .child(
                        shell::preferences_card()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .children(bar.take().map(|bar| {
                                bar.py_2()
                                    .pl(px(super::super::table::CONTENT_INSET))
                                    .pr(px(super::super::scrollbar::TRACK_WIDTH))
                                    .flex_wrap()
                            }))
                            .child(table),
                    )
            } else {
                panel.child(table)
            }
        } else if section.uses_local_table() {
            use super::super::{scrollbar, table};

            panel.child(super::section_title(section.info().0)).child(
                table::card()
                    .children(bar.take().map(|bar| {
                        bar.w_full()
                            .py_2()
                            .pl(px(table::CONTENT_INSET))
                            .pr(px(scrollbar::TRACK_WIDTH))
                            .flex_wrap()
                    }))
                    .when(!screenshot_grid, |card| {
                        card.child(
                            table::header(
                                local_file_cells(section)
                                    .into_iter()
                                    .zip(local_file_columns(section))
                                    .map(|(cell, (label, _))| {
                                        cell.truncate().child(translate(label))
                                    }),
                            )
                            .mr(px(scrollbar::TRACK_WIDTH))
                            .min_h(px(32.))
                            .border_color(color("controls.divider"))
                            .border_0()
                            .border_b_1()
                            .id(section.resource_accessibility_id("table-header")),
                        )
                    })
                    .child(body),
            )
        } else {
            panel.child(body)
        };
        panel
            .when_some(self.installed_resource_details(), |panel, details| {
                panel.child(details)
            })
            .when(
                !section.uses_local_table() && (!section.uses_pack_rows() || c.selected.len() > 1),
                |panel| panel.child(self.content_actions(section, visible_count, cx)),
            )
    }
}

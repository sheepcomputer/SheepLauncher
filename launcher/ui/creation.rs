use crate::workspace::sheep::CreationRequest;
use sheep_engine::{CreateRequest, CreateSource, CreationSettings, ImportRequest, ImportSource};
pub(super) mod archive_import;
pub(super) mod feedback;
pub(super) mod ftb_app;
mod pack_icon;
pub(super) use pack_icon::install_pack_icon;

use super::{Dialog, TextInput, Workspace};
use crate::backend::{Backend, Loader, Release};
use gpui::{
    AppContext, Context, Div, Entity, RenderImage, Role, ScrollHandle, Stateful,
    UniformListScrollHandle, Window, div, prelude::*, px,
};
pub(super) use sheep_engine::{CreationRoot, PackOptions};
use sheep_engine::{ModrinthProjectType, PackCatalogRequest, PackQuery, PackVersion};
pub(super) use sheep_engine::{PackFilters, PackProject as Project};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    sync::Arc,
};

pub(super) const DEFAULT_LOADER_UID: &str = "net.fabricmc.fabric-loader";

pub(super) const FILTERS: [(&str, &str); 6] = [
    ("release", "Releases"),
    ("snapshot", "Snapshots"),
    ("old_snapshot", "Old Snapshots"),
    ("old_beta", "Betas"),
    ("old_alpha", "Alphas"),
    ("experiment", "Experiments"),
];

pub(super) const SOURCES: [(&str, &str); 8] = [
    ("custom", "Custom"),
    (archive_import::SOURCE, "Import"),
    (ftb_app::SOURCE, "FTB App"),
    ("modrinth", "Modrinth"),
    ("atlauncher", "ATLauncher"),
    ("ftb", "FTB"),
    ("technic", "Technic"),
    ("curseforge", "CurseForge"),
];

pub(super) const CURSEFORGE_NOTICE: &str = "CurseForge is not available in Sheep Launcher yet.";

pub(super) const UNSUPPORTED_MODRINTH_LINK: &str =
    "Unsupported Modrinth link. Use modrinth://modpack/<project>.";

pub(super) fn is_modrinth_link(raw_url: &str) -> bool {
    raw_url
        .split_once(':')
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("modrinth"))
}

pub(super) fn modrinth_link_project(raw_url: &str) -> Option<String> {
    let (_, target) = raw_url.split_once("://")?;
    let (host, path) = target.split_once('/')?;
    if !is_modrinth_link(raw_url) || !host.eq_ignore_ascii_case("modpack") {
        return None;
    }
    let segment = path.strip_suffix('/').unwrap_or(path);
    let project = percent_encoding::percent_decode_str(segment)
        .decode_utf8()
        .ok()?;
    if !(1..=64).contains(&project.len())
        || !project
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return None;
    }
    Some(project.into_owned())
}

pub(super) fn pack_sorts(source: &str) -> &'static [(&'static str, &'static str)] {
    match source {
        "modrinth" => &[
            ("relevance", "Relevance"),
            ("downloads", "Downloads"),
            ("follows", "Follows"),
            ("newest", "Newest"),
            ("updated", "Updated"),
        ],
        "atlauncher" => &[
            ("popularity", "Popularity"),
            ("name", "Name"),
            ("game-version", "Game version"),
        ],
        "ftb" => &[
            ("catalog", "Catalog"),
            ("plays", "Plays"),
            ("installs", "Installs"),
            ("name", "Name"),
        ],
        _ => &[],
    }
}

#[derive(Clone)]
pub(super) enum PackLogo {
    Loading,
    Ready(Arc<RenderImage>),
    Unavailable,
}

#[derive(Default)]
pub(super) struct PackLogos {
    images: BTreeMap<String, PackLogo>,
    pending: VecDeque<String>,
    workers: Vec<gpui::Task<()>>,
    visible: std::ops::Range<usize>,
    retain_results: bool,
}

impl PackLogos {
    fn new(cx: &mut Context<Workspace>) -> Entity<Self> {
        Self::with_retention(cx, false)
    }

    pub(super) fn for_downloads<T: 'static>(cx: &mut Context<T>) -> Entity<Self> {
        Self::with_retention(cx, true)
    }

    fn with_retention<T: 'static>(cx: &mut Context<T>, retain_results: bool) -> Entity<Self> {
        let logos = cx.new(|cx: &mut Context<Self>| {
            cx.on_release(|page, cx| {
                for logo in page.images.values() {
                    if let PackLogo::Ready(image) = logo {
                        cx.drop_image(image.clone(), None);
                    }
                }
            })
            .detach();
            Self {
                retain_results,
                ..Self::default()
            }
        });
        cx.observe(&logos, |_, _, cx| cx.notify()).detach();
        logos
    }

    pub(super) fn project_logo(&self, key: Option<&str>) -> PackLogo {
        match key {
            Some(key) if !key.is_empty() => {
                self.images.get(key).cloned().unwrap_or(PackLogo::Loading)
            }
            _ => PackLogo::Unavailable,
        }
    }

    pub(super) fn show<P>(
        &mut self,
        projects: &[P],
        logo_key: fn(&P) -> Option<&String>,
        visible: std::ops::Range<usize>,
        backend: Arc<Backend>,
        cx: &mut Context<Self>,
    ) {
        if visible == self.visible
            && projects[visible.clone()]
                .iter()
                .filter_map(logo_key)
                .all(|key| self.images.contains_key(key))
        {
            return;
        }
        let start = visible.start.saturating_sub(12);
        let end = (visible.end + 12).min(projects.len());
        let nearby = &projects[start..end];
        let retained = if self.retain_results {
            projects
        } else {
            nearby
        };
        let keys = retained
            .iter()
            .filter_map(logo_key)
            .collect::<BTreeSet<_>>();
        self.pending.retain(|key| keys.contains(key));
        self.images.retain(|key, logo| {
            if keys.contains(key) {
                return true;
            }
            if let PackLogo::Ready(image) = logo {
                cx.drop_image(image.clone(), None);
            }
            false
        });
        for key in projects[visible.clone()]
            .iter()
            .chain(nearby)
            .filter_map(logo_key)
        {
            if !key.is_empty() && !self.images.contains_key(key) {
                self.images.insert(key.clone(), PackLogo::Loading);
                self.pending.push_back(key.clone());
            }
        }
        self.visible = visible;
        self.workers.retain(|task| !task.is_ready());
        for _ in 0..self.pending.len().min(4 - self.workers.len()) {
            let backend = backend.clone();
            let max_size = if self.retain_results { 96 } else { 256 };
            self.workers.push(cx.spawn(async move |page, cx| {
                while let Ok(Some(key)) = page.update(cx, |page, _| page.pending.pop_front()) {
                    let image = Self::fetch(&backend, &key, max_size, cx).await;
                    if page
                        .update(cx, |page, cx| {
                            if let Some(slot @ PackLogo::Loading) = page.images.get_mut(&key) {
                                *slot = image.map_or(PackLogo::Unavailable, PackLogo::Ready);
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
    }

    async fn logo_path(backend: &Backend, key: &str) -> Option<PathBuf> {
        let path = backend
            .run(Backend::packs_logo, key.to_owned())
            .await
            .ok()??;
        path.is_absolute().then_some(path)
    }

    fn decode_logo(path: PathBuf, max_size: u32) -> Option<image::DynamicImage> {
        let mut reader = image::ImageReader::open(path)
            .ok()?
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let mut artwork = reader.decode().ok()?;
        if artwork.width().max(artwork.height()) > max_size {
            artwork = artwork.thumbnail(max_size, max_size);
        }
        Some(artwork)
    }

    async fn fetch(
        backend: &Backend,
        key: &str,
        max_size: u32,
        cx: &gpui::AsyncApp,
    ) -> Option<Arc<RenderImage>> {
        let path = Self::logo_path(backend, key).await?;
        cx.background_executor()
            .spawn(async move {
                let artwork = Self::decode_logo(path, max_size)?;
                let mut pixels = artwork.into_rgba8();
                for pixel in pixels.pixels_mut() {
                    pixel.0.swap(0, 2);
                }
                Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
            })
            .await
    }
}

pub(super) const INITIAL_PACK_VERSIONS: usize = 5;

#[derive(Clone)]
pub(super) struct Choice {
    pub id: String,
    pub name: String,
    pub recommended: bool,
    pub kind: String,
    pub release_time: String,
}

impl From<PackVersion> for Choice {
    fn from(version: PackVersion) -> Self {
        Self {
            id: version.id,
            name: version.name,
            recommended: version.recommended,
            kind: String::new(),
            release_time: String::new(),
        }
    }
}

impl From<Release> for Choice {
    fn from(release: Release) -> Self {
        Self {
            id: release.version,
            name: String::new(),
            recommended: release.recommended,
            kind: release.kind,
            release_time: release.release_time,
        }
    }
}

impl Choice {
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }
}

enum CatalogRequest {
    Loader(sheep_engine::LoaderQuery),
    Packs(PackCatalogRequest),
}

impl CatalogRequest {
    async fn load(self, backend: &Backend) -> Result<Results, String> {
        match self {
            Self::Loader(query) => {
                let versions = backend.run(Backend::versions_loader, query).await?;
                Ok(Results {
                    versions: versions.into_iter().map(Choice::from).collect(),
                    ..Default::default()
                })
            }
            Self::Packs(params) => {
                let catalog = backend.run(Backend::packs_catalog, params).await?;
                Ok(Results {
                    projects: catalog.projects,
                    next_offset: catalog.next_offset,
                    versions: catalog.versions.into_iter().map(Choice::from).collect(),
                    archived: catalog.archived,
                    links: catalog.links,
                })
            }
        }
    }
}

#[derive(Default)]
struct Results {
    projects: Vec<Project>,
    next_offset: Option<usize>,
    versions: Vec<Choice>,
    archived: bool,
    links: BTreeMap<String, String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PackMenu {
    Sort,
    View,
    Versions,
}

pub(super) struct CreationIconPicker {
    pub focus: gpui::FocusHandle,
    pub previous_focus: Option<gpui::FocusHandle>,
    pub importing: bool,
    pub error: Option<String>,
    pub selected: Option<String>,
    pub built_in_scroll: ScrollHandle,
    pub custom_scroll: ScrollHandle,
}

#[derive(Clone, Copy, Default)]
pub(super) enum Template {
    #[default]
    Loading,
    Unavailable,
    Ready(bool),
}

#[derive(Clone)]
pub(super) struct CatalogState {
    projects: Arc<Vec<Project>>,
    project: Option<Project>,
    selected: Option<String>,
    last_project: Option<usize>,
    query: String,
    sort: &'static str,
    filters: PackFilters,
    list_view: bool,
    more_loaders: bool,
    expanded_versions: bool,
    all_versions: bool,
    next: Option<usize>,
    results_offset: gpui::Point<gpui::Pixels>,
    filter_offset: gpui::Point<gpui::Pixels>,
    body_offset: gpui::Point<gpui::Pixels>,
}

pub(super) struct Creation {
    pub template: Template,
    template_id: String,
    pub roots: Option<Vec<CreationRoot>>,
    pub selected_root: usize,
    pub choosing_root: bool,
    pub root_scroll: ScrollHandle,
    pub source: &'static str,
    pub archive_import: archive_import::ArchiveImport,
    pub ftb_app: ftb_app::FtbApp,
    pub icon: Option<String>,
    pub icon_picker: Option<CreationIconPicker>,
    pub loaders: Vec<Loader>,
    pub loader: Option<Loader>,
    pub automatic_loader: bool,
    pub choices: Vec<Choice>,
    pub selected: Option<usize>,
    pub fetching: bool,
    pub message: Option<String>,
    pub search: Entity<TextInput>,
    pub pack_filters: PackFilters,
    pub pack_options: Option<Result<PackOptions, String>>,
    pub pack_menu: Option<PackMenu>,
    pub pack_filters_open: bool,
    pub more_loaders: bool,
    pub expanded_versions: bool,
    pub all_pack_versions: bool,
    pub filter_scroll: ScrollHandle,
    pub filter_versions_scroll: UniformListScrollHandle,
    pub saving_exclusions: bool,
    saved_exclusions: Option<BTreeSet<String>>,
    pub exclusion_error: Option<String>,
    search_timer: Option<gpui::Task<()>>,
    source_revision: u64,
    pub pack_sort: &'static str,
    pub projects: Arc<Vec<Project>>,
    logos: Option<Entity<PackLogos>>,
    pub project: Option<Project>,
    pub last_project: Option<usize>,
    restored_choice: Option<String>,
    pub pack_list_view: bool,
    automatic_name: Option<String>,
    pub next: Option<usize>,
    pub results_scroll: UniformListScrollHandle,
    pub choice_scroll: UniformListScrollHandle,
    query: String,
    select_linked_project: bool,
    offset: usize,
    pub generation: u64,
    base: Option<String>,
    pub new_group: Entity<TextInput>,
    pub editing_group: bool,
    pub choosing_group: bool,
    pub group_scroll: ScrollHandle,
    pub version_search: Entity<TextInput>,
    pub loader_search: Entity<TextInput>,
    pub filters: [bool; 6],
    pub page: CreationPage,
    pub catalog_refresh: Option<Result<(), String>>,
    pub body_scroll: ScrollHandle,
    pub vanilla_scroll: UniformListScrollHandle,
}

impl Creation {
    pub fn new(cx: &mut Context<Workspace>) -> Self {
        let new_group = cx.new(|cx| {
            TextInput::new("", "Group name", cx)
                .inline()
                .accessible_id("creation-new-group-name")
                .accessible_label("New group name")
        });
        cx.observe(&new_group, |_, _, cx| cx.notify()).detach();
        let version_search = cx.new(|cx| {
            TextInput::new("", "Search versions", cx)
                .inline()
                .accessible_id("creation-version-search")
                .accessible_label("Search Minecraft versions")
        });
        let mut previous = String::new();
        cx.observe(&version_search, move |workspace, input, cx| {
            let value = input.read(cx).value();
            if previous != value
                && let Some(Dialog::Add { creation, .. }) = workspace.creation_dialog_mut()
            {
                previous = value.to_owned();
                creation
                    .vanilla_scroll
                    .0
                    .borrow()
                    .base_handle
                    .set_offset(Default::default());
                cx.notify();
            }
        })
        .detach();
        let loader_search = cx.new(|cx| {
            TextInput::new("", "Search versions", cx)
                .inline()
                .accessible_id("creation-loader-search")
                .accessible_label("Search loader versions")
        });
        let mut previous = String::new();
        cx.observe(&loader_search, move |workspace, input, cx| {
            let value = input.read(cx).value();
            if previous != value
                && let Some(Dialog::Add { creation, .. }) = workspace.creation_dialog_mut()
                && creation.loader_search == input
            {
                previous = value.to_owned();
                creation
                    .choice_scroll
                    .0
                    .borrow()
                    .base_handle
                    .set_offset(Default::default());
                cx.notify();
            }
        })
        .detach();
        let search = cx.new(|cx| {
            TextInput::new("", "Search modpacks or #project", cx)
                .accessible_label("Search modpacks")
                .accessible_id("pack-query")
        });
        cx.observe(&search, |workspace, input, cx| {
            if !input.read(cx).is_composing()
                && let Some(Dialog::Add { creation, .. }) = workspace.creation_dialog()
                && creation.search == input
                && creation.query != input.read(cx).value().trim()
            {
                workspace.queue_pack_search(cx);
            }
        })
        .detach();
        Self {
            source: "custom",
            archive_import: archive_import::ArchiveImport::new(cx),
            ftb_app: ftb_app::FtbApp::new(cx),
            template: Template::Loading,
            template_id: String::new(),
            roots: None,
            selected_root: 0,
            choosing_root: false,
            root_scroll: ScrollHandle::new(),
            icon: None,
            icon_picker: None,
            loaders: Vec::new(),
            loader: None,
            automatic_loader: false,
            choices: Vec::new(),
            selected: None,
            fetching: false,
            message: None,
            search,
            pack_filters: PackFilters::default(),
            pack_options: None,
            pack_menu: None,
            pack_filters_open: false,
            more_loaders: false,
            expanded_versions: false,
            all_pack_versions: false,
            filter_scroll: ScrollHandle::new(),
            filter_versions_scroll: UniformListScrollHandle::new(),
            saving_exclusions: false,
            saved_exclusions: None,
            exclusion_error: None,
            search_timer: None,
            source_revision: 0,
            pack_sort: "",
            projects: Arc::default(),
            logos: None,
            project: None,
            last_project: None,
            restored_choice: None,
            pack_list_view: false,
            automatic_name: None,
            next: None,
            results_scroll: UniformListScrollHandle::new(),
            choice_scroll: UniformListScrollHandle::new(),
            query: String::new(),
            select_linked_project: false,
            offset: 0,
            generation: 0,
            base: None,
            new_group,
            choosing_group: false,
            group_scroll: ScrollHandle::new(),
            version_search,
            loader_search,
            editing_group: false,
            filters: [true, false, false, false, false, false],
            page: CreationPage::Summary,
            catalog_refresh: None,
            body_scroll: ScrollHandle::new(),
            vanilla_scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn catalog_state(&self, cx: &Context<Workspace>) -> CatalogState {
        CatalogState {
            projects: self.projects.clone(),
            project: self.project.clone(),
            selected: self
                .choice()
                .map(|choice| choice.id.clone())
                .or_else(|| self.restored_choice.clone()),
            last_project: self.last_project,
            query: self.search.read(cx).value().to_owned(),
            sort: self.pack_sort,
            filters: self.pack_filters.clone(),
            list_view: self.pack_list_view,
            more_loaders: self.more_loaders,
            expanded_versions: self.expanded_versions,
            all_versions: self.all_pack_versions,
            next: self.next,
            results_offset: self.results_scroll.0.borrow().base_handle.offset(),
            filter_offset: self.filter_scroll.offset(),
            body_offset: self.body_scroll.offset(),
        }
    }

    pub(super) fn pack_logo_key(&self) -> Option<&str> {
        self.project.as_ref()?.logo_key.as_deref()
    }

    pub(super) fn selected_pack_artwork(&self, cx: &Context<Workspace>) -> Option<PackLogo> {
        if self.source == ftb_app::SOURCE {
            return self.ftb_app.selected(cx)?.icon.clone().map(PackLogo::Ready);
        }
        let project = self.project.as_ref()?;
        project.logo_key.as_ref()?;
        match self.pack_logo(project, cx) {
            PackLogo::Unavailable => None,
            artwork => Some(artwork),
        }
    }

    pub fn pack_logo(&self, project: &Project, cx: &Context<Workspace>) -> PackLogo {
        self.logos
            .as_ref()
            .and_then(|logos| logos.read(cx).images.get(project.logo_key.as_ref()?))
            .cloned()
            .unwrap_or(PackLogo::Unavailable)
    }

    pub fn focused_pack_input(
        &self,
        window: &Window,
        cx: &Context<Workspace>,
    ) -> Option<&Entity<TextInput>> {
        let input = if self.source == ftb_app::SOURCE {
            &self.ftb_app.search
        } else {
            &self.search
        };
        input
            .read(cx)
            .focus_handle()
            .is_focused(window)
            .then_some(input)
    }

    pub fn dismiss_pack_menu(&mut self) -> bool {
        self.pack_menu.take().is_some()
            || std::mem::take(&mut self.pack_filters_open)
            || std::mem::take(&mut self.ftb_app.choosing_sort)
    }

    fn reset_pack_results(&mut self) {
        self.clear_choices();
        self.expanded_versions = false;
        self.search_timer = None;
        self.last_project = None;
        self.projects = Arc::default();
        self.logos = None;
        self.results_scroll = UniformListScrollHandle::new();
        self.next = None;
        self.offset = 0;
    }

    pub fn group(
        &self,
        selected: &Option<String>,
        cx: &Context<Workspace>,
    ) -> std::io::Result<Option<String>> {
        if self.editing_group {
            let name = self.new_group.read(cx).value().trim();
            if name.is_empty() {
                return Err(std::io::Error::other("Enter a group name."));
            }
            Ok(Some(name.to_owned()))
        } else {
            Ok(selected.clone())
        }
    }

    pub fn has_catalog(&self) -> bool {
        matches!(self.source, "modrinth" | "atlauncher" | "ftb" | "technic")
    }

    pub fn can_save_selection(&self, version: Option<&str>) -> bool {
        match self.page {
            CreationPage::Minecraft => version.is_some(),
            CreationPage::Loader => {
                !self.fetching && (self.loader.is_none() || self.choice().is_some())
            }
            CreationPage::Modpack => {
                !self.fetching && self.project.is_some() && self.choice().is_some()
            }
            CreationPage::Summary => false,
        }
    }

    pub fn ready(&self, version: Option<&str>, cx: &Context<Workspace>) -> bool {
        if matches!(self.source, archive_import::SOURCE | ftb_app::SOURCE)
            && (self.roots.as_ref().is_none_or(Vec::is_empty)
                || self.choosing_root
                || self.icon_picker.is_some())
        {
            return false;
        }
        if self.source == archive_import::SOURCE {
            return !self.archive_import.browsing
                && self.archive_import.selected(cx).is_some()
                && !self.choosing_group
                && self.group(&None, cx).is_ok();
        }
        if self.source == ftb_app::SOURCE {
            return !self.ftb_app.loading
                && !self.ftb_app.browsing
                && !self.ftb_app.choosing_sort
                && !self.choosing_group
                && self.ftb_app.selected(cx).is_some()
                && (!self.editing_group || !self.new_group.read(cx).value().trim().is_empty());
        }
        if matches!(self.template, Template::Loading)
            || self.roots.as_ref().is_none_or(Vec::is_empty)
            || self.fetching
            || self.source == "curseforge"
            || self.icon_picker.is_some()
            || self.choosing_root
            || self.choosing_group
        {
            return false;
        }
        let selected = self.choice().is_some();
        let valid = if self.source == "custom" {
            version.is_some()
                && (self.loader.is_none() || (self.base.as_deref() == version && selected))
        } else {
            self.project.is_some() && selected
        };
        valid && (!self.editing_group || !self.new_group.read(cx).value().trim().is_empty())
    }

    pub fn choice(&self) -> Option<&Choice> {
        self.choices.get(self.selected?)
    }

    fn suggestion(&self, version: Option<&str>, cx: &Context<Workspace>) -> String {
        if self.source == archive_import::SOURCE {
            return self
                .archive_import
                .selected(cx)
                .map(|source| source.suggestion.clone())
                .unwrap_or_default();
        }
        if self.source == ftb_app::SOURCE {
            return self
                .ftb_app
                .selected(cx)
                .map(|pack| pack.name.clone())
                .unwrap_or_default();
        }
        if self.source != "custom" {
            return self
                .project
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default();
        }
        let Some(version) = version else {
            return String::new();
        };
        self.loader
            .as_ref()
            .filter(|_| !self.automatic_loader)
            .map_or_else(
                || version.to_owned(),
                |loader| format!("{version} {}", loader.name),
            )
    }

    fn clear_choices(&mut self) {
        self.generation += 1;
        self.fetching = false;
        self.choices.clear();
        self.selected = None;
        self.restored_choice = None;
        self.message = None;
        self.choice_scroll = UniformListScrollHandle::new();
    }

    pub fn includes(&self, release: &Release) -> bool {
        FILTERS
            .iter()
            .position(|(kind, _)| *kind == release.kind)
            .map_or(self.filters[0], |i| self.filters[i])
    }

    pub fn correct_version(&self, available: &[Release], current: &mut Option<String>) {
        if available
            .iter()
            .any(|r| self.includes(r) && Some(&r.version) == current.as_ref())
        {
            return;
        }
        let mut shown = available.iter().filter(|r| self.includes(r));
        *current = shown
            .clone()
            .find(|r| r.recommended)
            .or_else(|| shown.next())
            .map(|r| r.version.clone());
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CreationPage {
    Summary,
    Minecraft,
    Loader,
    Modpack,
}

pub(super) const CATALOG_FEEDBACK_ID: &str = "creation-version-catalog-feedback";
pub(super) const CATALOG_REFRESHED: &str = "Minecraft versions refreshed.";

impl Workspace {
    pub(super) fn creation_catalog_feedback(&self, id: &'static str) -> Option<Stateful<Div>> {
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog() else {
            return None;
        };
        let (role, message, color) = match creation.catalog_refresh.as_ref()? {
            Ok(()) => (
                Role::Status,
                super::preferences::translate(CATALOG_REFRESHED),
                "window.mutedText",
            ),
            Err(error) => (Role::Alert, error.clone().into(), "window.danger"),
        };
        Some(
            div()
                .id(id)
                .accessibility_id(id)
                .role(role)
                .aria_label(message.clone())
                .px(px(2.))
                .text_color(super::theme::color(color))
                .child(message),
        )
    }

    pub(super) fn update_creation_name(&mut self, cx: &mut Context<Self>) {
        if let Some(Dialog::Add {
            name,
            version,
            creation,
            ..
        }) = self.creation_dialog_mut()
        {
            let mut refresh_loader = creation.source == "custom" && creation.base != *version;
            if creation.source == "custom" && creation.automatic_loader {
                let fabric = (creation.page == CreationPage::Loader && version.is_some())
                    .then(|| {
                        creation
                            .loaders
                            .iter()
                            .find(|loader| loader.uid == DEFAULT_LOADER_UID)
                    })
                    .flatten();
                if creation.loader.as_ref().map(|loader| &loader.uid)
                    != fabric.map(|loader| &loader.uid)
                {
                    creation.loader = fabric.cloned();
                    refresh_loader = true;
                }
            }
            let suggestion = creation.suggestion(version.as_deref(), cx);
            let current = name.read(cx).value();
            if current.is_empty() || creation.automatic_name.as_deref() == Some(current) {
                if current != suggestion && !name.read(cx).is_composing() {
                    name.update(cx, |input, cx| input.set_value(suggestion.clone(), cx));
                }
                creation.automatic_name = Some(suggestion);
            } else {
                creation.automatic_name = None;
            }
            if refresh_loader {
                creation.base = version.clone();
                creation.clear_choices();
                if creation.loader.is_some() && version.is_some() {
                    self.fetch_choices(false, cx);
                }
            }
        }
    }

    pub(super) fn finish_creation_icon(
        &mut self,
        accept: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.busy {
            return false;
        }
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() else {
            return false;
        };
        if creation
            .icon_picker
            .as_ref()
            .is_some_and(|picker| picker.importing)
        {
            return false;
        }
        let Some(picker) = creation.icon_picker.take() else {
            return false;
        };
        if let Some(focus) = picker.previous_focus {
            window.focus(&focus, cx);
        }
        if accept {
            creation.icon = picker.selected;
        }
        cx.notify();
        true
    }

    pub(super) fn load_creation_template(&self, cx: &mut Context<Self>) {
        let (Some(backend), Some(Dialog::Add { name, .. })) =
            (self.sheep_backend().cloned(), self.creation_dialog())
        else {
            return;
        };
        let name = name.clone();
        cx.spawn(async move |workspace, cx| {
            let result = backend.run(Backend::instances_template, ()).await;
            let _ = workspace.update(cx, |workspace, cx| {
                let Some(Dialog::Add {
                    name: active_name,
                    creation,
                    ..
                }) = workspace.creation_dialog_mut()
                else {
                    return;
                };
                if *active_name != name {
                    return;
                }
                creation.template_id = result.ok().flatten().unwrap_or_default();
                creation.template = if !creation.template_id.is_empty() {
                    Template::Ready(true)
                } else {
                    Template::Unavailable
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn load_creation_roots(&self, cx: &mut Context<Self>) {
        let (Some(backend), Some(Dialog::Add { name, .. })) =
            (self.sheep_backend().cloned(), self.creation_dialog())
        else {
            return;
        };
        let name = name.clone();
        cx.spawn(async move |workspace, cx| {
            let result = backend.run(Backend::instances_creation_roots, ()).await;
            let _ = workspace.update(cx, |workspace, cx| {
                let Some(Dialog::Add {
                    name: active_name,
                    creation,
                    ..
                }) = workspace.creation_dialog_mut()
                else {
                    return;
                };
                if *active_name != name {
                    return;
                }
                let (roots, selected) = result.map_or_else(
                    |_| (Vec::new(), 0),
                    |options| {
                        let selected = options
                            .roots
                            .iter()
                            .position(|root| root.path == options.last_used)
                            .or_else(|| options.roots.iter().position(|root| root.primary))
                            .unwrap_or(0);
                        (options.roots, selected)
                    },
                );
                creation.roots = Some(roots);
                creation.selected_root = selected;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn submit_creation(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.sheep.creating.is_some() {
            return;
        }
        let Some(Dialog::Add {
            name,
            group,
            creation,
            version,
            ..
        }) = self.creation_dialog()
        else {
            return;
        };
        if creation.page != CreationPage::Summary {
            if creation.can_save_selection(version.as_deref()) {
                if creation.page == CreationPage::Loader
                    && let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut()
                {
                    creation.automatic_loader = false;
                }
                self.open_creation_page(CreationPage::Summary, cx);
            }
            return;
        }
        if (creation.editing_group && self.creation_window.is_some())
            || !creation.ready(version.as_deref(), cx)
        {
            return;
        }
        let typed = name.read(cx).value().trim();
        let name = if typed.is_empty() {
            creation.suggestion(version.as_deref(), cx)
        } else {
            typed.into()
        };
        let group = match creation.group(group, cx) {
            Ok(group) => group,
            Err(error) => {
                self.creation_error(error.to_string(), cx);
                return;
            }
        };
        let Some(root) = creation
            .roots
            .as_ref()
            .and_then(|roots| roots.get(creation.selected_root))
        else {
            return;
        };
        let mut settings = CreationSettings {
            name,
            group: group.unwrap_or_default(),
            root: Some(root.path.clone()),
            icon: creation.icon.clone(),
            template_id: None,
        };
        if let Err(error) = Backend::creation_labels(&settings) {
            self.creation_error(error, cx);
            return;
        }
        let request = if creation.source == archive_import::SOURCE {
            let Some(source) = creation.archive_import.selected(cx) else {
                return;
            };
            CreationRequest::Archive(settings, source.location.clone())
        } else if creation.source == ftb_app::SOURCE {
            let Some(pack) = creation.ftb_app.selected(cx) else {
                return;
            };
            CreationRequest::FtbApp(ImportRequest {
                settings,
                source: ImportSource::FtbApp(pack.path.clone().into()),
                operation_id: None,
                interactive: false,
                offer_duplicate_update: false,
            })
        } else {
            settings.template_id = matches!(creation.template, Template::Ready(true))
                .then(|| creation.template_id.clone());
            let source = if creation.source == "custom" {
                CreateSource::Custom {
                    version: version.clone().unwrap_or_default(),
                    loader: creation
                        .loader
                        .as_ref()
                        .zip(creation.choice())
                        .map(|(loader, choice)| (loader.uid.clone(), choice.id.clone())),
                }
            } else if let (Some(project), Some(choice)) = (&creation.project, creation.choice()) {
                CreateSource::Catalog {
                    provider: creation.source.to_owned(),
                    project_id: project.id.clone(),
                    version_id: choice.id.clone(),
                    offer_duplicate_update: creation.source == "modrinth",
                }
            } else {
                return;
            };
            CreationRequest::Create(CreateRequest {
                settings,
                interactive: matches!(source, CreateSource::Catalog { .. }),
                source,
            })
        };
        self.create_instance(request, cx);
    }
}

impl Workspace {
    pub(super) fn open_modrinth_link(
        &mut self,
        raw_url: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let project = modrinth_link_project(raw_url).ok_or(UNSUPPORTED_MODRINTH_LINK)?;
        self.open_modrinth_project(&project, cx);
        Ok(())
    }

    pub(super) fn open_modrinth_project(&mut self, project: &str, cx: &mut Context<Self>) {
        self.open_add(cx);
        if self.creation_window.is_some() {
            self.set_creation_source("modrinth", CreationPage::Modpack, None, Some(project), cx);
        }
    }

    pub(super) fn set_source(&mut self, source: &'static str, cx: &mut Context<Self>) {
        self.set_creation_source(source, CreationPage::Summary, None, None, cx);
    }

    pub(super) fn set_creation_source(
        &mut self,
        source: &'static str,
        page: CreationPage,
        state: Option<CatalogState>,
        linked_project: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let compact = self.creation_window.is_none();
        let Some(Dialog::Add {
            creation, version, ..
        }) = self.creation_dialog_mut()
        else {
            return;
        };
        if creation.source == source && state.is_none() && linked_project.is_none() {
            return;
        }
        let same_results = state
            .as_ref()
            .is_some_and(|snapshot| Arc::ptr_eq(&snapshot.projects, &creation.projects));
        let logos = same_results.then(|| creation.logos.take()).flatten();
        let options = (creation.source == source)
            .then(|| creation.pack_options.take())
            .flatten();
        let last_project = creation.last_project;
        creation.reset_pack_results();
        creation.ftb_app.choosing_sort = false;
        creation.source = source;
        creation.page = page;
        creation.source_revision += 1;
        creation.icon_picker = None;
        creation.choosing_root = false;
        creation.choosing_group = false;
        creation.body_scroll.set_offset(Default::default());
        creation.loader = None;
        creation.base = version.clone();
        creation.project = None;
        creation.select_linked_project = linked_project.is_some();
        creation.pack_options = None;
        creation.pack_filters = PackFilters::default();
        creation.pack_menu = None;
        creation.pack_filters_open = false;
        creation.all_pack_versions = false;
        creation.more_loaders = false;
        creation.exclusion_error = None;
        creation.filter_scroll = ScrollHandle::new();
        creation.filter_versions_scroll = UniformListScrollHandle::new();
        creation.pack_sort = pack_sorts(source).first().map_or("", |(id, _)| *id);
        let mut input = linked_project.map_or_else(String::new, |project| format!("#{project}"));
        if let Some(state) = state {
            input = state.query;
            creation.pack_sort = state.sort;
            creation.pack_filters = state.filters;
            creation.pack_list_view = state.list_view;
            creation.more_loaders = state.more_loaders;
            creation.expanded_versions = state.expanded_versions;
            creation.all_pack_versions = state.all_versions;
            creation.next = state.next;
            creation.projects = state.projects;
            creation.project = state.project;
            creation.restored_choice = state.selected;
            creation.last_project = if same_results && creation.project.is_none() {
                last_project
            } else {
                state.last_project
            };
            creation
                .results_scroll
                .0
                .borrow()
                .base_handle
                .set_offset(state.results_offset);
            creation.filter_scroll.set_offset(state.filter_offset);
            creation.body_scroll.set_offset(state.body_offset);
            creation.logos =
                logos.or_else(|| (!creation.projects.is_empty()).then(|| PackLogos::new(cx)));
            creation.pack_options = options;
        }
        if source == "modrinth" {
            let exclusions = &mut creation.pack_filters.exclude_disclosure_types;
            let changed = exclusions.is_some() && *exclusions != creation.saved_exclusions;
            *exclusions = creation.saved_exclusions.clone();
            if changed && creation.project.is_none() {
                creation.reset_pack_results();
            }
        }
        creation.query = input.trim().to_owned();
        creation
            .search
            .update(cx, |field, cx| field.set_value(input, cx));
        let load = creation.has_catalog()
            && (page == CreationPage::Modpack || creation.project.is_some() || compact);
        if creation.project.is_some()
            && let Some(index) = creation.last_project
        {
            self.show_pack_artwork(index..index + 1, cx);
        }
        self.clear_creation_error();
        self.update_creation_name(cx);
        if source == ftb_app::SOURCE {
            self.load_ftb_app(None, cx);
        } else if load {
            self.load_catalog(cx);
        }
        cx.notify();
    }

    pub(super) fn load_catalog(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog() else {
            return;
        };
        let load_options = creation.source == "modrinth" && creation.pack_options.is_none();
        let load = if creation.project.is_some() {
            creation.choices.is_empty()
        } else {
            creation.projects.is_empty()
        };
        if load_options {
            self.load_pack_options(cx);
        }
        if load {
            self.fetch_choices(false, cx);
        }
    }

    pub(super) fn set_loader(&mut self, loader: Option<Loader>, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(Dialog::Add {
            creation, version, ..
        }) = self.creation_dialog_mut()
        else {
            return;
        };
        if creation.source != "custom" {
            return;
        }
        creation.clear_choices();
        creation.automatic_loader = false;
        creation
            .loader_search
            .update(cx, |input, cx| input.set_value(String::new(), cx));
        creation.loader = loader;
        creation.base = version.clone();
        let load = creation.loader.is_some() && version.is_some();
        self.clear_creation_error();
        self.update_creation_name(cx);
        if load {
            self.fetch_choices(false, cx);
        }
        cx.notify();
    }

    pub(super) fn load_pack_options(&mut self, cx: &mut Context<Self>) {
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() else {
            return;
        };
        let revision = creation.source_revision;
        let input = creation.search.entity_id();
        creation.pack_options = None;
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = backend
                .run(Backend::packs_filter_options, ModrinthProjectType::Modpack)
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                if let Some(Dialog::Add { creation, .. }) = workspace.creation_dialog_mut()
                    && creation.search.entity_id() == input
                    && creation.source_revision == revision
                {
                    if let Ok(options) = &result {
                        let saved = creation
                            .saved_exclusions
                            .get_or_insert_with(|| options.exclude_disclosure_types.clone());
                        creation.pack_filters.exclude_disclosure_types = Some(saved.clone());
                    }
                    creation.pack_options = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn toggle_pack_exclusion(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() else {
            return;
        };
        let Some(filters) = &mut creation.pack_filters.exclude_disclosure_types else {
            return;
        };
        if creation.saving_exclusions || creation.source != "modrinth" {
            return;
        }
        let mut updated = filters.clone();
        if !updated.remove(key) {
            updated.insert(key.to_owned());
        }
        creation.saving_exclusions = true;
        creation.exclusion_error = None;
        let input = creation.search.entity_id();
        let request = backend.queue(
            Backend::packs_set_disclosure_filter,
            updated.iter().cloned().collect(),
        );
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = match request {
                Ok(request) => request
                    .recv()
                    .await
                    .unwrap_or_else(|_| Err("Could not save exclusions.".into())),
                Err(error) => Err(error),
            };
            let _ = workspace.update(cx, |workspace, cx| {
                if let Some(Dialog::Add { creation, .. }) = workspace.creation_dialog_mut()
                    && creation.search.entity_id() == input
                {
                    creation.saving_exclusions = false;
                    match result {
                        Ok(_) => {
                            creation.saved_exclusions = Some(updated.clone());
                            if creation.source == "modrinth" {
                                creation.pack_filters.exclude_disclosure_types = Some(updated);
                                workspace.search_packs(cx);
                            }
                        }
                        Err(error) => creation.exclusion_error = Some(error),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn queue_pack_search(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() else {
            return;
        };
        if !creation.has_catalog() || creation.project.is_some() {
            return;
        }
        creation.reset_pack_results();
        creation.select_linked_project = false;
        creation.query = creation.search.read(cx).value().trim().to_owned();
        creation.fetching = true;
        let generation = creation.generation;
        let search = creation.search.entity_id();
        creation.search_timer = Some(cx.spawn(async move |workspace, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(350))
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                if let Some(Dialog::Add { creation, .. }) = workspace.creation_dialog_mut()
                    && creation.search.entity_id() == search
                    && generation == creation.generation
                {
                    creation.fetching = false;
                    workspace.fetch_choices(false, cx);
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn search_packs(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() else {
            return;
        };
        if !creation.has_catalog() || creation.project.is_some() {
            return;
        }
        creation.reset_pack_results();
        creation.query = creation.search.read(cx).value().trim().to_owned();
        self.fetch_choices(false, cx);
    }

    pub(super) fn show_pack_artwork(
        &self,
        visible: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) {
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog() else {
            return;
        };
        let (Some(logos), Some(backend)) = (&creation.logos, self.sheep_backend()) else {
            return;
        };
        if visible.end <= creation.projects.len() {
            logos.update(cx, |page, cx| {
                page.show(
                    &creation.projects,
                    |project| project.logo_key.as_ref(),
                    visible,
                    backend.clone(),
                    cx,
                )
            });
        }
    }

    pub(super) fn load_more_packs(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() else {
            return;
        };
        if creation.fetching || creation.generation != generation || creation.project.is_some() {
            return;
        }
        let Some(next) = creation.next else { return };
        creation.offset = next;
        self.fetch_choices(false, cx);
    }

    pub(super) fn choose_project(&mut self, project: Option<Project>, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.record_creation_navigation(cx);
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() else {
            return;
        };
        creation.clear_choices();
        creation.expanded_versions = false;
        creation.select_linked_project = false;
        creation.pack_menu = None;
        creation.search_timer = None;
        let load = project.is_some() || creation.projects.is_empty();
        if project.is_none() && creation.projects.is_empty() {
            creation.offset = 0;
        }
        if let Some(project) = &project {
            if let (Some(logos), Some(key)) = (&creation.logos, &project.logo_key) {
                logos.update(cx, |logos, _| {
                    if let Some(index) = logos.pending.iter().position(|candidate| candidate == key)
                    {
                        logos.pending.swap(0, index);
                    }
                });
            }
            creation.last_project = creation
                .projects
                .iter()
                .position(|candidate| candidate.id == project.id);
        }
        creation.project = project;
        let selected = creation
            .last_project
            .filter(|_| creation.pack_logo_key().is_some());
        creation.body_scroll.set_offset(Default::default());
        if let Some(index) = selected {
            self.show_pack_artwork(index..index + 1, cx);
        }
        self.clear_creation_error();
        self.update_creation_name(cx);
        if load {
            self.fetch_choices(false, cx);
        }
        cx.notify();
    }

    pub(super) fn fetch_choices(&mut self, refresh: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        let Some(Dialog::Add {
            creation,
            name,
            version,
            ..
        }) = self.creation_dialog_mut()
        else {
            return;
        };
        if creation.fetching || matches!(creation.source, "import" | "curseforge") {
            return;
        }
        let searching = creation.source != "custom" && creation.project.is_none();
        let request = if creation.source == "custom" {
            let (Some(loader), Some(base)) = (&creation.loader, version.as_ref()) else {
                return;
            };
            CatalogRequest::Loader(sheep_engine::LoaderQuery {
                uid: loader.uid.clone(),
                minecraft: base.clone(),
                refresh,
            })
        } else {
            CatalogRequest::Packs(PackCatalogRequest {
                provider: creation.source.into(),
                query: match &creation.project {
                    Some(project) => PackQuery::Project(project.id.clone()),
                    None => PackQuery::Search {
                        query: creation.query.clone(),
                        sort: creation.pack_sort.into(),
                        offset: creation.offset,
                    },
                },
                filters: creation.pack_filters.clone(),
            })
        };
        let name = name.clone();
        let old_choice = creation
            .restored_choice
            .take()
            .or_else(|| creation.choice().map(|choice| choice.id.clone()));
        creation.clear_choices();
        creation.restored_choice = old_choice;
        creation.fetching = true;
        let generation = creation.generation;
        self.clear_creation_error();
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = request.load(&backend).await;
            _ = view.update(cx, |this, cx| {
                let Some(Dialog::Add {
                    name: current,
                    creation,
                    ..
                }) = this.creation_dialog_mut()
                else {
                    return;
                };
                if *current != name || creation.generation != generation {
                    return;
                }
                creation.fetching = false;
                let old_choice = creation.restored_choice.take();
                match result {
                    Err(error) => creation.message = Some(error),
                    Ok(results) if searching => {
                        let ids = creation
                            .projects
                            .iter()
                            .map(|project| &project.id)
                            .collect::<BTreeSet<_>>();
                        let mut incoming = results.projects;
                        incoming.retain(|project| !ids.contains(&project.id));
                        creation.logos.get_or_insert_with(|| PackLogos::new(cx));
                        creation.next = results.next_offset.filter(|&next| {
                            !incoming.is_empty() && next > creation.offset && next <= 10_000
                        });
                        Arc::make_mut(&mut creation.projects).extend(incoming);
                        if creation.select_linked_project && creation.projects.len() == 1 {
                            let project = creation.projects[0].clone();
                            this.choose_project(Some(project), cx);
                            return;
                        }
                        if creation.projects.is_empty() {
                            creation.message = Some("No matching modpacks.".into());
                        }
                    }
                    Ok(results) => {
                        if let Some(project) = &mut creation.project {
                            project.links = results.links;
                            project.archived = results.archived;
                        }
                        creation.choices = results.versions;
                        creation.selected = creation
                            .choices
                            .iter()
                            .position(|v| Some(&v.id) == old_choice.as_ref())
                            .or_else(|| creation.choices.iter().position(|v| v.recommended))
                            .or_else(|| (!creation.choices.is_empty()).then_some(0));
                        if let Some(index) = creation.selected {
                            if creation.project.is_some() && index >= INITIAL_PACK_VERSIONS {
                                creation.expanded_versions = true;
                            }
                            creation
                                .choice_scroll
                                .scroll_to_item(index, gpui::ScrollStrategy::Top);
                        } else {
                            creation.message = Some(
                                if creation.source == "custom" {
                                    "No compatible versions for this Minecraft release."
                                } else {
                                    "No installable versions found."
                                }
                                .into(),
                            );
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

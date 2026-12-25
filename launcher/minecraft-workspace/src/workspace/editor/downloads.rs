use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    time::Duration,
};

use gpui::{
    AccessibleAction, Context, Div, Entity, IntoElement, KeyDownEvent, Pixels, Point, PromptLevel,
    Role, ScrollHandle, SharedString, Stateful, Toggled, UniformListScrollHandle, Window, div,
    prelude::*, px, uniform_list,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::super::{creation::PackOptions, view::disabled_control};
use super::{Editor, Page, Section, button, color, primary, with_scrollbar};
use crate::workspace::input::TextInput;

#[derive(Clone, Deserialize)]
struct Project {
    id: String,
    name: String,
    description: String,
    author: String,
    #[serde(default, rename = "logoKey")]
    logo_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Projects {
    projects: Vec<Project>,
    next_offset: Option<i32>,
    #[serde(default, rename = "instanceVersion")]
    instance_version: String,
    #[serde(default, rename = "instanceLoaders")]
    instance_loaders: BTreeSet<String>,
    #[serde(default)]
    missing_loader: bool,
}

#[derive(Deserialize)]
struct VersionChoice {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct VersionChoices {
    versions: Vec<VersionChoice>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Version {
    id: String,
    name: String,
    filename: String,
    release_type: String,
    required_dependencies: usize,
    optional_dependencies: usize,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Dependency {
    pub(super) project_id: String,
    pub(super) version_id: String,
}

#[derive(Deserialize)]
struct Versions {
    versions: Vec<Version>,
    project: ProjectDetails,
}

#[derive(Deserialize)]
struct ProjectDetails {
    body: String,
    archived: bool,
    homepage: String,
    issues: String,
    source: String,
    wiki: String,
    discord: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Installed {
    filename: String,
    backup_path: Option<String>,
    installed_dependencies: usize,
    installed_projects: usize,
    #[serde(default)]
    metadata_warning: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InstallPlan {
    #[serde(default)]
    queued: Vec<PlannedFile>,
    #[serde(default)]
    optional_choices: Vec<OptionalChoice>,
    pub(super) dependencies: Vec<PlannedFile>,
    pub(super) satisfied_dependencies: Vec<PlannedFile>,
    pub(super) manual_dependencies: Vec<Dependency>,
    pub(super) manual_count: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OptionalChoice {
    project_id: String,
    name: String,
    filename: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PlannedFile {
    project_id: String,
    name: String,
    filename: String,
    #[serde(default)]
    release_type: String,
    #[serde(default)]
    required_by: Vec<String>,
}

impl PlannedFile {
    pub(super) fn display(&self) -> String {
        let mut text = format!("{} · {}", self.name, self.filename);
        if !self.required_by.is_empty() {
            text.push_str(&format!(" · Required by {}", self.required_by.join(", ")));
        }
        text
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Identified {
    filename: String,
    sha512: String,
    project_id: String,
    current_version_id: String,
    current_version: String,
    homepage: String,
    dependencies: Vec<Dependency>,
}

const SEARCH_SORTS: [(&str, &str); 5] = [
    ("relevance", "Relevance"),
    ("downloads", "Downloads"),
    ("follows", "Follows"),
    ("newest", "Newest"),
    ("updated", "Last Updated"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SearchMenu {
    Sort,
    Filters,
}

struct ResourceSearchFilters {
    game: Entity<TextInput>,
    category: Entity<TextInput>,
    applied: Value,
}

impl ResourceSearchFilters {
    fn new(cx: &mut Context<Editor>) -> Self {
        let field = |cx: &mut Context<Editor>, label: &'static str, id| {
            cx.new(|cx| {
                TextInput::new("", label, cx)
                    .inline()
                    .accessible_label(label)
                    .accessible_id(id)
            })
        };
        Self {
            game: field(cx, "Minecraft version", "download-filter-game"),
            category: field(cx, "Modrinth category", "download-filter-category"),
            applied: json!({}),
        }
    }

    fn reset(&mut self, cx: &mut Context<Editor>) {
        for field in [&self.game, &self.category] {
            field.update(cx, |input, cx| input.set_value(String::new(), cx));
        }
        self.applied = json!({});
    }
}

#[derive(Default)]
struct ModFilters {
    versions: Option<BTreeSet<String>>,
    loaders: Option<BTreeSet<String>>,
    categories: BTreeSet<String>,
    releases: BTreeSet<String>,
    instance_version: String,
    instance_loaders: BTreeSet<String>,
    show_non_release: bool,
    show_more_loaders: bool,
    client: bool,
    server: bool,
    hide_installed: bool,
    open_source: bool,
}

impl ModFilters {
    fn side(&self) -> &'static str {
        match (self.client, self.server) {
            (true, true) => "both",
            (true, false) => "client",
            (false, true) => "server",
            (false, false) => "",
        }
    }
}

#[derive(Deserialize)]
struct GameFilterOption {
    id: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Clone, Copy)]
enum FilterGroup {
    Loader,
    Category,
    Version,
    Release,
    Disclosure,
}

struct QueuedProject {
    project: Project,
    version: Version,
}

struct QueueReview {
    params: Value,
    reply: Value,
    plan: InstallPlan,
    selected_optional: BTreeSet<String>,
    reviewed_optional: BTreeSet<String>,
    excluded_projects: BTreeSet<String>,
    collapsed: BTreeSet<String>,
}

pub(super) struct DownloadNotice {
    pub(super) title: &'static str,
    pub(super) message: String,
    pub(super) is_error: bool,
}

impl DownloadNotice {
    fn failure(message: String) -> Self {
        Self {
            title: "Download Failed",
            message,
            is_error: true,
        }
    }
}

pub(super) struct Downloads {
    curseforge: bool,
    section: &'static str,
    world: Option<(String, String, String)>,
    search: Entity<TextInput>,
    scroll: ScrollHandle,
    results_scroll: UniformListScrollHandle,
    logos: Entity<super::super::creation::PackLogos>,
    search_task: Option<gpui::Task<()>>,
    projects: Vec<Project>,
    checked_projects: BTreeSet<String>,
    project_menu: Option<(String, Point<Pixels>)>,
    version_picker: Option<String>,
    version_catalogs: BTreeMap<String, Result<Vec<VersionChoice>, String>>,
    loading_versions: BTreeSet<String>,
    chosen_versions: BTreeMap<String, String>,
    version_epoch: u64,
    queue: Vec<QueuedProject>,
    queue_review: Option<QueueReview>,
    query: String,
    sort: &'static str,
    missing_loader: bool,
    pub(super) resume_after_loader: bool,
    menu: Option<SearchMenu>,
    filters: ModFilters,
    filter_options: Option<Result<PackOptions, String>>,
    game_options: Option<Result<Vec<GameFilterOption>, String>>,
    loading_filters: bool,
    saving_exclusions: bool,
    exclusion_error: Option<String>,
    resource_filters: ResourceSearchFilters,
    next_offset: Option<i32>,
    selected: Option<Project>,
    details: Option<ProjectDetails>,
    show_description: bool,
    identified: Option<Identified>,
    versions_requested: bool,
    pub(super) version_popup: bool,
    versions: Vec<Version>,
    busy: bool,
    installing: bool,
    generation: u64,
    pub(super) notice: Option<DownloadNotice>,
}

impl Downloads {
    pub(super) fn new(cx: &mut Context<Editor>) -> Self {
        let search = cx.new(|cx| {
            TextInput::new("", "Search Modrinth", cx)
                .inline()
                .accessible_label("Search Modrinth")
                .accessible_id("download-search-query")
        });
        cx.observe(&search, |editor: &mut Editor, input, cx| {
            if editor.page != Page::Downloads || editor.downloads.curseforge {
                return;
            }
            let input = input.read(cx);
            if input.is_composing() {
                return;
            }
            let query = input.value().trim().to_owned();
            let timer = cx.background_executor().timer(Duration::from_millis(350));
            editor.downloads.search_task = Some(cx.spawn(async move |editor, cx| {
                timer.await;
                let _ = editor.update(cx, |editor, cx| {
                    if editor.page == Page::Downloads
                        && !editor.downloads.curseforge
                        && editor.downloads.query != query
                    {
                        editor.search_downloads(query, 0, cx);
                    }
                });
            }));
        })
        .detach();
        Self {
            section: "mods",
            curseforge: false,
            world: None,
            search,
            scroll: ScrollHandle::new(),
            results_scroll: UniformListScrollHandle::new(),
            logos: super::super::creation::PackLogos::for_downloads(cx),
            search_task: None,
            projects: Vec::new(),
            checked_projects: BTreeSet::new(),
            project_menu: None,
            version_picker: None,
            version_catalogs: BTreeMap::new(),
            loading_versions: BTreeSet::new(),
            chosen_versions: BTreeMap::new(),
            version_epoch: 0,
            queue: Vec::new(),
            queue_review: None,
            query: String::new(),
            sort: "relevance",
            missing_loader: false,
            resume_after_loader: false,
            menu: None,
            filters: ModFilters::default(),
            filter_options: None,
            game_options: None,
            loading_filters: false,
            saving_exclusions: false,
            exclusion_error: None,
            resource_filters: ResourceSearchFilters::new(cx),
            next_offset: None,
            selected: None,
            details: None,
            show_description: false,
            identified: None,
            versions_requested: false,
            version_popup: false,
            versions: Vec::new(),
            busy: false,
            installing: false,
            generation: 0,
            notice: None,
        }
    }

    fn uses_version_picker(&self) -> bool {
        self.section == "mods" || self.section().uses_pack_table()
    }

    pub(super) fn downloading_world_data_packs(&self) -> bool {
        self.world.is_some()
    }

    pub(super) fn section(&self) -> Section {
        match self.section {
            "texturepacks" => Section::TexturePacks,
            "resourcepacks" => Section::ResourcePacks,
            "shaderpacks" => Section::ShaderPacks,
            "datapacks" => Section::DataPacks,
            _ => Section::Mods,
        }
    }

    fn pack_names(&self) -> (&'static str, &'static str, &'static str) {
        match self.section() {
            Section::TexturePacks => ("Texture Pack", "Texture Packs", "Texture packs"),
            Section::ShaderPacks => ("Shader Pack", "Shader Packs", "Shader packs"),
            _ => ("Resource Pack", "Resource Packs", "Resource packs"),
        }
    }

    pub(super) fn title(&self) -> &'static str {
        match self.section {
            "texturepacks" => "Download Texture Packs",
            "resourcepacks" => "Download Resource Packs",
            "shaderpacks" => "Download Shader Packs",
            "datapacks" => "Download Data Packs",
            _ => "Download Mods",
        }
    }
}

impl Editor {
    pub(super) fn browse_downloads(
        &mut self,
        section: &'static str,
        world: Option<(String, String, String)>,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() || self.downloads.installing {
            return;
        }
        if self.downloads.section != section || self.downloads.world != world {
            self.downloads.queue.clear();
        }
        self.downloads.version_popup = false;
        self.downloads.curseforge = false;
        self.downloads.section = section;
        self.downloads.world = world;
        self.downloads.sort = "relevance";
        self.downloads.missing_loader = false;
        self.downloads.resume_after_loader = false;
        self.downloads.menu = None;
        self.downloads.filters = ModFilters::default();
        self.downloads.checked_projects.clear();
        self.downloads.chosen_versions.clear();
        self.reset_inline_version_catalogs();
        self.downloads.filter_options = None;
        self.downloads.resource_filters.reset(cx);
        self.back
            .retain(|page| !matches!(page, Page::DownloadProject | Page::DownloadReview));
        self.downloads.queue_review = None;
        self.downloads
            .search
            .update(cx, |input, cx| input.set_value(String::new(), cx));
        self.downloads.projects.clear();
        self.downloads.busy = false;
        self.select(Page::Downloads, cx);
        self.search_downloads(String::new(), 0, cx);
    }

    pub(super) fn check_download(
        &mut self,
        section: &'static str,
        filename: String,
        cx: &mut Context<Self>,
    ) {
        if !self.available || self.downloads.installing {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let id = self.instance.id.clone();
        self.downloads.curseforge = false;
        if self.downloads.section != section || self.downloads.world.is_some() {
            self.downloads.queue.clear();
        }
        self.downloads.queue_review = None;
        self.downloads.section = section;
        self.downloads.world = None;
        self.downloads.missing_loader = false;
        self.downloads.generation = self.downloads.generation.wrapping_add(1);
        let generation = self.downloads.generation;
        self.downloads.selected = None;
        self.downloads.details = None;
        self.downloads.show_description = false;
        self.downloads.identified = None;
        self.downloads.versions_requested = false;
        self.downloads.versions.clear();
        self.downloads.projects.clear();
        self.downloads.project_menu = None;
        self.downloads.next_offset = None;
        self.downloads.scroll = ScrollHandle::new();
        self.downloads.busy = true;
        self.downloads.notice = None;
        self.downloads.version_popup = section == "mods" && self.page == Page::MODS;
        if self.downloads.version_popup {
            cx.notify();
        } else {
            self.select(Page::Downloads, cx);
        }
        cx.spawn(async move |editor, cx| {
            let result = backend
                .request(
                    "instances.downloads",
                    json!({"instanceId": id, "section": section, "fileId": filename}),
                )
                .await
                .and_then(|value| {
                    serde_json::from_value::<Identified>(value).map_err(|error| error.to_string())
                });
            let _ = editor.update(cx, |editor, cx| {
                let downloads = &mut editor.downloads;
                if downloads.generation != generation {
                    return;
                }
                downloads.busy = false;
                match result {
                    Ok(identified) => {
                        let project = Project {
                            id: identified.project_id.clone(),
                            name: identified.filename.clone(),
                            description: format!(
                                "Installed version: {}",
                                identified.current_version
                            ),
                            author: String::new(),
                            logo_key: None,
                        };
                        downloads.identified = Some(identified);
                        if downloads.version_popup {
                            editor.select_download_project(project, cx);
                            return;
                        }
                        downloads.selected = Some(project);
                        editor.select(Page::DownloadProject, cx);
                    }
                    Err(error) => downloads.notice = Some(DownloadNotice::failure(error)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn resume_mod_downloads_after_loader(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.downloads.resume_after_loader) && self.page == Page::Version {
            self.browse_downloads("mods", None, cx);
        }
    }

    pub(super) fn close_download_menu(&mut self) -> bool {
        let menu = self.downloads.menu.take();
        let project = self.downloads.project_menu.take();
        menu.is_some() || project.is_some()
    }

    fn dismiss_download_menu(&mut self, cx: &mut Context<Self>) {
        self.close_download_menu();
        cx.notify();
    }

    fn search_current_query(&mut self, cx: &mut Context<Self>) {
        let input = self.downloads.search.read(cx);
        if !input.is_composing() {
            self.search_downloads(input.value().trim().to_owned(), 0, cx);
        }
    }

    fn reject_search(&mut self, message: &str, cx: &mut Context<Self>) {
        self.downloads.projects.clear();
        self.downloads.next_offset = None;
        self.downloads.notice = Some(DownloadNotice::failure(message.into()));
        cx.notify();
    }

    fn search_downloads(&mut self, query: String, offset: i32, cx: &mut Context<Self>) {
        if self.downloads.installing || (offset > 0 && self.downloads.busy) || !self.available {
            return;
        }
        if query.len() > 256 {
            self.downloads.generation = self.downloads.generation.wrapping_add(1);
            self.downloads.busy = false;
            self.reject_search("Invalid Modrinth search query or page.", cx);
            return;
        }
        let Some(backend) = self.backend.clone() else {
            self.downloads.notice = Some(DownloadNotice::failure(
                "The Sheep backend is unavailable.".into(),
            ));
            cx.notify();
            return;
        };
        let id = self.instance.id.clone();
        let section = self.downloads.section;
        let world = self.downloads.world.clone();
        let sort = self.downloads.sort;
        let filters = if section == "mods" {
            let state = &self.downloads.filters;
            let mut filters = json!({
                "loaders": state.loaders.as_ref().unwrap_or(&state.instance_loaders),
                "anyLoader": state.loaders.as_ref().is_some_and(BTreeSet::is_empty),
                "categories": state.categories,
                "side": state.side(),
                "openSource": state.open_source,
                "hideInstalled": state.hide_installed,
            });
            if let Some(versions) = &state.versions {
                filters["versions"] = json!(versions);
            }
            filters
        } else {
            self.downloads.resource_filters.applied.clone()
        };
        if offset == 0 {
            self.dismissed_mod_status.clear();
            self.forward
                .retain(|page| !matches!(page, Page::DownloadProject | Page::DownloadReview));
            self.downloads.results_scroll = UniformListScrollHandle::new();
            self.downloads.project_menu = None;
            self.downloads.version_picker = None;
            self.downloads.next_offset = None;
            self.downloads.selected = None;
            self.downloads.details = None;
            self.downloads.show_description = false;
            self.downloads.identified = None;
            self.downloads.versions_requested = false;
        }
        self.downloads.query.clone_from(&query);
        self.downloads.generation = self.downloads.generation.wrapping_add(1);
        let generation = self.downloads.generation;
        self.downloads.busy = true;
        self.downloads.notice = None;
        cx.notify();
        cx.spawn(async move |editor, cx| {
            let result = backend
                .request(
                    "instances.downloads",
                    download_params(json!({"instanceId": id, "section": section, "query": query, "offset": offset, "sort": sort, "filters": filters}), &world),
                )
                .await
                .and_then(|value| {
                    serde_json::from_value::<Projects>(value).map_err(|error| error.to_string())
                });
            let _ = editor.update(cx, |editor, cx| {
                let downloads = &mut editor.downloads;
                if generation != downloads.generation {
                    return;
                }
                downloads.busy = false;
                match result {
                    Ok(data) => {
                        if offset == 0 {
                            downloads.project_menu = None;
                            downloads.projects = data.projects;
                        } else {
                            let mut existing = downloads.projects.iter().map(|p| p.id.clone()).collect::<BTreeSet<_>>();
                            downloads.projects.extend(data.projects.into_iter().filter(|p| existing.insert(p.id.clone())));
                        }
                        downloads.missing_loader = data.missing_loader;
                        downloads.filters.instance_version = data.instance_version;
                        downloads.filters.instance_loaders = data.instance_loaders;
                        downloads.next_offset = data.next_offset;
                    }
                    Err(error) => {
                        if offset == 0 {
                            downloads.projects.clear();
                        }
                        downloads.next_offset = None;
                        downloads.notice = Some(DownloadNotice::failure(error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_download_project(&mut self, project: Project, cx: &mut Context<Self>) {
        if self.downloads.busy {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let id = self.instance.id.clone();
        let section = self.downloads.section;
        let world = self.downloads.world.clone();
        let project_id = project.id.clone();
        let mut params = json!({"instanceId": id, "section": section, "projectId": project_id});
        if section == "mods" && self.page == Page::Downloads {
            params["browseReleases"] = json!(self.downloads.filters.releases);
            params["browseSide"] = json!(self.downloads.filters.side());
        }
        let generation = self.downloads.generation;
        self.downloads.selected = Some(project);
        if self.page == Page::Downloads {
            self.select(Page::DownloadProject, cx);
        }
        self.downloads.details = None;
        self.downloads.show_description = false;
        self.downloads.versions_requested = true;
        self.downloads.versions.clear();
        self.downloads.scroll = ScrollHandle::new();
        self.downloads.busy = true;
        self.downloads.notice = None;
        cx.notify();
        cx.spawn(async move |editor, cx| {
            let result = backend
                .request("instances.downloads", download_params(params, &world))
                .await
                .and_then(|value| {
                    serde_json::from_value::<Versions>(value).map_err(|error| error.to_string())
                });
            let _ = editor.update(cx, |editor, cx| {
                let downloads = &mut editor.downloads;
                if generation != downloads.generation {
                    return;
                }
                downloads.busy = false;
                match result {
                    Ok(data) => {
                        downloads.details = Some(data.project);
                        downloads.versions = data.versions;
                    }
                    Err(error) => downloads.notice = Some(DownloadNotice::failure(error)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_download_queue(
        &mut self,
        project: Project,
        version: Version,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() || self.downloads.busy {
            return;
        }
        let queue = &mut self.downloads.queue;
        if let Some(index) = queue
            .iter()
            .position(|entry| entry.project.id == project.id)
        {
            if queue[index].version.id == version.id {
                queue.remove(index);
            } else {
                queue[index] = QueuedProject { project, version };
            }
        } else if queue.len() < 12 {
            queue.push(QueuedProject { project, version });
        }
        cx.notify();
    }

    fn review_download_queue(&mut self, cx: &mut Context<Self>) {
        let queue: Vec<_> = self
            .downloads
            .queue
            .iter()
            .map(|entry| json!({"projectId": entry.project.id, "versionId": entry.version.id}))
            .collect();
        if !queue.is_empty() {
            self.request_download_review(self.download_queue_params(queue), cx);
        }
    }

    fn download_queue_params(&self, queue: Vec<Value>) -> Value {
        download_params(
            json!({"instanceId": self.instance.id, "section": self.downloads.section, "queue": queue}),
            &self.downloads.world,
        )
    }

    fn report_download_failure(&mut self, error: String) {
        self.downloads.notice = Some(DownloadNotice::failure(error));
    }

    pub(super) fn download_dialog_active(&self) -> bool {
        matches!(
            self.page,
            Page::Downloads | Page::DownloadProject | Page::DownloadReview
        ) || self.downloads.version_popup
    }

    pub(super) fn go_to_download_loader(&mut self, cx: &mut Context<Self>) {
        self.downloads.resume_after_loader = true;
        self.select(Page::Version, cx);
    }

    pub(super) fn download_notification_messages(
        &self,
    ) -> Vec<super::super::notification::Notification> {
        use super::super::notification::Notification;
        let state = &self.downloads;
        if let Some(notice) = state.notice.as_ref().filter(|_| {
            self.download_dialog_active()
                || self.page == Page::MODS
                || (state.section().uses_pack_table() && self.page == Page::Files(state.section()))
        }) {
            return vec![if notice.is_error {
                Notification::new("download-status", notice.message.clone())
            } else {
                Notification::status("download-status", notice.message.clone())
            }];
        }
        if !self.download_dialog_active() || state.busy || state.curseforge {
            return Vec::new();
        }
        let message = if state.missing_loader && self.page == Page::Downloads {
            Some((
                "download-missing-loader",
                "Install a compatible mod loader to browse Modrinth mods.",
            ))
        } else if state.versions_requested
            && state.versions.is_empty()
            && self.page != Page::Downloads
        {
            Some((
                "download-results-status",
                "No compatible downloadable versions match your update channels.",
            ))
        } else {
            None
        };
        message
            .into_iter()
            .map(|(id, text)| Notification::status(id, super::translate(text)))
            .collect()
    }

    fn request_download_review(&mut self, params: Value, cx: &mut Context<Self>) {
        if !self.editable() || self.downloads.busy {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let generation = self.downloads.generation;
        let page = self.page;
        self.downloads.busy = true;
        self.downloads.notice = None;
        cx.notify();
        cx.spawn(async move |editor, cx| {
            let result = backend.request("instances.downloads", params.clone()).await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.downloads.generation != generation {
                    return;
                }
                editor.downloads.busy = false;
                if editor.page != page || editor.downloads.curseforge {
                    cx.notify();
                    return;
                }
                match result.and_then(|reply| {
                    let reviewed_optional: BTreeSet<String> = params
                        .get("optionalProjects")
                        .and_then(|value| serde_json::from_value(value.clone()).ok())
                        .unwrap_or_default();
                    serde_json::from_value::<InstallPlan>(reply.clone())
                        .map(|plan| QueueReview {
                            params,
                            reply,
                            plan,
                            selected_optional: reviewed_optional.clone(),
                            reviewed_optional,
                            excluded_projects: BTreeSet::new(),
                            collapsed: editor
                                .downloads
                                .queue_review
                                .as_ref()
                                .map_or_else(BTreeSet::new, |review| review.collapsed.clone()),
                        })
                        .map_err(|error| error.to_string())
                }) {
                    Ok(review) => {
                        editor.downloads.queue_review = Some(review);
                        if !editor.reviewing_selected_downloads() {
                            editor.select(Page::DownloadReview, cx);
                        }
                    }
                    Err(error) => editor.report_download_failure(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_optional_choices(&mut self, cx: &mut Context<Self>) {
        if let Some(review) = &self.downloads.queue_review {
            let mut params = review.params.clone();
            params["optionalProjects"] = json!(review.selected_optional);
            self.request_download_review(params, cx);
        }
    }

    fn install_checked_downloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(review), Some(backend)) = (&self.downloads.queue_review, self.backend.clone())
        else {
            return;
        };
        let mut params = review.params.clone();
        let Some(queue) = params["queue"].as_array_mut() else {
            return;
        };
        let excluded = review.excluded_projects.clone();
        queue.retain(|entry| {
            entry["projectId"]
                .as_str()
                .is_some_and(|id| !excluded.contains(id))
        });
        if queue.is_empty() {
            return;
        }
        let optional: Vec<_> = review.selected_optional.difference(&excluded).collect();
        params["optionalProjects"] = json!(optional);
        let generation = self.downloads.generation;
        self.downloads.busy = true;
        self.downloads.notice = None;
        cx.notify();
        cx.spawn_in(window, async move |editor, cx| {
            let result = backend.request("instances.downloads", params.clone()).await.and_then(|reply| {
                let plan = serde_json::from_value::<InstallPlan>(reply.clone()).map_err(|error| error.to_string())?;
                if let Some(file) = plan.dependencies.iter().find(|file| excluded.contains(&file.project_id)) {
                    return Err(format!(
                        "{} is required by a checked mod. Check it again or uncheck the mod that requires it.",
                        file.name,
                    ));
                }
                Ok(reply)
            });
            let _ = cx.update(|window, cx| {
                editor.update(cx, |editor, cx| {
                    if editor.downloads.generation != generation {
                        return;
                    }
                    editor.downloads.busy = false;
                    if !editor.reviewing_selected_downloads() {
                        cx.notify();
                        return;
                    }
                    match result {
                        Ok(plan) => {
                            editor.close_mod_popup(window, cx);
                            editor.install_download(params, Some(plan), cx);
                        }
                        Err(error) => {
                            editor.report_download_failure(error);
                            cx.notify();
                        }
                    }
                })
            });
        }).detach();
    }

    fn submit_download_queue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editable() || self.downloads.busy {
            return;
        }
        if self.reviewing_selected_downloads()
            && self.downloads.queue_review.as_ref().is_some_and(|review| {
                !review.excluded_projects.is_empty()
                    || review.selected_optional != review.reviewed_optional
            })
        {
            self.install_checked_downloads(window, cx);
            return;
        }
        let Some(review) = self.downloads.queue_review.take() else {
            return;
        };
        if !review.excluded_projects.is_empty()
            || review.selected_optional != review.reviewed_optional
        {
            self.downloads.queue_review = Some(review);
            return;
        }
        if self.page == Page::DownloadReview {
            self.navigate_history(false, window, cx);
            self.forward.retain(|page| *page != Page::DownloadReview);
        } else {
            self.close_mod_popup(window, cx);
        }
        self.install_download(review.params, Some(review.reply), cx);
    }

    fn confirm_download(
        &mut self,
        project: String,
        version: Version,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() || self.downloads.busy {
            return;
        }
        if self.downloads.identified.is_none() && version.optional_dependencies > 0 {
            let queue = vec![json!({"projectId": project, "versionId": version.id})];
            self.request_download_review(self.download_queue_params(queue), cx);
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let mut params = download_params(
            json!({
                "instanceId": self.instance.id,
                "section": self.downloads.section,
                "projectId": project,
                "versionId": version.id,
            }),
            &self.downloads.world,
        );
        let replacement = self.downloads.identified.is_some();
        if let Some(source) = &self.downloads.identified {
            params["source"] = json!({"filename": source.filename, "sha512": source.sha512});
        }
        if version.required_dependencies == 0 && !replacement {
            self.install_download(params, None, cx);
            return;
        }

        self.downloads.busy = true;
        self.downloads.notice = None;
        let generation = self.downloads.generation;
        cx.notify();
        cx.spawn_in(window, async move |editor, cx| {
            let result = backend.request("instances.downloads", params.clone()).await;
            let prompt = cx.update(|window, app| {
                editor.update(app, |editor, cx| {
                    if editor.downloads.generation != generation {
                        return None;
                    }
                    editor.downloads.busy = false;
                    cx.notify();
                    if !editor.current_download_project(&project, generation) {
                        return None;
                    }
                    let (value, plan) = match result.and_then(|value| {
                        let plan = serde_json::from_value::<InstallPlan>(value.clone())
                            .map_err(|error| error.to_string())?;
                        Ok((value, plan))
                    }) {
                        Ok(plan) => plan,
                        Err(error) => {
                            editor.report_download_failure(error);
                            return None;
                        }
                    };
                    if !replacement
                        && plan.dependencies.is_empty()
                        && plan.satisfied_dependencies.is_empty()
                        && plan.manual_count == 0
                    {
                        editor.install_download(params.clone(), Some(value), cx);
                        return None;
                    }
                    let (title, details, confirm) = installation_prompt(&plan, replacement);
                    Some((
                        window.prompt(
                            PromptLevel::Warning,
                            title,
                            Some(&details),
                            &[confirm, "Cancel"],
                            cx,
                        ),
                        value,
                    ))
                })
            });
            if let Ok(Ok(Some((prompt, plan)))) = prompt
                && prompt.await == Ok(0)
            {
                let _ = cx.update(|_, app| {
                    editor.update(app, |editor, cx| {
                        if editor.current_download_project(&project, generation) {
                            editor.install_download(params, Some(plan), cx);
                        }
                    })
                });
            }
        })
        .detach();
    }

    pub(super) fn close_mod_version_popup(&mut self) -> bool {
        if self.downloads.version_popup && self.downloads.installing {
            return false;
        }
        if std::mem::take(&mut self.downloads.version_popup) {
            self.downloads.generation = self.downloads.generation.wrapping_add(1);
            self.downloads.busy = false;
        }
        true
    }

    pub(super) fn mod_version_popup_busy(&self) -> bool {
        self.downloads.version_popup && self.downloads.installing
    }

    pub(super) fn mod_version_popup_body(&self, cx: &Context<Self>) -> Div {
        let state = &self.downloads;
        if state.selected.is_some() {
            return self.download_panel(cx);
        }
        div().flex_1()
    }

    fn current_download_project(&self, project: &str, generation: u64) -> bool {
        (self.page == Page::DownloadProject || self.downloads.version_popup)
            && self.downloads.generation == generation
            && self
                .downloads
                .selected
                .as_ref()
                .is_some_and(|item| item.id == project)
    }

    fn install_download(&mut self, mut params: Value, plan: Option<Value>, cx: &mut Context<Self>) {
        if !self.editable() || self.downloads.busy {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let queued = params.get("queue").and_then(Value::as_array).cloned();
        params["action"] = json!(if queued.is_some() {
            "installQueue"
        } else if params.get("source").is_some() {
            "replace"
        } else {
            "install"
        });
        if let Some(plan) = plan {
            params["confirmedPlan"] = plan;
        }
        self.downloads.busy = true;
        self.downloads.installing = true;
        self.downloads.notice = None;
        cx.notify();
        cx.spawn(async move |editor, cx| {
            let result = backend
                .request("instances.downloads.update", params)
                .await
                .and_then(|value| {
                    serde_json::from_value::<Installed>(value).map_err(|error| error.to_string())
                });
            let _ = editor.update(cx, |editor, cx| {
                editor.downloads.busy = false;
                editor.downloads.installing = false;
                match result {
                    Ok(installed) => {
                        let section = editor.downloads.section();
                        let mut notice = if let Some(backup) = installed.backup_path {
                            editor.downloads.identified = None;
                            editor.downloads.selected = None;
                            editor.downloads.versions.clear();
                            format!("Replaced {}. Backup: {backup}", installed.filename)
                        } else if let Some(queued) = queued {
                            for entry in &queued {
                                if let Some(id) = entry["projectId"].as_str() {
                                    editor.downloads.checked_projects.remove(id);
                                }
                            }
                            editor.downloads.queue.retain(|entry| {
                                !queued.iter().any(|item| {
                                    item["projectId"].as_str() == Some(entry.project.id.as_str())
                                        && item["versionId"].as_str()
                                            == Some(entry.version.id.as_str())
                                })
                            });
                            if section.is_mod() {
                                let count = installed.installed_projects;
                                let noun = if count == 1 { "mod" } else { "mods" };
                                format!("Installed {count} {noun}.")
                            } else if section.uses_pack_table() {
                                let count = installed.installed_projects;
                                let (singular, plural, _) = editor.downloads.pack_names();
                                let noun =
                                    if count == 1 { singular } else { plural }.to_lowercase();
                                format!("Installed {count} {noun}.")
                            } else if installed.installed_projects == 1 {
                                "Installed 1 queued project.".into()
                            } else {
                                format!(
                                    "Installed {} queued projects.",
                                    installed.installed_projects
                                )
                            }
                        } else {
                            format!("Installed {}.", installed.filename)
                        };
                        if installed.installed_dependencies > 0 {
                            let count = installed.installed_dependencies;
                            let noun = if count == 1 {
                                "dependency"
                            } else {
                                "dependencies"
                            };
                            notice.push_str(&format!(" Installed {count} required {noun}."));
                        }
                        if installed.metadata_warning {
                            notice.push_str(" Some compatibility metadata could not be saved.");
                        }
                        editor.rediscover(cx);
                        if section.is_mod() {
                            editor.close_mod_version_popup();
                            editor.select(Page::MODS, cx);
                        } else if (section.uses_pack_table() && editor.page == Page::Downloads)
                            || editor.page == Page::Files(section)
                        {
                            editor.select(Page::Files(section), cx);
                        }
                        editor.downloads.notice = Some(DownloadNotice {
                            title: if installed.metadata_warning {
                                "Installed with Warnings"
                            } else {
                                "Download Complete"
                            },
                            message: notice,
                            is_error: false,
                        });
                    }
                    Err(error) => editor.report_download_failure(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn update_visible_downloads(&mut self, handle: &ScrollHandle, cx: &mut Context<Self>) {
        let state = &self.downloads;
        if self.page != Page::Downloads || state.curseforge {
            return;
        }
        let length = state.projects.len();
        let position = f32::from(-handle.offset().y).max(0.);
        let height = f32::from(handle.bounds().size.height);
        let row_height = f32::from(super::super::table::row_size(cx, 48., 42.)) + 1.;
        let start = ((position / row_height) as usize).min(length);
        let end = (((position + height) / row_height).ceil() as usize).min(length);
        if let Some(backend) = self.backend.clone() {
            state.logos.update(cx, |logos, cx| {
                logos.show(
                    &state.projects,
                    |project| project.logo_key.as_ref(),
                    start..end,
                    backend,
                    cx,
                );
            });
        }
        if !state.busy
            && state.search.read(cx).value().trim() == state.query
            && handle.max_offset().y + handle.offset().y <= px(120.)
            && let Some(offset) = state.next_offset
        {
            self.search_downloads(state.query.clone(), offset, cx);
        }
    }

    fn download_sort_menu(&self, cx: &Context<Self>) -> Div {
        use super::super::view::add::{dropdown_menu, dropdown_trigger, menu_choice};
        let state = &self.downloads;
        let open = state.menu == Some(SearchMenu::Sort);
        let label = SEARCH_SORTS
            .iter()
            .find(|(key, _)| *key == state.sort)
            .map_or("Relevance", |(_, label)| *label);
        let trigger = download_control(
            dropdown_trigger("download-sort", "Sort by".into(), label.into(), open)
                .focusable()
                .tab_stop(true)
                .cursor_pointer(),
            "download-sort",
            true,
            cx,
            move |editor, _, cx| {
                editor.downloads.menu = (!open).then_some(SearchMenu::Sort);
                cx.notify();
            },
        );
        dropdown_menu(
            trigger,
            open.then(|| {
                div().children(SEARCH_SORTS.map(|(key, label)| {
                    let id = format!("download-sort/{key}");
                    download_control(
                        menu_choice(id.clone(), label.into(), state.sort == key)
                            .aria_selected(state.sort == key),
                        id,
                        true,
                        cx,
                        move |editor, _, cx| {
                            editor.downloads.sort = key;
                            editor.dismiss_download_menu(cx);
                            editor.search_current_query(cx);
                        },
                    )
                }))
            }),
            172.,
            cx,
            Self::dismiss_download_menu,
        )
    }

    fn load_mod_filter_options(&mut self, cx: &mut Context<Self>) {
        if self.downloads.loading_filters {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        self.downloads.loading_filters = true;
        cx.spawn(async move |editor, cx| {
            let options = backend
                .request(
                    "packs.filterOptions",
                    json!({"provider":"modrinth", "projectType":"mod"}),
                )
                .await
                .and_then(|value| {
                    serde_json::from_value::<PackOptions>(value).map_err(|e| e.to_string())
                });
            let versions =
                backend
                    .request("versions.list", json!({}))
                    .await
                    .and_then(|mut value| {
                        serde_json::from_value::<Vec<GameFilterOption>>(value["versions"].take())
                            .map_err(|e| e.to_string())
                    });
            let _ = editor.update(cx, |editor, cx| {
                editor.downloads.loading_filters = false;
                editor.downloads.filter_options = Some(options);
                editor.downloads.game_options = Some(versions);
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_mod_exclusion(&mut self, key: &str, cx: &mut Context<Self>) {
        let (Some(backend), Some(Ok(options))) =
            (self.backend.clone(), &self.downloads.filter_options)
        else {
            return;
        };
        if self.downloads.saving_exclusions {
            return;
        }
        let mut selected = options.exclude_disclosure_types.clone();
        if !selected.remove(key) {
            selected.insert(key.to_owned());
        }
        self.downloads.saving_exclusions = true;
        self.downloads.exclusion_error = None;
        cx.notify();
        cx.spawn(async move |editor, cx| {
            let result = backend
                .request(
                    "packs.setDisclosureFilter",
                    json!({"excludeDisclosureTypes":selected}),
                )
                .await;
            let _ = editor.update(cx, |editor, cx| {
                editor.downloads.saving_exclusions = false;
                match result {
                    Ok(_) => {
                        if let Some(Ok(options)) = &mut editor.downloads.filter_options {
                            options.exclude_disclosure_types = selected;
                        }
                        if editor.page == Page::Downloads {
                            editor.search_current_query(cx);
                        }
                    }
                    Err(error) => editor.downloads.exclusion_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn mod_filter_choice(
        &self,
        group: FilterGroup,
        key: &str,
        label: &str,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let state = &self.downloads;
        let filters = &state.filters;
        let (prefix, checked) = match group {
            FilterGroup::Loader => (
                "loader",
                filters
                    .loaders
                    .as_ref()
                    .unwrap_or(&filters.instance_loaders)
                    .contains(key),
            ),
            FilterGroup::Category => ("category", filters.categories.contains(key)),
            FilterGroup::Version => (
                "version",
                filters
                    .versions
                    .as_ref()
                    .map_or(key == filters.instance_version, |items| items.contains(key)),
            ),
            FilterGroup::Release => ("release", filters.releases.contains(key)),
            FilterGroup::Disclosure => (
                "disclosure",
                state
                    .filter_options
                    .as_ref()
                    .and_then(|o| o.as_ref().ok())
                    .is_some_and(|options| options.exclude_disclosure_types.contains(key)),
            ),
        };
        let id = format!("download-filter/{prefix}/{key}");
        let key = key.to_owned();
        let enabled = !matches!(group, FilterGroup::Disclosure) || !state.saving_exclusions;
        download_control(
            filter_checkbox(&id, label, checked, enabled),
            id,
            enabled,
            cx,
            move |editor, _, cx| {
                let state = &mut editor.downloads.filters;
                let selected = match group {
                    FilterGroup::Loader => state
                        .loaders
                        .get_or_insert_with(|| state.instance_loaders.clone()),
                    FilterGroup::Category => &mut state.categories,
                    FilterGroup::Version => state
                        .versions
                        .get_or_insert_with(|| [state.instance_version.clone()].into()),
                    FilterGroup::Release => &mut state.releases,
                    FilterGroup::Disclosure => {
                        editor.toggle_mod_exclusion(&key, cx);
                        return;
                    }
                };
                if !selected.remove(&key) {
                    selected.insert(key.clone());
                }
                if matches!(
                    group,
                    FilterGroup::Release | FilterGroup::Loader | FilterGroup::Version
                ) {
                    editor.reset_inline_version_catalogs();
                }
                if matches!(group, FilterGroup::Release) {
                    cx.notify();
                } else {
                    editor.search_current_query(cx);
                }
            },
        )
    }

    fn apply_resource_search_filters(&mut self, reset: bool, cx: &mut Context<Self>) {
        let fields = &mut self.downloads.resource_filters;
        if self.downloads.busy
            || fields.game.read(cx).is_composing()
            || fields.category.read(cx).is_composing()
        {
            return;
        }
        if reset {
            fields.reset(cx);
        } else {
            let game = fields.game.read(cx).value().trim();
            let category = fields.category.read(cx).value().trim();
            if game.len() > 64 || category.len() > 64 {
                self.reject_search("Use at most 64 bytes per search filter.", cx);
                return;
            }
            fields.applied = json!({"gameVersion": game, "category": category});
        }
        self.search_current_query(cx);
    }

    fn download_filter_menu(&self, cx: &Context<Self>) -> Div {
        use super::super::view::add::{dropdown_menu, dropdown_trigger};
        let state = &self.downloads;
        let filters = &state.filters;
        let open = state.menu == Some(SearchMenu::Filters);
        let is_mod = state.section == "mods";
        let trigger = download_control(
            dropdown_trigger("download-filters", "Filters".into(), "Filters".into(), open)
                .focusable()
                .tab_stop(true)
                .cursor_pointer(),
            "download-filters",
            true,
            cx,
            move |editor, _, cx| {
                editor.downloads.menu = (!open).then_some(SearchMenu::Filters);
                if !open && is_mod && editor.downloads.filter_options.is_none() {
                    editor.load_mod_filter_options(cx);
                }
                cx.notify();
            },
        );
        let menu = open.then(|| {
            let heading = |label| download_hint(label).px_2().pt_2();
            let toggle = |id: &'static str,
                          label: &'static str,
                          checked,
                          set: fn(&mut ModFilters) -> &mut bool,
                          search| {
                download_control(
                    filter_checkbox(id, label, checked, true),
                    id,
                    true,
                    cx,
                    move |editor, _, cx| {
                        let value = set(&mut editor.downloads.filters);
                        *value = !*value;
                        if matches!(id, "download-filter-client" | "download-filter-server") {
                            editor.reset_inline_version_catalogs();
                        }
                        if search {
                            editor.search_current_query(cx);
                        } else {
                            cx.notify();
                        }
                    },
                )
            };
            let mut panel = div()
                .id("download-filter-panel")
                .accessibility_id("download-filter-panel")
                .role(Role::Group)
                .aria_label("Search filters")
                .when(state.loading_filters, |panel| {
                    panel.a11y_synthetic_children(|tree| tree.parent_node().set_busy())
                })
                .max_h(px(460.))
                .overflow_y_scroll();
            if !is_mod {
                use super::super::preferences::shell::search_field;
                let enabled = !state.busy;
                return div().child(
                    panel
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_2()
                        .child(search_field(state.resource_filters.game.clone()))
                        .child(search_field(state.resource_filters.category.clone()))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(download_control(
                                    button("download-filter-apply", "Apply Filters", enabled),
                                    "download-filter-apply",
                                    enabled,
                                    cx,
                                    |editor, _, cx| editor.apply_resource_search_filters(false, cx),
                                ))
                                .child(download_control(
                                    button("download-filter-reset", "Reset Filters", enabled),
                                    "download-filter-reset",
                                    enabled,
                                    cx,
                                    |editor, _, cx| editor.apply_resource_search_filters(true, cx),
                                )),
                        ),
                );
            }
            panel = panel
                .child(heading("Environments"))
                .child(toggle(
                    "download-filter-client",
                    "Client",
                    filters.client,
                    |f| &mut f.client,
                    true,
                ))
                .child(toggle(
                    "download-filter-server",
                    "Server",
                    filters.server,
                    |f| &mut f.server,
                    true,
                ))
                .child(toggle(
                    "download-filter-hide-installed",
                    "Hide installed items",
                    filters.hide_installed,
                    |f| &mut f.hide_installed,
                    true,
                ))
                .child(toggle(
                    "download-filter-open-source",
                    "Open source only",
                    filters.open_source,
                    |f| &mut f.open_source,
                    true,
                ))
                .child(heading("Release type"))
                .children(
                    [
                        ("release", "Release"),
                        ("beta", "Beta"),
                        ("alpha", "Alpha"),
                        ("unknown", "Unknown"),
                    ]
                    .map(|(id, name)| self.mod_filter_choice(FilterGroup::Release, id, name, cx)),
                );
            if let Some(Ok(options)) = &state.filter_options {
                panel = panel
                    .child(heading("Loaders"))
                    .children(
                        options
                            .loaders
                            .iter()
                            .filter(|option| {
                                filters.show_more_loaders
                                    || !option.more
                                    || filters
                                        .loaders
                                        .as_ref()
                                        .unwrap_or(&filters.instance_loaders)
                                        .contains(&option.id)
                            })
                            .map(|option| {
                                self.mod_filter_choice(
                                    FilterGroup::Loader,
                                    &option.id,
                                    &option.name,
                                    cx,
                                )
                            }),
                    )
                    .when(options.loaders.iter().any(|option| option.more), |panel| {
                        panel.child(toggle(
                            "download-filter-more-loaders",
                            "Show More Loaders",
                            filters.show_more_loaders,
                            |f| &mut f.show_more_loaders,
                            false,
                        ))
                    })
                    .child(heading("Categories"))
                    .children(options.categories.iter().map(|option| {
                        self.mod_filter_choice(FilterGroup::Category, &option.id, &option.name, cx)
                    }))
                    .child(heading("Advanced exclusions"))
                    .children(options.disclosure_types.iter().map(|option| {
                        self.mod_filter_choice(
                            FilterGroup::Disclosure,
                            &option.id,
                            &option.name,
                            cx,
                        )
                    }))
                    .when_some(state.exclusion_error.clone(), |panel, error| {
                        panel.child(download_hint(error))
                    });
            }
            if let Some(Ok(versions)) = &state.game_options {
                panel = panel
                    .child(heading("Versions"))
                    .child(toggle(
                        "download-filter-non-release",
                        "Allow selecting non-release versions",
                        filters.show_non_release,
                        |f| &mut f.show_non_release,
                        false,
                    ))
                    .children(
                        versions
                            .iter()
                            .filter(|version| {
                                filters.show_non_release
                                    || version.kind == "release"
                                    || version.id == filters.instance_version
                                    || filters
                                        .versions
                                        .as_ref()
                                        .is_some_and(|versions| versions.contains(&version.id))
                            })
                            .map(|version| {
                                self.mod_filter_choice(
                                    FilterGroup::Version,
                                    &version.id,
                                    &version.id,
                                    cx,
                                )
                            }),
                    );
            }
            if matches!(state.filter_options, Some(Err(_)))
                || matches!(state.game_options, Some(Err(_)))
            {
                panel = panel.child(download_control(
                    button(
                        "download-filter-retry",
                        "Retry loading options",
                        !state.loading_filters,
                    ),
                    "download-filter-retry",
                    !state.loading_filters,
                    cx,
                    |editor, _, cx| editor.load_mod_filter_options(cx),
                ));
            }
            div().child(panel)
        });
        dropdown_menu(trigger, menu, 272., cx, Self::dismiss_download_menu)
    }

    fn download_project_checkbox(&self, project: Option<&Project>, cx: &Context<Self>) -> Div {
        let state = &self.downloads;
        let (id, label, checked) = if let Some(project) = project {
            (
                format!("download-project-select/{}", project.id),
                format!("Select {}", project.name),
                if state.checked_projects.contains(&project.id) {
                    Toggled::True
                } else {
                    Toggled::False
                },
            )
        } else {
            let count = state
                .projects
                .iter()
                .filter(|project| state.checked_projects.contains(&project.id))
                .count();
            let checked = if count == 0 {
                Toggled::False
            } else if count == state.projects.len() {
                Toggled::True
            } else {
                Toggled::Mixed
            };
            (
                "download-project-select-all".to_owned(),
                "Select all loaded projects".to_owned(),
                checked,
            )
        };
        let project_id = project.map(|project| project.id.clone());
        let enabled = !state.projects.is_empty() && (!state.busy || state.next_offset.is_some());
        div().w(px(24.)).flex_none().child(download_control(
            super::content::resource_checkbox(&id, checked, enabled).aria_label(label),
            id,
            enabled,
            cx,
            move |editor, _, cx| {
                let state = &mut editor.downloads;
                if let Some(id) = &project_id {
                    if !state.checked_projects.remove(id) {
                        state.checked_projects.insert(id.clone());
                    }
                } else if state
                    .projects
                    .iter()
                    .all(|project| state.checked_projects.contains(&project.id))
                {
                    for project in &state.projects {
                        state.checked_projects.remove(&project.id);
                    }
                } else {
                    state
                        .checked_projects
                        .extend(state.projects.iter().map(|project| project.id.clone()));
                }
                cx.notify();
            },
        ))
    }

    fn open_download_project_menu(
        &mut self,
        id: &str,
        point: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.downloads.menu = None;
        self.downloads.project_menu = Some((id.to_owned(), point));
        cx.notify();
    }

    fn download_project_menu_handlers(
        &self,
        row: Stateful<Div>,
        id: String,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let anchor = Rc::new(Cell::new(Point::default()));
        let track = anchor.clone();
        let keyboard_anchor = anchor.clone();
        let click_id = id.clone();
        let keyboard_id = id.clone();
        let editor = cx.weak_entity();
        row.focusable()
            .tab_stop(false)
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
                    editor.open_download_project_menu(&click_id, event.position(), cx);
                    cx.stop_propagation();
                }
            }))
            .on_key_down(
                cx.listener(move |editor, event: &KeyDownEvent, window, cx| {
                    let key = &event.keystroke;
                    if !event.is_held
                        && key.key == "f10"
                        && key.modifiers.shift
                        && !key.modifiers.platform
                        && !key.modifiers.alt
                        && !key.modifiers.control
                    {
                        editor.open_download_project_menu(&keyboard_id, keyboard_anchor.get(), cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }),
            )
            .on_a11y_action(AccessibleAction::ShowContextMenu, move |_, _, cx| {
                let _ = editor.update(cx, |editor, cx| {
                    editor.open_download_project_menu(&id, anchor.get(), cx)
                });
            })
    }

    pub(super) fn download_project_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let state = &self.downloads;
        let (id, position) = state.project_menu.as_ref()?;
        let project = state.projects.iter().find(|project| &project.id == id)?;
        let kind = match state.section {
            "resourcepacks" | "texturepacks" => "resourcepack",
            "shaderpacks" => "shader",
            "datapacks" => "datapack",
            _ => "mod",
        };
        let mut url = url::Url::parse("https://modrinth.com").ok()?;
        url.path_segments_mut().ok()?.extend([kind, id.as_str()]);
        let action_id = "download-project-open-modrinth";
        let label = "Open in Modrinth…";
        use super::super::view::context_menu;
        let item = context_menu::row(action_id, label, true).child(label);
        let project_id = project.id.clone();
        let checked = state.checked_projects.contains(id);
        let selection_id = if checked {
            "download-project-deselect"
        } else {
            "download-project-select"
        };
        let selection_label = if checked { "Deselect" } else { "Select" };
        let popup = context_menu::surface(
            "download-project-menu",
            "download-project-menu",
            format!("Actions for {}", project.name),
            212.,
        )
        .on_mouse_down_out(cx.listener(|editor, _, _, cx| editor.dismiss_download_menu(cx)))
        .when(state.uses_version_picker(), |menu| {
            menu.child(download_control(
                context_menu::row(selection_id, selection_label, true).child(selection_label),
                selection_id,
                true,
                cx,
                move |editor, _, cx| {
                    if checked {
                        editor.downloads.checked_projects.remove(&project_id);
                    } else {
                        editor.downloads.checked_projects.insert(project_id.clone());
                    }
                    editor.dismiss_download_menu(cx);
                },
            ))
        })
        .child(download_control(
            item,
            action_id,
            true,
            cx,
            move |editor, _, cx| {
                editor.dismiss_download_menu(cx);
                cx.open_url(url.as_str());
            },
        ));
        Some(context_menu::at(*position, popup))
    }

    fn reset_inline_version_catalogs(&mut self) {
        let state = &mut self.downloads;
        state.version_epoch = state.version_epoch.wrapping_add(1);
        state.version_picker = None;
        state.version_catalogs.clear();
        state.loading_versions.clear();
        state.chosen_versions.clear();
    }

    fn inline_version_params(&self, id: &str) -> Value {
        let mut params = json!({
            "instanceId": self.instance.id,
            "section": self.downloads.section,
            "projectId": id,
            "versionsOnly": true,
        });
        if self.downloads.section == "mods" {
            params["browseReleases"] = json!(self.downloads.filters.releases);
            params["browseSide"] = json!(self.downloads.filters.side());
        }
        params
    }

    fn load_inline_versions(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(backend) = self.backend.clone() else {
            return;
        };
        if !self.downloads.loading_versions.insert(id.clone()) {
            return;
        }
        let params = self.inline_version_params(&id);
        let epoch = self.downloads.version_epoch;
        cx.spawn(async move |editor, cx| {
            let result = backend
                .request("instances.downloads", params)
                .await
                .and_then(|value| {
                    serde_json::from_value::<VersionChoices>(value)
                        .map(|data| data.versions)
                        .map_err(|error| error.to_string())
                });
            let _ = editor.update(cx, |editor, cx| {
                let state = &mut editor.downloads;
                if state.version_epoch == epoch {
                    state.loading_versions.remove(&id);
                    state.version_catalogs.insert(id, result);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn close_download_version_picker(&mut self) {
        self.downloads.version_picker = None;
    }

    pub(super) fn download_version_picker_body(&self, cx: &Context<Self>) -> Option<Div> {
        use super::super::view::add::menu_choice;

        let state = &self.downloads;
        let project_id = state.version_picker.as_ref()?;
        let project = state
            .projects
            .iter()
            .find(|project| &project.id == project_id)?;
        let chosen = state.chosen_versions.get(project_id);
        let mut list = div()
            .id("download-version-options")
            .accessibility_id("download-version-options")
            .role(Role::List)
            .aria_label("Compatible versions")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        if state.loading_versions.contains(project_id) {
            list = list.child(
                crate::workspace::view::loading::centered_loading(
                    "download-versions-loading",
                    crate::workspace::preferences::translate("Loading versions…"),
                    cx,
                )
                .min_h(px(64.)),
            );
        } else {
            match state.version_catalogs.get(project_id) {
                Some(Ok(versions)) if !versions.is_empty() => {
                    list = list.children(versions.iter().map(|version| {
                        let selected = chosen.is_some_and(|id| id == &version.id);
                        let id = format!("download-version/{project_id}/{}", version.id);
                        let project_id = project_id.clone();
                        let version_id = version.id.clone();
                        download_control(
                            menu_choice(id.clone(), version.name.clone().into(), selected)
                                .aria_selected(selected)
                                .px(px(10.))
                                .py(px(6.)),
                            id,
                            true,
                            cx,
                            move |editor, window, cx| {
                                editor
                                    .downloads
                                    .chosen_versions
                                    .insert(project_id.clone(), version_id.clone());
                                if editor.downloads.section().uses_pack_table() {
                                    editor.downloads.checked_projects.insert(project_id.clone());
                                }
                                editor.close_mod_popup(window, cx);
                            },
                        )
                    }));
                }
                Some(Err(error)) => {
                    let project_id = project_id.clone();
                    list = list
                        .child(download_hint(error.clone()).p_2())
                        .child(download_control(
                            button("download-versions-retry", "Retry", true),
                            "download-versions-retry",
                            true,
                            cx,
                            move |editor, _, cx| {
                                editor.load_inline_versions(project_id.clone(), cx);
                                cx.notify();
                            },
                        ));
                }
                _ => list = list.child(download_hint("No compatible versions").p_2()),
            }
        }
        Some(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap_2()
                .child(download_hint(project.name.clone()))
                .child(list)
                .child(div().flex().justify_end().child(download_control(
                    button("download-version-close", "Close", true),
                    "download-version-close",
                    true,
                    cx,
                    |editor, window, cx| editor.close_mod_popup(window, cx),
                ))),
        )
    }

    fn selected_version_label<'a>(&'a self, project: &Project) -> Option<&'a str> {
        let state = &self.downloads;
        let chosen = state.chosen_versions.get(&project.id)?;
        state
            .version_catalogs
            .get(&project.id)?
            .as_ref()
            .ok()?
            .iter()
            .find(|version| &version.id == chosen)
            .map(|version| version.name.as_str())
    }

    fn choose_download_version_button(
        &self,
        project: &Project,
        enabled: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id = format!("download-version/{}", project.id);
        let project_id = project.id.clone();
        download_control(
            button(id.clone(), "Choose Version…", enabled)
                .aria_label(format!("Choose Version for {}", project.name)),
            id,
            enabled,
            cx,
            move |editor, _, cx| {
                editor.close_download_menu();
                editor.downloads.version_picker = Some(project_id.clone());
                if !matches!(
                    editor.downloads.version_catalogs.get(&project_id),
                    Some(Ok(_))
                ) {
                    editor.load_inline_versions(project_id.clone(), cx);
                }
                cx.notify();
            },
        )
    }

    fn review_selected_downloads(&mut self, cx: &mut Context<Self>) {
        let state = &self.downloads;
        if !self.editable()
            || state.busy
            || state.curseforge
            || !(1..=12).contains(&state.checked_projects.len())
        {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let projects: Vec<_> = state
            .checked_projects
            .iter()
            .map(|id| {
                let cached = state.chosen_versions.get(id).cloned().or_else(|| {
                    state
                        .version_catalogs
                        .get(id)?
                        .as_ref()
                        .ok()?
                        .first()
                        .map(|version| version.id.clone())
                });
                (id.clone(), cached, self.inline_version_params(id))
            })
            .collect();
        let generation = state.generation;
        self.downloads.busy = true;
        self.downloads.notice = None;
        self.close_download_menu();
        cx.notify();
        cx.spawn(async move |editor, cx| {
            let result: Result<Vec<Value>, String> = async {
                let mut queue = Vec::with_capacity(projects.len());
                for (project, cached, params) in projects {
                    let version = if let Some(version) = cached {
                        version
                    } else {
                        let reply = backend.request("instances.downloads", params).await?;
                        let versions = serde_json::from_value::<VersionChoices>(reply)
                            .map_err(|error| error.to_string())?;
                        versions
                            .versions
                            .into_iter()
                            .next()
                            .map(|version| version.id)
                            .ok_or_else(|| format!("No compatible version for {}.", project))?
                    };
                    queue.push(json!({"projectId":project, "versionId":version}));
                }
                Ok(queue)
            }
            .await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.downloads.generation != generation {
                    return;
                }
                editor.downloads.busy = false;
                if editor.page != Page::Downloads || editor.downloads.curseforge {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(queue) => {
                        editor.request_download_review(editor.download_queue_params(queue), cx)
                    }
                    Err(error) => {
                        editor.report_download_failure(error);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn reviewing_selected_downloads(&self) -> bool {
        self.page == Page::Downloads
            && self.downloads.uses_version_picker()
            && !self.downloads.curseforge
            && self.downloads.queue_review.is_some()
    }

    pub(super) fn download_review_busy(&self) -> bool {
        self.reviewing_selected_downloads() && self.downloads.busy
    }

    pub(super) fn close_download_review(&mut self) {
        if self.reviewing_selected_downloads() {
            self.downloads.queue_review = None;
        }
    }

    fn review_tree_branch(
        &self,
        key: String,
        label: String,
        children: Div,
        cx: &Context<Self>,
    ) -> Div {
        let expanded = self
            .downloads
            .queue_review
            .as_ref()
            .is_some_and(|review| !review.collapsed.contains(&key));
        let id = format!("download-review-tree/{key}");
        div()
            .flex()
            .flex_col()
            .child(download_control(
                button(id.clone(), "", true)
                    .bg(gpui::transparent_black())
                    .border_color(gpui::transparent_black())
                    .justify_start()
                    .gap_2()
                    .aria_label(label.clone())
                    .aria_expanded(expanded)
                    .child(
                        crate::icons::inherited_glyph(if expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        })
                        .size(px(12.)),
                    )
                    .child(label),
                id,
                true,
                cx,
                move |editor, _, cx| {
                    if let Some(review) = &mut editor.downloads.queue_review {
                        if !review.collapsed.remove(&key) {
                            review.collapsed.insert(key.clone());
                        }
                        cx.notify();
                    }
                },
            ))
            .when(expanded, |branch| branch.child(children.pl_5()))
    }

    fn review_file_row(&self, file: &PlannedFile, selectable: bool, cx: &Context<Self>) -> Div {
        let Some(review) = &self.downloads.queue_review else {
            return div();
        };
        let checked = !review.excluded_projects.contains(&file.project_id);
        let enabled = !self.downloads.busy;
        let channel = match file.release_type.as_str() {
            "release" => "Release",
            "beta" => "Beta",
            "alpha" => "Alpha",
            _ => "",
        };
        let content = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .flex_1()
                    .flex_col()
                    .when(!checked, |text| {
                        text.opacity(super::super::theme::DISABLED_OPACITY)
                    })
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .truncate()
                            .child(file.name.clone()),
                    )
                    .child(
                        download_hint(file.filename.clone())
                            .text_xs()
                            .line_height(px(14.))
                            .truncate(),
                    )
                    .when(!file.required_by.is_empty() && !selectable, |info| {
                        info.child(
                            download_hint(format!("Required by {}", file.required_by.join(", ")))
                                .text_xs()
                                .truncate(),
                        )
                    }),
            )
            .when(!channel.is_empty(), |row| {
                row.child(download_hint(channel).text_xs().flex_none())
            });
        if !selectable {
            return content.px_2().py_1();
        }

        let project = file.project_id.clone();
        let id = format!("download-review-select/{project}");
        let checkbox = super::content::resource_checkbox(
            &id,
            if checked {
                Toggled::True
            } else {
                Toggled::False
            },
            enabled,
        )
        .w_full()
        .rounded_md()
        .px_2()
        .py_1()
        .aria_label(format!("Include {}", file.name))
        .child(content);
        div().w_full().child(download_control(
            checkbox,
            id,
            enabled,
            cx,
            move |editor, _, cx| {
                if !editor.downloads.busy
                    && let Some(review) = &mut editor.downloads.queue_review
                {
                    if !review.excluded_projects.remove(&project) {
                        review.excluded_projects.insert(project.clone());
                    }
                    cx.notify();
                }
            },
        ))
    }

    pub(super) fn selected_downloads_review_body(&self, cx: &Context<Self>) -> Div {
        let Some(review) = &self.downloads.queue_review else {
            return div();
        };
        let busy = self.downloads.busy;
        let count = review
            .plan
            .queued
            .len()
            .saturating_sub(review.excluded_projects.len());
        let install_enabled = !busy && count > 0;
        let (singular, plural, sentence_plural) = if self.downloads.section().uses_pack_table() {
            self.downloads.pack_names()
        } else {
            ("Mod", "Mods", "Mods")
        };
        let item_label = if count == 1 { singular } else { plural };
        let lower_plural = plural.to_lowercase();
        let install_label = if busy {
            "Preparing…".to_owned()
        } else {
            format!("Install {count} {item_label}")
        };
        let files = review.plan.queued.iter().enumerate().map(|(index, file)| {
            super::super::table::entry(
                format!("download-review-file/{}", file.project_id),
                index > 0,
                self.review_file_row(file, true, cx),
            )
        });
        let optional = review.plan.optional_choices.iter().map(|choice| {
            let project = choice.project_id.clone();
            let id = format!("download-optional/{project}");
            let checked = review.selected_optional.contains(&project);
            download_control(
                filter_checkbox(&id, &choice.name, checked, !busy),
                id,
                !busy,
                cx,
                move |editor, _, cx| {
                    if let Some(review) = &mut editor.downloads.queue_review {
                        if !review.selected_optional.remove(&project) {
                            review.selected_optional.insert(project.clone());
                        }
                        cx.notify();
                    }
                },
            )
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(download_hint(if self.downloads.section().uses_pack_table() {
                format!("Choose which {lower_plural} to install.")
            } else {
                "Choose which mods to install. Required dependencies are included automatically.".into()
            }))
            .child(
                div()
                    .id("download-review-tree")
                    .accessibility_id("download-review-tree")
                    .role(Role::Group)
                    .aria_label(format!("{sentence_plural} and dependencies"))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(format!("{sentence_plural} to install")),
                    )
                    .children(files)
                    .when(!review.plan.dependencies.is_empty(), |tree| {
                        tree.child(
                            self.review_tree_branch(
                                "required".into(),
                                format!(
                                    "Required dependencies ({})",
                                    review.plan.dependencies.len()
                                ),
                                div().children(
                                    review
                                        .plan
                                        .dependencies
                                        .iter()
                                        .map(|file| self.review_file_row(file, false, cx)),
                                ),
                                cx,
                            ),
                        )
                    })
                    .when(!review.plan.optional_choices.is_empty(), |tree| {
                        tree.child(self.review_tree_branch(
                            "optional".into(),
                            "Optional dependencies".into(),
                            div().flex().flex_col().children(optional),
                            cx,
                        ))
                    })
                    .when(!review.plan.satisfied_dependencies.is_empty(), |tree| {
                        tree.child(
                            self.review_tree_branch(
                                "installed".into(),
                                "Already installed dependencies".into(),
                                div().children(
                                    review
                                        .plan
                                        .satisfied_dependencies
                                        .iter()
                                        .map(|file| planned_row("installed", None, file)),
                                ),
                                cx,
                            ),
                        )
                    })
                    .when(review.plan.manual_count > 0, |tree| {
                        tree.child(download_hint(format!(
                            "Dependencies to resolve manually: {}",
                            dependency_references(&review.plan.manual_dependencies)
                        )))
                    }),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(download_control(
                        button("download-review-close", "Close", !busy),
                        "download-review-close",
                        !busy,
                        cx,
                        |editor, window, cx| editor.close_mod_popup(window, cx),
                    ))
                    .child(download_control(
                        primary("download-queue-install", install_label, install_enabled),
                        "download-queue-install",
                        install_enabled,
                        cx,
                        |editor, window, cx| editor.submit_download_queue(window, cx),
                    )),
            )
    }

    fn download_project_row(
        &self,
        index: usize,
        inline_versions: bool,
        can_search: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let state = &self.downloads;
        let project = &state.projects[index];
        let logos = state.logos.read(cx);
        let comfortable = super::super::table::is_comfortable(cx);
        let artwork_size = px(if comfortable { 38. } else { 30. });
        let placeholder_size = px(if comfortable { 22. } else { 18. });
        let selected = project.clone();
        let id = format!("modrinth-versions/{}", project.id);
        let icon = project.logo_key.as_ref().and_then(|key| logos.image(key));
        let artwork = match icon {
            Some(image) => div().child(
                gpui::img(gpui::ImageSource::Render(image))
                    .size(artwork_size)
                    .rounded_md(),
            ),
            None => div().flex().items_center().justify_center().child(
                crate::icons::inherited_glyph(state.section().info().1).size(placeholder_size),
            ),
        }
        .size(artwork_size)
        .flex_none();
        let row = super::super::table::entry(
            format!("download-project/{}", project.id),
            index > 0,
            super::super::table::row(
                cx,
                [
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .flex_1()
                        .when(inline_versions, |cell| {
                            cell.child(self.download_project_checkbox(Some(project), cx))
                        })
                        .child(artwork)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .line_height(px(if comfortable { 18. } else { 15. }))
                                        .child(project.name.clone()),
                                )
                                .when(!project.author.is_empty(), |name| {
                                    name.child(
                                        download_hint(project.author.clone())
                                            .text_xs()
                                            .when(comfortable, |author| author.text_sm())
                                            .line_height(px(if comfortable { 17. } else { 14. }))
                                            .truncate(),
                                    )
                                }),
                        ),
                    if inline_versions {
                        div().flex_1().min_w_0().truncate().child(
                            self.selected_version_label(project)
                                .unwrap_or("—")
                                .to_owned(),
                        )
                    } else {
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                download_hint(project.description.clone())
                                    .truncate()
                                    .min_w_0()
                                    .flex_1(),
                            )
                            .child(download_control(
                                button(id.clone(), "Versions", can_search),
                                id,
                                can_search,
                                cx,
                                move |editor, _, cx| {
                                    editor.select_download_project(selected.clone(), cx)
                                },
                            ))
                    },
                ]
                .into_iter()
                .chain(inline_versions.then(|| {
                    div()
                        .w(px(138.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .child(self.choose_download_version_button(project, can_search, cx))
                })),
            )
            .h(super::super::table::row_size(cx, 48., 42.)),
        )
        .when(index == 0, |row| {
            row.border_t_1().border_color(gpui::transparent_black())
        })
        .accessibility_id(format!("download-project/{}", project.id))
        .role(Role::ListItem)
        .aria_label(project.name.clone())
        .aria_description(project.description.clone());
        self.download_project_menu_handlers(row, project.id.clone(), cx)
    }

    pub(super) fn download_panel(&self, cx: &Context<Self>) -> Div {
        let state = &self.downloads;
        let result_page = self.page == Page::Downloads && !state.version_popup;
        let inline_versions = result_page && state.uses_version_picker();
        let selected = (!result_page).then_some(state.selected.as_ref()).flatten();
        let result_scroll = state.results_scroll.0.borrow().base_handle.clone();
        let scroll = if result_page {
            &result_scroll
        } else {
            &state.scroll
        };
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .when(result_page, |body| {
                body.child(div().flex().items_center().gap_2().children(
                    [(false, "Modrinth"), (true, "CurseForge")].into_iter().map(
                        |(curseforge, label)| {
                            let selected = state.curseforge == curseforge;
                            let id = ("download-source", curseforge as usize);
                            let item = if selected {
                                primary(id, label, true)
                            } else {
                                button(id, label, true)
                            };
                            let accessibility_id = if curseforge {
                                "download-source/curseforge"
                            } else {
                                "download-source/modrinth"
                            };
                            download_control(
                                item.aria_selected(selected),
                                accessibility_id,
                                !state.installing,
                                cx,
                                move |editor, _, cx| {
                                    let returning_to_modrinth =
                                        editor.downloads.curseforge && !curseforge;
                                    editor.downloads.curseforge = curseforge;
                                    editor.close_download_menu();
                                    if returning_to_modrinth {
                                        let query = editor
                                            .downloads
                                            .search
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        if query != editor.downloads.query {
                                            editor.search_downloads(query, 0, cx);
                                        }
                                    }
                                    cx.notify();
                                },
                            )
                        },
                    ),
                ))
            });
        if self.page == Page::DownloadReview
            && let Some(review) = &state.queue_review
        {
            let heading = "Review Downloads";
            let references = dependency_references(&review.plan.manual_dependencies);
            let changed = review.selected_optional != review.reviewed_optional;
            let can_install = self.editable() && !changed;
            return body.child(
                div()
                    .id("download-queue-review-panel")
                    .accessibility_id("download-queue-review-panel")
                    .role(Role::Group)
                    .aria_label(heading)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_lg().child(heading))
                    .child(
                        div()
                            .id("download-queue-review-files")
                            .overflow_y_scroll()
                            .max_h(px(320.))
                            .children(
                                review
                                    .plan
                                    .queued
                                    .iter()
                                    .map(|file| planned_row("selected", None, file)),
                            )
                            .children(
                                review
                                    .plan
                                    .dependencies
                                    .iter()
                                    .map(|file| planned_row("required", Some("Required"), file)),
                            )
                            .children(review.plan.satisfied_dependencies.iter().map(|file| {
                                planned_row("installed", Some("Already installed"), file)
                            }))
                            .when(review.plan.manual_count > 0, |list| {
                                let warning = format!(
                                    "Required dependencies to install manually: {}. Review these references before installing the queue: {references}",
                                    review.plan.manual_count
                                );
                                list.child(queue_label("download-plan-manual", warning))
                            }),
                    )
                    .when(!review.plan.optional_choices.is_empty(), |panel| {
                        panel.child(
                            div()
                                .id("download-optional-projects")
                                .accessibility_id("download-optional-projects")
                                .role(Role::Group)
                                .aria_label("Optional dependencies")
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(download_hint("Optional Dependencies"))
                                .child(
                                    div()
                                        .id("download-optional-dependency-list")
                                        .overflow_y_scroll()
                                        .max_h(px(136.))
                                        .children(review.plan.optional_choices.iter().map(
                                            |choice| {
                                                let project = choice.project_id.clone();
                                                let checked =
                                                    review.selected_optional.contains(&project);
                                                let label = format!(
                                                    "{} · {}",
                                                    choice.name, choice.filename
                                                );
                                                let id = format!("download-optional/{project}");
                                                download_control(
                                                    button(id.clone(), label, self.editable())
                                                        .role(Role::CheckBox)
                                                        .aria_toggled(if checked {
                                                            Toggled::True
                                                        } else {
                                                            Toggled::False
                                                        })
                                                        .when(checked, |item| {
                                                            item.border_color(color(
                                                                "window.accent",
                                                            ))
                                                            .bg(color("window.selection"))
                                                        }),
                                                    id,
                                                    self.editable(),
                                                    cx,
                                                    move |editor, _, cx| {
                                                        if let Some(review) =
                                                            &mut editor.downloads.queue_review
                                                        {
                                                            if !review
                                                                .selected_optional
                                                                .remove(&project)
                                                            {
                                                                review
                                                                    .selected_optional
                                                                    .insert(project.clone());
                                                            }
                                                            cx.notify();
                                                        }
                                                    },
                                                )
                                            },
                                        )),
                                )
                                .child(download_control(
                                    button(
                                        "download-optional-apply",
                                        "Update Review",
                                        changed && self.editable(),
                                    ),
                                    "download-optional-apply",
                                    changed && self.editable(),
                                    cx,
                                    |editor, _, cx| editor.apply_optional_choices(cx),
                                )),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(download_control(
                                primary("download-queue-install", "Install Queue", can_install),
                                "download-queue-install",
                                can_install,
                                cx,
                                |editor, window, cx| editor.submit_download_queue(window, cx),
                            )),
                    ),
            );
        }
        if state.curseforge && state.section().uses_pack_table() {
            let id = format!("{}-curseforge-unavailable", state.section().info().1);
            let label =
                crate::workspace::preferences::translate("CurseForge is not available yet.");
            return body.child(
                div()
                    .id(id.clone())
                    .accessibility_id(id)
                    .role(Role::Status)
                    .aria_label(label.clone())
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(download_hint(label)),
            );
        }
        if state.curseforge || state.missing_loader {
            return body;
        }
        let can_search = !state.busy && self.available && self.backend.is_some();
        let toolbar = if let (Some(project), Some(identified)) = (selected, &state.identified) {
            let project = project.clone();
            let url = identified.homepage.clone();
            let enabled = !state.busy;
            div()
                .flex()
                .items_center()
                .gap_3()
                .when(!state.version_popup, |bar| {
                    bar.child(download_control(
                        primary("check-modrinth-versions", "Check Versions", enabled),
                        "check-modrinth-versions",
                        enabled,
                        cx,
                        move |editor, _, cx| editor.select_download_project(project.clone(), cx),
                    ))
                })
                .when(state.details.is_none(), |bar| {
                    let enabled = url.starts_with("https://modrinth.com/");
                    bar.child(download_control(
                        button("open-modrinth-project", "Modrinth Homepage", enabled)
                            .role(Role::Link),
                        "download-project-link/homepage",
                        enabled,
                        cx,
                        move |_, _, cx| cx.open_url(&url),
                    ))
                })
        } else if !result_page {
            div()
        } else {
            super::super::table::toolbar()
                .child(
                    crate::workspace::preferences::shell::search_field(state.search.clone())
                        .flex_1()
                        .min_w(px(120.)),
                )
                .child(self.download_sort_menu(cx))
                .when(state.section != "resourcepacks", |toolbar| {
                    toolbar.child(self.download_filter_menu(cx))
                })
                .child(super::super::table::padding_button("download-projects", cx))
        };

        let mut entries = div()
            .id("download-entries")
            .accessibility_id("download-entries")
            .role(Role::List)
            .aria_label(if result_page {
                "Modrinth projects"
            } else {
                "Modrinth versions"
            })
            .track_scroll(scroll)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .pr(px(super::super::scrollbar::TRACK_WIDTH));

        if let Some(project) = selected {
            entries = entries.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pb_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(project.name.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(color("controls.subdued"))
                            .child(project.description.clone()),
                    ),
            );
            if let Some(details) = &state.details {
                let links = [
                    ("homepage", "Modrinth Homepage", &details.homepage),
                    ("issues", "Issues", &details.issues),
                    ("source", "Source", &details.source),
                    ("wiki", "Wiki", &details.wiki),
                    ("discord", "Discord", &details.discord),
                ];
                entries = entries
                    .when(details.archived, |entries| {
                        let label = "This project is archived.";
                        entries.child(
                            download_hint(label)
                                .id("download-project-archived")
                                .accessibility_id("download-project-archived")
                                .role(Role::Status)
                                .aria_label(label),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(download_control(
                                button(
                                    "download-description-toggle",
                                    if state.show_description {
                                        "Hide Description"
                                    } else {
                                        "Read Description"
                                    },
                                    true,
                                )
                                .aria_expanded(state.show_description),
                                "download-description-toggle",
                                true,
                                cx,
                                |editor, _, cx| {
                                    editor.downloads.show_description =
                                        !editor.downloads.show_description;
                                    cx.notify();
                                },
                            ))
                            .children(
                                links
                                    .into_iter()
                                    .filter(|(_, _, url)| url.starts_with("https://"))
                                    .map(|(id, label, url)| {
                                        let id = format!("download-project-link/{id}");
                                        let url = url.clone();
                                        download_control(
                                            button(id.clone(), label, true).role(Role::Link),
                                            id,
                                            true,
                                            cx,
                                            move |_, _, cx| cx.open_url(&url),
                                        )
                                    }),
                            ),
                    )
                    .when(state.show_description, |entries| {
                        entries.child(
                            download_hint(details.body.clone())
                                .id("download-project-description")
                                .accessibility_id("download-project-description")
                                .role(Role::Label)
                                .aria_label(details.body.clone()),
                        )
                    });
            }
            if let Some(identified) = &state.identified {
                let references = dependency_references(&identified.dependencies);
                if !references.is_empty() {
                    entries = entries.child(download_hint(format!(
                        "Required Modrinth references: {references}"
                    )));
                }
            }
            let can_install = self.editable() && !state.busy;
            for version in &state.versions {
                let project_id = project.id.clone();
                let selected = version.clone();
                let current = state
                    .identified
                    .as_ref()
                    .is_some_and(|resource| resource.current_version_id == version.id);
                let label = if current {
                    "Installed"
                } else if state.identified.is_some() {
                    "Replace"
                } else {
                    "Install"
                };
                let install_enabled = can_install && !current;
                let description = if version.required_dependencies == 0 {
                    format!("{} · {}", version.filename, version.release_type)
                } else {
                    format!(
                        "{} · {} · {} required dependencies",
                        version.filename, version.release_type, version.required_dependencies
                    )
                };
                let queued = state
                    .queue
                    .iter()
                    .find(|entry| entry.project.id == project.id);
                let this_version_queued =
                    queued.is_some_and(|entry| entry.version.id == version.id);
                let can_queue = can_install && (queued.is_some() || state.queue.len() < 12);
                let queue_project = project.clone();
                let queue_version = version.clone();
                let queue_id = format!("modrinth-queue/{}", version.id);
                entries = entries.child(
                    download_row(version.name.clone(), description)
                        .child(download_control(
                            primary(
                                format!("modrinth-install/{}", version.id),
                                label,
                                install_enabled,
                            ),
                            format!("modrinth-install/{}", version.id),
                            install_enabled,
                            cx,
                            move |editor, window, cx| {
                                editor.confirm_download(
                                    project_id.clone(),
                                    selected.clone(),
                                    window,
                                    cx,
                                );
                            },
                        ))
                        .when(state.identified.is_none(), |row| {
                            let label = if this_version_queued {
                                "Remove from Queue"
                            } else {
                                "Queue"
                            };
                            row.child(download_control(
                                button(queue_id.clone(), label, can_queue),
                                queue_id,
                                can_queue,
                                cx,
                                move |editor, _, cx| {
                                    editor.toggle_download_queue(
                                        queue_project.clone(),
                                        queue_version.clone(),
                                        cx,
                                    )
                                },
                            ))
                        }),
                );
            }
        } else if result_page {
            entries = div()
                .id("download-entries")
                .accessibility_id("download-entries")
                .role(Role::List)
                .aria_label("Modrinth projects")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .pr(px(super::super::scrollbar::TRACK_WIDTH))
                .when(!state.projects.is_empty(), |list| {
                    list.child(
                        uniform_list(
                            "download-project-rows",
                            state.projects.len(),
                            cx.processor(move |editor, range: std::ops::Range<usize>, _, cx| {
                                range
                                    .filter(|index| *index < editor.downloads.projects.len())
                                    .map(|index| {
                                        editor.download_project_row(
                                            index,
                                            inline_versions,
                                            can_search,
                                            cx,
                                        )
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(&state.results_scroll)
                        .size_full(),
                    )
                });
        }
        let editor = cx.weak_entity();
        let generation = state.generation;
        let handle = scroll.clone();
        let observe_scroll = gpui::canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let editor = editor.clone();
                let handle = handle.clone();
                window.on_next_frame(move |_, cx| {
                    let _ = editor.update(cx, |editor, cx| {
                        if editor.downloads.generation == generation {
                            editor.update_visible_downloads(&handle, cx);
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0();

        body.when_some(state.world.as_ref(), |body, (_, name, _)| {
            let label = format!("World · {name}");
            body.child(
                download_hint(label.clone())
                    .id("download-world-target")
                    .accessibility_id("download-world-target")
                    .role(Role::Status)
                    .aria_label(label),
            )
        })
        .child(if result_page {
            super::super::table::card()
                .relative()
                .child(toolbar)
                .child(
                    super::super::table::header(
                        [
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_1()
                                .min_w_0()
                                .when(inline_versions, |heading| {
                                    heading.child(self.download_project_checkbox(None, cx))
                                })
                                .child(match state.section {
                                    "mods" => "Mod",
                                    _ if state.section().uses_pack_table() => state.pack_names().0,
                                    _ => "Project",
                                }),
                            div().flex_1().min_w_0().child(if inline_versions {
                                "Version"
                            } else {
                                "Description"
                            }),
                        ]
                        .into_iter()
                        .chain(
                            inline_versions.then(|| {
                                div().w(px(138.)).flex_none().text_right().child("Action")
                            }),
                        ),
                    )
                    .mr(px(super::super::scrollbar::TRACK_WIDTH)),
                )
                .child(with_scrollbar("downloads-scrollbar", scroll, entries))
                .child(observe_scroll)
        } else {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap_2()
                .child(toolbar)
                .child(with_scrollbar("downloads-scrollbar", scroll, entries))
        })
        .when(inline_versions, |body| {
            let count = state.checked_projects.len();
            let enabled = self.editable() && can_search && (1..=12).contains(&count);
            body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .flex_none()
                    .when(count > 0, |footer| {
                        footer.child(download_hint(if count > 12 {
                            format!("{count} selected · Select up to 12")
                        } else {
                            format!("{count} selected")
                        }))
                    })
                    .child(download_control(
                        primary("download-review-install", "Review and Install", enabled),
                        "download-review-install",
                        enabled,
                        cx,
                        |editor, _, cx| editor.review_selected_downloads(cx),
                    )),
            )
        })
        .when(
            !state.queue.is_empty() && state.identified.is_none(),
            |body| {
                body.child(
                    div()
                        .id("download-queue")
                        .accessibility_id("download-queue")
                        .role(Role::Group)
                        .aria_label("Download queue")
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(queue_label(
                                    "download-queue-count",
                                    format!("Queued · {}", state.queue.len()),
                                ))
                                .child(download_control(
                                    primary(
                                        "download-queue-review",
                                        "Review Queue",
                                        can_search && self.editable(),
                                    ),
                                    "download-queue-review",
                                    can_search && self.editable(),
                                    cx,
                                    |editor, _, cx| editor.review_download_queue(cx),
                                ))
                                .child(download_control(
                                    button("download-queue-clear", "Clear Queue", can_search),
                                    "download-queue-clear",
                                    can_search,
                                    cx,
                                    |editor, _, cx| {
                                        editor.downloads.queue.clear();
                                        cx.notify();
                                    },
                                )),
                        )
                        .child(
                            div()
                                .id("download-queue-rows")
                                .overflow_y_scroll()
                                .max_h(px(104.))
                                .children(state.queue.iter().map(|entry| {
                                    let project = entry.project.id.clone();
                                    let id = format!("download-queue-remove/{project}");
                                    let label = format!("Remove {} from queue", entry.project.name);
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(download_hint(format!(
                                            "{} · {}",
                                            entry.project.name, entry.version.name
                                        )))
                                        .child(download_control(
                                            button(id.clone(), "Remove", can_search)
                                                .aria_label(label),
                                            id,
                                            can_search,
                                            cx,
                                            move |editor, _, cx| {
                                                editor
                                                    .downloads
                                                    .queue
                                                    .retain(|entry| entry.project.id != project);
                                                cx.notify();
                                            },
                                        ))
                                })),
                        ),
                )
            },
        )
    }
}

fn queue_label(id: &str, label: String) -> Stateful<Div> {
    download_hint(label.clone())
        .id(id.to_owned())
        .accessibility_id(id.to_owned())
        .role(Role::Label)
        .aria_label(label)
}

fn planned_row(kind: &str, prefix: Option<&str>, file: &PlannedFile) -> Stateful<Div> {
    let id = format!("download-plan-{kind}/{}", file.project_id);
    let label = if let Some(prefix) = prefix {
        format!("{prefix} · {}", file.display())
    } else {
        file.display()
    };
    download_hint(label.clone())
        .id(id.clone())
        .accessibility_id(id)
        .role(Role::ListItem)
        .aria_label(label)
}

fn download_params(mut params: Value, world: &Option<(String, String, String)>) -> Value {
    if let Some((id, _, identity)) = world {
        params["world"] = json!(id);
        params["worldIdentity"] = json!(identity);
    }
    params
}

pub(super) fn download_control(
    element: Stateful<Div>,
    id: impl Into<SharedString>,
    enabled: bool,
    cx: &Context<Editor>,
    activate: impl Fn(&mut Editor, &mut Window, &mut Context<Editor>) + Clone + 'static,
) -> Stateful<Div> {
    let element = element.accessibility_id(id);
    if !enabled {
        return disabled_control(element);
    }
    let click = activate.clone();
    let keyboard = activate.clone();
    let editor = cx.weak_entity();
    element
        .on_click(cx.listener(move |view, _, window, cx| click(view, window, cx)))
        .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
            if matches!(event.keystroke.key.as_str(), "space" | "enter")
                && !event.keystroke.modifiers.modified()
            {
                if !event.is_held {
                    keyboard(view, window, cx);
                }
                window.prevent_default();
                cx.stop_propagation();
            }
        }))
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            let _ = editor.update(cx, |view, cx| activate(view, window, cx));
        })
}

fn installation_prompt(
    plan: &InstallPlan,
    replacement: bool,
) -> (&'static str, String, &'static str) {
    let mut details = Vec::new();
    if replacement {
        details.push("The installed file will keep its name and enabled state. Its current contents will be backed up inside the instance.".to_owned());
    }
    if plan.manual_count > 0 {
        let noun = if plan.manual_count == 1 {
            "dependency"
        } else {
            "dependencies"
        };
        details.push(format!(
            "This version has {} required {noun}. Install or check them separately before launching.",
            plan.manual_count,
        ));
        let references = dependency_references(&plan.manual_dependencies);
        if !references.is_empty() {
            details.push(format!("Modrinth references: {references}"));
        }
    }
    if !plan.dependencies.is_empty() {
        let files = plan
            .dependencies
            .iter()
            .map(PlannedFile::display)
            .collect::<Vec<_>>();
        details.push(format!("Required files to install:\n{}", files.join("\n")));
    }
    if !plan.satisfied_dependencies.is_empty() {
        let files = plan
            .satisfied_dependencies
            .iter()
            .map(PlannedFile::display)
            .collect::<Vec<_>>();
        details.push(format!(
            "Required files already installed:\n{}",
            files.join("\n")
        ));
    }
    let (title, confirm) = if replacement {
        ("Replace the installed version?", "Replace Version")
    } else if plan.manual_count > 0 {
        ("Install only the selected file?", "Install Selected File")
    } else {
        (
            "Install this version and its dependencies?",
            "Install Files",
        )
    };
    (title, details.join("\n\n"), confirm)
}

fn dependency_references(dependencies: &[Dependency]) -> String {
    dependencies
        .iter()
        .filter_map(|dependency| {
            if !dependency.project_id.is_empty() {
                Some(dependency.project_id.as_str())
            } else if !dependency.version_id.is_empty() {
                Some(dependency.version_id.as_str())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn download_row(title: String, description: String) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .p_3()
        .rounded(px(8.))
        .border_1()
        .border_color(color("controls.divider"))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                .child(download_hint(description)),
        )
}

fn filter_checkbox(id: &str, label: &str, checked: bool, enabled: bool) -> Stateful<Div> {
    super::content::resource_checkbox(
        id,
        if checked {
            Toggled::True
        } else {
            Toggled::False
        },
        enabled,
    )
    .px_2()
    .py_1()
    .aria_label(label.to_owned())
    .child(label.to_owned())
}

fn download_hint(text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_sm()
        .text_color(color("controls.subdued"))
        .child(text.into())
}

mod content;
mod details;
mod downloads;
pub(super) mod live_console;
use live_console::LogView;
mod navigation;
mod rename;
pub(super) mod settings;
mod versions;
use content::Section;

use std::{
    cell::Cell,
    ops::Range,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use gpui::{
    ClipboardItem, Context, Div, ElementId, Entity, FocusHandle, FontWeight, Pixels, PromptLevel,
    Render, Role, ScrollHandle, SharedString, Stateful, Task, UniformListScrollHandle, Window, div,
    prelude::*, px, uniform_list,
};

use crate::{
    CloseAuxiliaryWindow, backend::Backend, client::Instance, icons::glyph, launch::console,
    platform,
};

use super::{
    Workspace,
    input::TextInput,
    preferences::{shell, translate},
    scrollbar::with_scrollbar,
    theme::{self, color},
};

pub(super) fn modal(dialog: impl IntoElement) -> Div {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .child(dialog)
}

pub(super) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    styled_button(id, label, enabled, super::theme::ButtonStyle::Control)
}

pub(super) fn styled_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    style: super::theme::ButtonStyle,
) -> Stateful<Div> {
    let label = super::preferences::translate(&label.into());
    let primary = matches!(style, super::theme::ButtonStyle::Primary);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(px(29.))
        .px_3()
        .rounded(px(7.))
        .bg(color("controls.button"))
        .when_some(super::theme::role_color("ButtonText"), |b, color| {
            b.text_color(color)
        })
        .when(!primary, |b| {
            b.border_1().border_color(color("controls.divider"))
        })
        .when(
            matches!(style, super::theme::ButtonStyle::LaunchAction),
            |b| {
                b.bg(gpui::transparent_black())
                    .border_color(gpui::transparent_black())
                    .text_color(color("window.mutedText"))
            },
        )
        .when(enabled, |b| {
            style
                .interactive(b.focusable().tab_stop(true).cursor_pointer())
                .focus_visible(move |s| {
                    if primary {
                        s.underline()
                    } else {
                        s.border_color(color("controls.focus"))
                    }
                })
        })
        .when(!enabled, |b| {
            b.opacity(crate::workspace::theme::DISABLED_OPACITY)
                .capture_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .capture_any_mouse_up(|_, _, cx| cx.stop_propagation())
        })
        .child(label)
}
pub(super) fn primary(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    styled_button(id, label, enabled, super::theme::ButtonStyle::Primary)
        .bg(color("window.accent"))
        .text_color(color("controls.primaryText"))
}

#[derive(Clone, Default)]
pub(super) struct SectionScroll {
    pub(super) handle: ScrollHandle,
    anchor: Rc<Cell<Option<SectionAnchor>>>,
}

#[derive(Clone, Copy)]
struct SectionAnchor {
    index: usize,
    offset: Option<Pixels>,
}

impl SectionScroll {
    pub(super) fn jump_to(&self, index: usize) {
        self.anchor.set(Some(SectionAnchor {
            index,
            offset: None,
        }));
    }

    fn anchored_section(&self) -> Option<SectionAnchor> {
        let offset = self.handle.offset().y;
        self.anchor
            .get()
            .filter(|anchor| anchor.offset.is_none_or(|aligned| aligned == offset))
    }

    fn clear_anchor(&self) {
        self.anchor.set(None);
    }

    fn align_after_layout(&self, window: &mut Window) {
        let Some(mut anchor) = self.anchor.get() else {
            return;
        };
        let Some(bounds) = self.handle.bounds_for_item(anchor.index) else {
            self.clear_anchor();
            return;
        };
        let minimum = -self.handle.max_offset().y;
        let target = (self.handle.bounds().top() - bounds.top()).clamp(minimum, px(0.));
        let actual = self.handle.offset().y;
        if actual == target {
            anchor.offset = Some(actual);
            self.anchor.set(Some(anchor));
        } else if anchor
            .offset
            .is_none_or(|previous| previous.max(minimum) == actual)
        {
            self.jump_to(anchor.index);
            self.handle.scroll_to_top_of_item(anchor.index);
            window.request_animation_frame();
        } else {
            self.clear_anchor();
        }
    }
}

pub(super) fn active_section_index(scroll: &SectionScroll) -> usize {
    if let Some(anchor) = scroll.anchored_section() {
        return anchor.index;
    }
    visible_section_index(
        scroll.handle.logical_scroll_top(),
        scroll.handle.offset().y,
        scroll.handle.max_offset().y,
        scroll.handle.children_count(),
    )
}

fn visible_section_index(
    (index, distance_from_top): (usize, Pixels),
    offset: Pixels,
    max_offset: Pixels,
    sections: usize,
) -> usize {
    if max_offset > px(0.) && offset <= -max_offset {
        return sections.saturating_sub(1);
    }
    if distance_from_top > px(0.5) {
        index.saturating_sub(1)
    } else {
        index
    }
}

pub(super) fn section_scroll(id: &'static str, scroll: &SectionScroll) -> Stateful<Div> {
    let anchor = scroll.anchored_section();
    scroll.anchor.set(anchor);
    if let Some(anchor) = anchor {
        scroll.handle.scroll_to_top_of_item(anchor.index);
    }
    let rendered_section = active_section_index(scroll);
    let measured_scroll = scroll.clone();
    let manual_scroll = scroll.clone();
    div()
        .on_children_prepainted(move |_, window, _| {
            measured_scroll.align_after_layout(window);
            if active_section_index(&measured_scroll) != rendered_section {
                window.request_animation_frame();
            }
        })
        .id(id)
        .flex_1()
        .w_full()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scroll.handle)
        .on_scroll(move |event, window, _| {
            let delta = event.delta.pixel_delta(window.line_height());
            if (delta.x != px(0.) || delta.y != px(0.)) && manual_scroll.anchor.get().is_some() {
                manual_scroll.clear_anchor();
                window.refresh();
            }
        })
        .flex()
        .flex_col()
        .gap(px(28.))
        .px(px(20.))
        .pt(px(11.))
        .pb(px(20.))
}

pub(super) fn section_title(label: impl Into<SharedString>) -> Stateful<Div> {
    let label = super::preferences::translate(&label.into());
    div()
        .id(label.clone())
        .role(Role::Heading)
        .aria_level(2)
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

pub(in crate::workspace) fn history_buttons<V: 'static>(
    can_back: bool,
    can_forward: bool,
    cx: &Context<V>,
    navigate: fn(&mut V, bool, &mut gpui::Window, &mut Context<V>),
) -> Div {
    div()
        .flex()
        .items_center()
        .flex_none()
        .h(px(34.))
        .rounded_full()
        .border_1()
        .border_color(color("controls.divider"))
        .bg(color("controls.navigation"))
        .occlude()
        .children([false, true].map(|forward| {
            let enabled = if forward { can_forward } else { can_back };
            let title = if forward { "Forward" } else { "Back" };
            let control = div()
                .id(title)
                .group(title)
                .aria_label(title)
                .role(Role::Button)
                .w(px(34.))
                .h_full()
                .items_center()
                .justify_center()
                .flex()
                .when(!enabled, |b| {
                    b.opacity(crate::workspace::theme::DISABLED_OPACITY)
                })
                .when(enabled, |b| b.cursor_pointer().focusable().tab_stop(true))
                .child(
                    div()
                        .size(px(26.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .when(enabled, |highlight| {
                            highlight.group_hover(title, |s| s.bg(color("controls.navHover")))
                        })
                        .child(
                            glyph(
                                if forward {
                                    "chevron-right"
                                } else {
                                    "chevron-left"
                                },
                                color("controls.text").into(),
                            )
                            .size(px(17.))
                            .relative()
                            .left(px(if forward { 1. } else { -1. })),
                        ),
                );
            super::preferences::shell::action(
                control,
                if forward {
                    "history-forward"
                } else {
                    "history-back"
                },
                enabled,
                cx,
                move |this, window, cx| navigate(this, forward, window, cx),
            )
        }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Overview,
    PackVersions,
    Notes,
    Files(Section),
    Downloads,
    DownloadProject,
    DownloadReview,
    ModExport,
    Version,
    InstallLoader(u64),
    ChangeVersion(u64),
    Settings(settings::Tab),
    JavaDownload,
    Logs,
    ArchivedLog(usize),
}

impl Page {
    fn catalog_id(self) -> Option<u64> {
        match self {
            Self::InstallLoader(id) | Self::ChangeVersion(id) => Some(id),
            _ => None,
        }
    }

    const MINECRAFT: Self = Self::Settings(settings::Tab::Minecraft);
    const JAVA: Self = Self::Settings(settings::Tab::Java);
    pub(super) const MODS: Self = Self::Files(Section::Mods);
}

#[derive(Clone, Copy)]
pub(super) enum OverviewFocus {
    Name,
    Group,
    NewGroup,
}

pub(super) enum ConsoleWindowRequest {
    Show,
    Close,
    Open(Page),
    Overview(OverviewFocus),
}

pub(super) struct Editor {
    focus: FocusHandle,
    popup_menu: Option<super::view::context_menu::Popup<Self>>,
    instance: Instance,
    rename: rename::Rename,
    group: rename::Group,
    backend: Option<Arc<Backend>>,
    details: details::DetailsView,
    versions: versions::Versions,
    content: content::Content,
    downloads: downloads::Downloads,
    dismissed_mod_status: Vec<super::notification::Notification>,
    dismissals: super::notification::Dismissals,
    settings: settings::Settings,
    search: Entity<TextInput>,
    navigation: ScrollHandle,
    overview_scroll: ScrollHandle,
    back: Vec<Page>,
    forward: Vec<Page>,
    home: gpui::WindowHandle<Workspace>,
    directory: PathBuf,
    page: Page,
    running: bool,
    available: bool,
    log: LogView,
    background: Option<gpui::WindowBackgroundAppearance>,
    _refresh: Task<()>,
}

impl Workspace {
    pub(super) fn open_instance_editor(
        &mut self,
        id: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_editor(id, Some(Page::Overview), cx);
    }

    pub(super) fn open_instance_console(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.console_as_pane() {
            self.open_console_pane(id, true, cx);
            return;
        }

        if matches!(self.editors.get(id), Some(None)) {
            self.console_window_requests
                .insert(id.to_owned(), ConsoleWindowRequest::Show);
            return;
        }
        self.open_editor(id, Some(Page::Logs), cx);
    }

    pub(super) fn show_launch_console(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.console_as_pane() {
            self.open_console_pane(id, false, cx);
        } else {
            self.open_instance_console(id, cx);
        }
    }

    pub(super) fn close_instance_console(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(instance) = self.instances.iter().find(|instance| instance.id == id) {
            let path = instance.path.clone();
            if self.tabs.remove(&super::tabs::Tab::Console(path.clone())) {
                self.console_panes.remove(&path);
                self.tab_selected(cx);
            }
        }

        match self.editors.get(id) {
            Some(Some(handle)) => {
                _ = handle.update(cx, |editor, window, cx| {
                    if editor.page == Page::Logs && !editor.has_drafts(cx) {
                        window.remove_window();
                    }
                });
            }
            Some(None) => {
                self.console_window_requests
                    .insert(id.to_owned(), ConsoleWindowRequest::Close);
            }
            None => {}
        }
    }

    pub(super) fn open_instance_rename(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.busy {
            self.present_editor(id, Some(Page::Overview), Some(OverviewFocus::Name), cx);
        }
    }

    pub(super) fn open_group_picker(&mut self, id: &str, new_group: bool, cx: &mut Context<Self>) {
        if !self.busy {
            let focus = if new_group {
                OverviewFocus::NewGroup
            } else {
                OverviewFocus::Group
            };
            self.present_editor(id, Some(Page::Overview), Some(focus), cx);
        }
    }

    pub(super) fn open_editor(&mut self, id: &str, page: Option<Page>, cx: &mut Context<Self>) {
        self.present_editor(id, page, None, cx);
    }

    fn present_editor(
        &mut self,
        id: &str,
        page: Option<Page>,
        overview_focus: Option<OverviewFocus>,
        cx: &mut Context<Self>,
    ) {
        if let Some(handle) = self.editors.get(id) {
            match handle {
                None => {
                    if let Some(page) = page {
                        let request = overview_focus.map_or(
                            ConsoleWindowRequest::Open(page),
                            ConsoleWindowRequest::Overview,
                        );
                        self.console_window_requests.insert(id.to_owned(), request);
                    }
                    return;
                }
                Some(handle)
                    if handle
                        .update(cx, |editor, window, cx| {
                            if let Some(page) = page {
                                editor.select(page, cx);
                            }
                            if let Some(focus) = overview_focus {
                                editor.focus_overview(focus, window, cx);
                            }
                            window.activate_window();
                        })
                        .is_ok() =>
                {
                    return;
                }
                _ => {}
            }
        }
        let Some(instance) = self
            .instances
            .iter()
            .find(|instance| instance.id == id)
            .cloned()
        else {
            return;
        };
        let owner = cx.entity();
        let title = format!("Edit Instance — {}", instance.name);
        let page = page.unwrap_or(Page::Overview);
        self.editors.insert(id.to_owned(), None);
        let options = shell::standard_settings_options(title, px(720.), px(510.), cx);
        #[rustfmt::skip]
        let pending = cx.open_window(
            options,
            move |window, app| {
                #[cfg(windows)]
                crate::platform::round_window(window);
                platform::configure_settings_window(window, platform::SettingsWindow::Instance);
                app.new(|cx| {
                    let mut show_mod_issues = owner.read(cx).sheep.show_mod_issues;
                    Editor::observe_resource_columns(cx);
                    cx.observe_in(
                        &owner,
                        window,
                        move |editor: &mut Editor, owner, window, cx| {
                            let workspace = owner.read(cx);
                            if let Some(backend) = workspace.sheep_backend() {
                                if !editor.backend.as_ref().is_some_and(|current| current.is_editor_for(backend)) {
                                    editor.backend = Some(Arc::new(backend.for_editor(&editor.instance)));
                                }
                            } else {
                                editor.backend = None;
                            }
                            let Some(current) = workspace
                                .instances
                                .iter()
                                .find(|instance| {
                                    instance.same_instance(&editor.instance)
                                        || editor.backend.as_ref().is_some_and(|engine| engine.editing(instance))
                                })
                            else {
                                editor.available = false;
                                if workspace.sheep_backend().is_some()
                                    && !editor.has_drafts(cx)
                                    && !editor.holds_resource_update_outcome()
                                {
                                    window.remove_window();
                                } else {
                                    cx.notify();
                                }
                                return;
                            };
                            editor.available = workspace.sheep_backend().is_some();
                            let refresh_name = current.name != editor.instance.name
                                && !editor.rename.dirty(&editor.instance, cx);
                            if current.name != editor.instance.name {
                                window
                                    .set_window_title(&format!("Edit Instance — {}", current.name));
                            }
                            let data_packs_disabled = editor.instance.global_data_packs_enabled
                                && !current.global_data_packs_enabled;
                            editor.directory.clone_from(&current.path);
                            editor.instance = current.clone();
                            editor.running = workspace.session_for(&editor.instance.id).is_some();
                            let mod_issues = workspace.sheep.show_mod_issues;
                            if refresh_name {
                                editor.rename.name.update(cx, |input, cx| input.set_value(editor.instance.name.clone(), cx));
                            }
                            if show_mod_issues != mod_issues {
                                show_mod_issues = mod_issues;
                                if let Page::Files(section) = editor.page
                                    && section.is_mod()
                                    && !editor.content.saving
                                    && !editor.holds_resource_update_outcome()
                                {
                                    editor.load_content(section, false, cx);
                                }
                            }
                            if !editor.active_page().pack_supported(&editor.instance) {
                                editor.show_page(Page::Overview, cx);
                            }
                            editor.back.retain(|page| page.pack_supported(&editor.instance));
                            editor.forward.retain(|page| page.pack_supported(&editor.instance));
                            if data_packs_disabled {
                                editor.hide_global_data_packs(cx);
                            }
                            editor.resume_download_search(cx);
                            cx.notify();
                        },
                    )
                    .detach();
                    cx.observe_release_in(&owner, window, |editor, _, window, _| {
                        if !editor.holds_resource_update_outcome() {
                            window.remove_window();
                        }
                    })
                    .detach();
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    let weak = cx.weak_entity();
                    window.on_window_should_close(cx, move |window, app| {
                        weak.update(app, |editor: &mut Editor, cx| editor.try_close(window, cx))
                            .unwrap_or(true)
                    });
                    let mut editor = Editor::new(&owner, Some(instance), page, focus, window, cx);
                    if let Some(focus) = overview_focus { editor.focus_overview(focus, window, cx); }
                    editor
                })
            },
        );
        let id = id.to_owned();
        cx.spawn(async move |workspace, cx| {
            let result = pending.await;
            let _ = workspace.update(cx, |workspace, cx| {
                let request = workspace.console_window_requests.remove(&id);
                match result {
                    Ok(handle) => {
                        workspace.editors.insert(id.clone(), Some(handle));
                        match request {
                            Some(ConsoleWindowRequest::Show) => {
                                workspace.open_instance_console(&id, cx)
                            }
                            Some(ConsoleWindowRequest::Close) => {
                                workspace.close_instance_console(&id, cx)
                            }
                            Some(ConsoleWindowRequest::Overview(focus)) => {
                                workspace.present_editor(&id, Some(Page::Overview), Some(focus), cx)
                            }
                            Some(ConsoleWindowRequest::Open(page)) => {
                                workspace.open_editor(&id, Some(page), cx)
                            }
                            None => {}
                        }
                    }
                    Err(error) => {
                        workspace.editors.remove(&id);
                        workspace.report_error(error.to_string(), cx);
                    }
                }
            });
        })
        .detach();
    }
}

fn last_launch_label(timestamp: u64) -> Option<String> {
    if timestamp == 0 {
        return None;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    let elapsed = now
        .saturating_sub(Duration::from_millis(timestamp))
        .as_secs();
    Some(match elapsed {
        0..=59 => "Just now".into(),
        60..=3599 => format!("{} min ago", elapsed / 60),
        3600..=86399 => format!("{} h ago", elapsed / 3600),
        _ => format!("{} d ago", elapsed / 86400),
    })
}

impl Editor {
    fn notification_duration(&self, cx: &Context<Self>) -> Option<std::time::Duration> {
        self.home.read(cx).ok()?.pane_motion.duration()
    }

    fn notification_position(&self, cx: &Context<Self>) -> super::notification::Position {
        self.home
            .read(cx)
            .ok()
            .map_or_default(|workspace| workspace.notification_position())
    }

    fn editable(&self) -> bool {
        self.available && self.backend.is_some() && !self.running && !self.instance.locked
    }

    fn has_drafts(&self, cx: &Context<Self>) -> bool {
        self.rename.dirty(&self.instance, cx)
            || self.details.dirty(cx)
            || self.settings.dirty(cx)
            || self.content.dirty(cx)
    }

    fn rediscover(&self, cx: &mut Context<Self>) {
        let home = self.home;
        cx.defer(move |cx| {
            let _ = home.update(cx, |workspace, _, cx| workspace.discover_sheep(cx));
        });
    }

    fn hide_global_data_packs(&mut self, cx: &mut Context<Self>) {
        let global_downloads = self.downloads.section() == Section::DataPacks
            && !self.downloads.downloading_world_data_packs();
        let global_page = |page| {
            page == Page::Files(Section::DataPacks)
                || (global_downloads
                    && matches!(
                        page,
                        Page::Downloads | Page::DownloadProject | Page::DownloadReview
                    ))
        };
        self.back.retain(|page| !global_page(*page));
        self.forward.retain(|page| !global_page(*page));
        if global_page(self.page) && !self.content.viewing_world_data_packs() {
            self.show_page(Page::MINECRAFT, cx);
        }
    }

    fn select(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.applying_resource_updates()
            || self.resolving_loader_conflicts()
            || self.mod_version_popup_busy()
            || (self.page == Page::JavaDownload && self.installing_instance_java())
        {
            return;
        }
        if self.page != page {
            if matches!(page, Page::Downloads | Page::ModExport) {
                self.back.retain(|p| *p != page);
            }
            self.back.push(self.page);
            self.versions.discard_catalog_pages(&self.forward);
            self.forward.clear();
        }
        self.show_page(page, cx);
    }

    fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.popup_menu = None;
        let page = if !page.pack_supported(&self.instance) {
            Page::Overview
        } else if page == Page::Files(Section::DataPacks)
            && !self.instance.global_data_packs_enabled
            && !self.content.viewing_world_data_packs()
        {
            Page::Files(Section::Worlds)
        } else {
            page
        };
        let previous = self.page;
        let changed = previous != page;
        if changed && previous == Page::Version && !matches!(page, Page::InstallLoader(_)) {
            self.downloads.resume_after_loader = false;
        }
        if changed {
            self.group.close();
            self.stop_resource_directory_watch();
            self.close_download_menu();
            self.close_mod_export_menu();
            self.close_download_version_picker();
            self.downloads.notice = None;
            self.dismissed_mod_status.clear();
            self.close_mod_version_popup();
            self.dismiss_mod_edit_prompt();
            self.dismiss_mod_row_menu(cx);
            self.switch_catalog_page(previous, page, cx);
            if previous == Page::Files(Section::Screenshots) {
                self.leave_screenshot_upload(cx);
            } else {
                self.cancel_upload_confirmation(cx);
            }
            self.log.cancel_pending_upload();
            if matches!(previous, Page::ArchivedLog(_)) {
                self.leave_archived_log(cx);
            }
        }
        self.page = page;
        if changed {
            self.reveal_page(cx);
        }
        match page {
            Page::Overview | Page::PackVersions => self.load_overview_pack(cx),
            Page::Notes => self.refresh_details(cx),
            Page::Version if previous.catalog_id().is_none() => self.open_version_profile(cx),
            Page::Settings(_) => {
                if changed {
                    self.reset_settings_scroll();
                }
                if !changed || !matches!(previous, Page::Settings(_) | Page::JavaDownload) {
                    self.load_settings(cx);
                }
            }
            Page::Files(section) => self.load_content(section, changed, cx),
            Page::ArchivedLog(index) => self.open_archived_log(index, cx),
            Page::JavaDownload => self.open_instance_java_catalog(cx),
            Page::Logs => {
                self.refresh_log(cx);
                if self.log.follows_saved_log() {
                    self.show_latest_log(cx);
                    self.refresh_details(cx);
                }
            }
            Page::Downloads => self.resume_download_search(cx),
            Page::DownloadProject
            | Page::DownloadReview
            | Page::ModExport
            | Page::Version
            | Page::InstallLoader(_)
            | Page::ChangeVersion(_) => {}
        }
        cx.notify();
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content_upload_dialog = self.content_upload_dialog(window, cx);
        theme::sync_background(window, &mut self.background);
        let loader_conflicts = self.loader_conflict_popup(window, cx);
        let mod_popup = self.mod_content_popup(window, cx);
        shell::shortcuts(
            shell::settings_root(&self.focus).relative(),
            cx,
            if matches!(self.page, Page::Logs | Page::ArchivedLog(_)) {
                self.displayed_log().search.clone()
            } else {
                self.search.clone()
            },
            Self::navigate_history,
        )
        .on_key_down(
            cx.listener(|editor, event: &gpui::KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key == "escape"
                    && (editor.group.close()
                        || editor.close_download_menu()
                        || editor.close_mod_export_menu()
                        || editor.dismiss_mod_row_menu(cx))
                {
                    cx.notify();
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if matches!(editor.page, Page::Logs | Page::ArchivedLog(_))
                    && crate::workspace::input::shortcut_with_shift(key.modifiers)
                    && key.key == "g"
                {
                    editor.find_log(key.modifiers.shift, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }),
        )
        .on_action(cx.listener(|editor, _: &super::CloseTab, window, cx| {
            if editor.try_close(window, cx) {
                window.remove_window();
            }
        }))
        .on_action(cx.listener(|editor, _: &CloseAuxiliaryWindow, window, cx| {
            if editor.try_close(window, cx) {
                window.remove_window();
            }
        }))
        .child(theme::dim_inactive_chrome(
            self.sidebar(cx),
            window,
            color("sidebar.background"),
            theme::number("sidebar.borderRadius"),
        ))
        .child(shell::page(
            theme::dim_inactive_chrome(
                shell::window_controls(self.page_bar(cx), self.can_close()),
                window,
                color("window.settingsBackground"),
                0.,
            ),
            {
                match self.page {
                    Page::Overview => self.overview(cx),
                    Page::PackVersions => self.pack_versions_page(cx),
                    Page::Notes => self.notes_panel(cx),
                    Page::Version => self.version_panel(cx),
                    Page::InstallLoader(_) | Page::ChangeVersion(_) => self.catalog_page(cx),
                    Page::Settings(tab) => self.settings_panel(tab, cx),
                    Page::Downloads | Page::DownloadProject | Page::DownloadReview => div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .px_5()
                        .pt(px(11.))
                        .pb_4()
                        .child(self.download_panel(cx)),
                    Page::ModExport => self.mod_export_page(cx),
                    Page::Files(section) => self.content_panel(
                        section,
                        f32::from(window.viewport_size().width) - 276.,
                        cx,
                    ),
                    Page::Logs | Page::ArchivedLog(_) => self.log_panel(window, cx),
                    Page::JavaDownload => self.instance_java_download_view(cx),
                }
            },
        ))
        .children(
            self.mod_row_menu(cx)
                .map(|menu| gpui::deferred(menu).with_priority(2)),
        )
        .children(
            self.download_project_menu(cx)
                .map(|menu| gpui::deferred(menu).with_priority(2)),
        )
        .children(
            self.popup_menu
                .as_ref()
                .map(|menu| menu.render(window, cx, |view| &mut view.popup_menu)),
        )
        .children(self.version_notification_popup(cx).map(gpui::deferred))
        .children(self.settings_notification(cx).map(gpui::deferred))
        .children(self.rename_notification(cx).map(gpui::deferred))
        .children(self.metadata_reset_notification(cx).map(gpui::deferred))
        .children(self.empty_component_popup(cx).map(gpui::deferred))
        .children(self.file_edit_popup(cx).map(gpui::deferred))
        .children(content_upload_dialog.map(gpui::deferred))
        .children(
            self.screenshot_upload_notification(cx)
                .map(|popup| gpui::deferred(popup).with_priority(3)),
        )
        .children(loader_conflicts.map(gpui::deferred))
        .children(mod_popup.map(|popup| gpui::deferred(popup).with_priority(2)))
        .children(
            self.mod_status_notification(cx)
                .map(|popup| gpui::deferred(popup).with_priority(3)),
        )
    }
}

impl Editor {
    fn new(
        owner: &Entity<Workspace>,
        instance: Option<Instance>,
        page: Page,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let launcher_logs = instance.is_none();
        let instance = instance.unwrap_or_default();
        let directory = instance.path.clone();
        let home = owner.read(cx).home;
        let backend = owner.read(cx).sheep_backend().map(|engine| {
            if launcher_logs {
                engine.clone()
            } else {
                Arc::new(engine.for_editor(&instance))
            }
        });
        let navigation_search = cx.new(|cx| {
            TextInput::search(cx)
                .inline()
                .accessible_label("Search instance settings")
                .accessible_id("editor-settings-search")
        });
        cx.observe(&navigation_search, |editor: &mut Editor, _, cx| {
            editor.navigation.scroll_to_item(0);
            cx.notify();
        })
        .detach();
        let notes = cx.new(|cx| {
            TextInput::new("", "Add notes for this instance…", cx)
                .visible_rows(11.)
                .accessible_label("Instance notes")
                .accessible_id("instance-notes-field")
        });
        cx.observe(&notes, |_, _, cx| cx.notify()).detach();
        let log = LogView::new(cx);
        cx.on_app_quit(|editor: &mut Editor, cx| {
            editor.finish_instance_edits(cx);
            std::future::ready(())
        })
        .detach();
        let refresh = cx.spawn(async move |editor, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                if editor
                    .update(cx, |editor, cx| {
                        if !editor.content.launcher_logs {
                            editor.autosave_instance_settings(false, cx);
                        }
                        if editor.page == Page::Logs {
                            editor.refresh_log(cx);
                        } else if matches!(editor.page, Page::ArchivedLog(_)) {
                            editor.poll_archived_log(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let running = owner.read(cx).session_for(&instance.id).is_some();
        let rename = rename::Rename::new(&instance, owner, window, cx);
        let mut editor = Editor {
            focus,
            popup_menu: None,
            rename,
            group: rename::Group::new(cx),
            instance,
            available: backend.is_some(),
            backend,
            details: details::DetailsView::new(notes),
            versions: versions::Versions::new(cx),
            settings: settings::Settings::new(cx),
            content: content::Content::new(cx),
            downloads: downloads::Downloads::new(cx),
            dismissed_mod_status: Vec::new(),
            dismissals: Default::default(),
            search: navigation_search,
            navigation: ScrollHandle::new(),
            overview_scroll: ScrollHandle::new(),
            back: Vec::new(),
            forward: Vec::new(),
            home,
            directory,
            page,
            running,
            log,
            background: None,
            _refresh: refresh,
        };
        editor.content.launcher_logs = launcher_logs;
        if !launcher_logs {
            editor.reveal_page(cx);
        }
        editor.select(page, cx);

        editor
    }

    pub(super) fn launcher_logs(
        owner: &Entity<Workspace>,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new(owner, None, Page::Files(Section::Logs), focus, window, cx)
    }

    pub(super) fn logs_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, Option<Div>, Option<Div>) {
        let body = match self.page {
            Page::ArchivedLog(_) => self.log_panel(window, cx),
            _ => self.content_panel(
                Section::Logs,
                f32::from(window.viewport_size().width) - 276.,
                cx,
            ),
        };
        (
            body,
            self.content_upload_dialog(window, cx),
            self.mod_status_notification(cx),
        )
    }

    pub(super) fn reader_search(&self) -> Option<Entity<TextInput>> {
        self.archived_log_file()
            .map(|_| self.displayed_log().search.clone())
    }

    pub(super) fn reader_find(&mut self, reverse: bool, cx: &mut Context<Self>) {
        self.find_log(reverse, cx);
    }

    pub(super) fn logs_history(&self, forward: bool) -> bool {
        self.can_navigate_history(forward)
    }
    pub(super) fn logs_navigate(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate_history(forward, window, cx);
    }
}

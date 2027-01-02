use super::{
    Dialog, TextInput, Workspace,
    creation::{CatalogState, CreationPage, archive_import, ftb_app},
    notification::{self, Notification, Position},
    preferences::{shell, translate},
    theme,
};
use crate::{CloseAuxiliaryWindow, platform};
use gpui::{
    Bounds, Context, Entity, FocusHandle, Render, WeakEntity, Window, WindowBackgroundAppearance,
    WindowHandle, div, prelude::*, px, size,
};

pub(super) struct Draft {
    pub(super) dialog: Dialog,
    pub(super) handle: Option<WindowHandle<CreationWindow>>,
    viewport: [f32; 2],
    pub error: Option<String>,
    pub(super) position: Position,
    pub(super) dismissed: Vec<Notification>,
    pub(super) dismissals: notification::Dismissals,
    back: Vec<Page>,
    forward: Vec<Page>,
    navigating: bool,
}

struct Page {
    source: &'static str,
    page: CreationPage,
    project_id: Option<String>,
    catalog: Option<CatalogState>,
    loader: Option<crate::backend::Loader>,
    automatic_loader: bool,
}

impl Draft {
    fn page(&self, cx: &Context<Workspace>) -> Page {
        let Dialog::Add { creation, .. } = &self.dialog else {
            unreachable!()
        };
        Page {
            source: creation.source,
            page: creation.page,
            project_id: creation.project.as_ref().map(|project| project.id.clone()),
            catalog: (!matches!(
                creation.source,
                "curseforge" | ftb_app::SOURCE | archive_import::SOURCE
            ))
            .then(|| creation.catalog_state(cx)),
            loader: creation.loader.clone(),
            automatic_loader: creation.automatic_loader,
        }
    }

    pub(super) fn can_navigate(&self, forward: bool) -> bool {
        if forward {
            !self.forward.is_empty()
        } else {
            !self.back.is_empty()
        }
    }
}

pub(super) struct CreationWindow {
    owner: WeakEntity<Workspace>,
    name: Entity<TextInput>,
    focus: FocusHandle,
    background: Option<WindowBackgroundAppearance>,
}

impl Workspace {
    pub(super) fn dismiss_creation_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() else {
            return false;
        };
        if std::mem::take(&mut creation.choosing_root) || creation.dismiss_pack_menu() {
            cx.notify();
            return true;
        }
        false
    }

    pub(super) fn record_creation_navigation(&mut self, cx: &Context<Self>) {
        if let Some(draft) = &mut self.creation_window
            && !draft.navigating
        {
            let current = draft.page(cx);
            if draft.back.last().is_some_and(|last| {
                last.source == current.source
                    && last.page == current.page
                    && last.project_id == current.project_id
            }) {
                draft.back.pop();
            }
            if draft.back.len() >= 24 {
                draft.back.remove(0);
            }
            draft.back.push(current);
            draft.forward.clear();
        }
    }

    pub(super) fn open_creation_page(&mut self, page: CreationPage, cx: &mut Context<Self>) {
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog() else {
            return;
        };
        let allowed = match page {
            CreationPage::Summary => true,
            CreationPage::Minecraft | CreationPage::Loader => creation.source == "custom",
            CreationPage::Modpack => creation.has_catalog(),
        };
        if self.busy || !allowed || creation.page == page {
            return;
        }
        if page == CreationPage::Summary
            && self
                .creation_window
                .as_ref()
                .and_then(|draft| draft.back.last())
                .is_some_and(|previous| previous.source == "custom" && previous.page == page)
        {
            self.navigate_creation(false, cx);
            return;
        }
        self.record_creation_navigation(cx);
        if let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() {
            creation.page = page;
            creation.choosing_group = false;
            creation.choosing_root = false;
            creation.body_scroll.set_offset(Default::default());
            self.update_creation_name(cx);
            if page == CreationPage::Modpack {
                self.load_catalog(cx);
            }
            cx.notify();
        }
    }

    pub(super) fn navigate_creation(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.creation_window else {
            return;
        };
        if self.busy || !draft.can_navigate(forward) {
            return;
        }
        let current = draft.page(cx);
        let (from, to) = if forward {
            (&mut draft.forward, &mut draft.back)
        } else {
            (&mut draft.back, &mut draft.forward)
        };
        let Some(next) = from.pop() else { return };
        to.push(current);
        draft.navigating = true;
        if let Dialog::Add { creation, .. } = &mut draft.dialog {
            creation.icon_picker = None;
            creation.choosing_group = false;
            creation.choosing_root = false;
            creation.dismiss_pack_menu();
            if creation.source == "custom" && next.source == "custom" {
                creation.page = next.page;
                creation.body_scroll.set_offset(Default::default());
                draft.navigating = false;
                self.update_creation_name(cx);
                cx.notify();
                return;
            }
        }
        self.set_creation_source(next.source, next.page, next.catalog, None, cx);
        if next.source == "custom" && !next.automatic_loader && next.loader.is_some() {
            self.set_loader(next.loader, cx);
        }
        if let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() {
            creation.automatic_loader = next.automatic_loader;
        }
        self.update_creation_name(cx);
        if let Some(draft) = &mut self.creation_window {
            draft.navigating = false;
        }
        cx.notify();
    }

    pub(super) fn creation_dialog(&self) -> Option<&Dialog> {
        self.creation_window
            .as_ref()
            .map(|draft| &draft.dialog)
            .or(self.dialog.as_ref())
    }

    pub(super) fn creation_dialog_mut(&mut self) -> Option<&mut Dialog> {
        self.creation_window
            .as_mut()
            .map(|draft| &mut draft.dialog)
            .or(self.dialog.as_mut())
    }

    pub(super) fn clear_creation_error(&mut self) {
        if let Some(draft) = &mut self.creation_window {
            draft.error = None;
            draft
                .dismissed
                .retain(|notice| notice.id != "creation-error");
        } else {
            self.dialog_error = None;
        }
    }

    pub(super) fn creation_error(&mut self, error: String, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.creation_window {
            draft.error = Some(error);
            cx.notify();
        } else {
            self.report_error(error, cx);
        }
    }

    pub(super) fn creation_size(&self) -> [f32; 2] {
        self.creation_window
            .as_ref()
            .map_or(self.pane_size, |draft| draft.viewport)
    }

    pub(super) fn activate_creation_window(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(draft) = &self.creation_window else {
            return false;
        };
        if draft.handle.is_none_or(|handle| {
            handle
                .update(cx, |_, window, cx| {
                    cx.activate(true);
                    window.activate_window();
                })
                .is_ok()
        }) {
            return true;
        }
        self.creation_window = None;
        false
    }

    pub(super) fn present_creation_window(&mut self, mut dialog: Dialog, cx: &mut Context<Self>) {
        if let Dialog::Add { creation, .. } = &mut dialog {
            creation.automatic_loader = true;
        }
        let name = dialog.input().expect("creation name").clone();
        let owner = cx.weak_entity();
        let viewport = [1040., 720.];
        let bounds = Bounds::centered(None, size(px(viewport[0]), px(viewport[1])), cx);
        self.sheep.archive_cancelled = false;
        self.creation_window = Some(Draft {
            dialog,
            viewport,
            handle: None,
            error: None,
            position: self
                .workspace_store()
                .and_then(|store| store.read_preferences().ok())
                .and_then(|config| crate::client::setting(&config, notification::POSITION_KEY))
                .map_or_else(Position::default, |value| Position::from_key(&value)),
            dismissed: Vec::new(),
            dismissals: Default::default(),
            back: Vec::new(),
            forward: Vec::new(),
            navigating: false,
        });
        let input = name.clone();
        let pending = cx.open_window(
            shell::options(
                translate("Create Instance"),
                bounds,
                size(px(850.), px(565.)),
            ),
            move |window, app| {
                #[cfg(windows)]
                crate::platform::round_window(window);
                platform::configure_settings_window(
                    window,
                    platform::SettingsWindow::CreateInstance,
                );
                app.new(|cx| CreationWindow::new(owner, input, window, cx))
            },
        );
        cx.spawn(async move |workspace, cx| {
            let result = pending.await;
            let _ = workspace.update(cx, |workspace, cx| {
                let Some(draft) = &mut workspace.creation_window else {
                    return;
                };
                if draft.dialog.input() != Some(&name) {
                    return;
                }
                match result {
                    Ok(handle) => draft.handle = Some(handle),
                    Err(error) => {
                        workspace.creation_window = None;
                        workspace.report_error(error.to_string(), cx);
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn cancel_creation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.creation_window = None;
        window.remove_window();
        cx.notify();
    }
}

impl CreationWindow {
    fn new(
        owner: WeakEntity<Workspace>,
        name: Entity<TextInput>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        if let Some(workspace) = owner.upgrade() {
            let mut page = ("custom", false, CreationPage::Summary);
            cx.observe_in(&workspace, window, move |this, workspace, window, cx| {
                let workspace = workspace.read(cx);
                if this.current(workspace) {
                    if let Some(Dialog::Add { creation, .. }) = workspace.creation_dialog() {
                        let next = (creation.source, creation.project.is_some(), creation.page);
                        if page != next {
                            page = next;
                            let focus = if creation.source == archive_import::SOURCE {
                                creation.archive_import.input.read(cx).focus_handle()
                            } else if creation.page == CreationPage::Modpack
                                && creation.project.is_none()
                            {
                                creation.search.read(cx).focus_handle()
                            } else {
                                this.focus.clone()
                            };
                            window.focus(&focus, cx);
                        }
                    }
                    cx.notify();
                } else {
                    window.remove_window();
                }
            })
            .detach();
            cx.observe_release_in(&workspace, window, |_, _, window, _| window.remove_window())
                .detach();
        } else {
            window.remove_window();
        }
        let handle = window.window_handle();
        cx.on_release(move |this, app| {
            let owner = this.owner.clone();
            app.defer(move |app| {
                let _ = owner.update(app, |workspace, cx| {
                    if workspace.creation_window.as_ref().is_some_and(|draft| {
                        draft.handle.map(gpui::AnyWindowHandle::from) == Some(handle)
                    }) {
                        workspace.creation_window = None;
                        cx.notify();
                    }
                });
            });
        })
        .detach();
        let initial_focus =
            owner
                .upgrade()
                .and_then(|workspace| match workspace.read(cx).creation_dialog() {
                    Some(Dialog::Add { creation, .. })
                        if creation.source == archive_import::SOURCE =>
                    {
                        Some(creation.archive_import.input.read(cx).focus_handle())
                    }
                    _ => None,
                });
        window.focus(
            &initial_focus.unwrap_or_else(|| name.read(cx).focus_handle()),
            cx,
        );
        cx.activate(true);
        window.activate_window();
        Self {
            owner,
            name,
            focus,
            background: None,
        }
    }

    fn current(&self, workspace: &Workspace) -> bool {
        workspace
            .creation_window
            .as_ref()
            .is_some_and(|draft| draft.dialog.input() == Some(&self.name))
    }

    fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |workspace, cx| {
            if self.current(workspace) {
                workspace.cancel_creation(window, cx);
            }
        });
    }
}

impl Render for CreationWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::sync_background(window, &mut self.background);
        let viewport = window.viewport_size();
        let content = self
            .owner
            .update(cx, |workspace, cx| {
                if !self.current(workspace) {
                    return div().into_any_element();
                }
                if let Some(draft) = &mut workspace.creation_window {
                    draft.viewport = [viewport.width.into(), viewport.height.into()];
                }
                workspace
                    .creation_body(cx)
                    .children(
                        workspace
                            .creation_icon_dialog(viewport.height, cx)
                            .map(gpui::deferred),
                    )
                    .children(workspace.creation_notifications(cx).map(gpui::deferred))
                    .into_any_element()
            })
            .ok();
        shell::root(&self.focus)
            .on_action(cx.listener(|this, _: &super::CloseTab, window, cx| this.close(window, cx)))
            .on_action(
                cx.listener(|this, _: &CloseAuxiliaryWindow, window, cx| this.close(window, cx)),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let _ = this.owner.update(cx, |workspace, cx| {
                    if !this.current(workspace) || workspace.sheep.packwiz_prompt.is_some() {
                        return;
                    }
                    let key = event.keystroke.key.as_str();
                    if matches!(workspace.creation_dialog(), Some(Dialog::Add { creation, .. }) if creation.icon_picker.is_some()) {
                        if key == "escape" {
                            workspace.finish_creation_icon(false, window, cx);
                        }
                    } else if crate::workspace::input::shortcut(event.keystroke.modifiers) && matches!(key, "[" | "]") {
                        workspace.navigate_creation(key == "]", cx);
                    } else if !(key == "escape" && workspace.dismiss_creation_menu(cx)
                        || workspace.creation_key(event, window, cx))
                    {
                        match key {
                            "escape" if matches!(workspace.creation_dialog(), Some(Dialog::Add { creation, .. })
                                if creation.page != CreationPage::Summary) && workspace.creation_window.as_ref().is_some_and(|draft| draft.can_navigate(false)) => workspace.navigate_creation(false, cx),
                            "escape" => workspace.cancel_creation(window, cx),
                            "enter" if workspace.pack_search_enter(window, cx) => {}
                            "enter" if !event.is_held && !workspace.busy => {
                                workspace.submit_creation(cx)
                            }
                            _ => return,
                        }
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                });
            }))
            .children(content)
    }
}

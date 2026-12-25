use std::{cell::Cell, rc::Rc};

use gpui::{Context, ImageSource, SharedString};
use serde_json::{Value, json};

use super::{Dialog, PackLogo, Workspace};
use crate::{
    icons::library_icon_source,
    workspace::{Tab, view::creation_feedback::IconShine},
};

pub(in crate::workspace) struct CreationPreview {
    pub name: SharedString,
    pub artwork: ImageSource,
    pub shine: Rc<IconShine>,
    pub pane: u64,
    pub reveal: Rc<Cell<bool>>,
}

impl CreationPreview {
    pub fn new(name: String, artwork: ImageSource, pane: u64) -> Self {
        Self {
            name: name.into(),
            artwork,
            pane,
            shine: Rc::new(IconShine::default()),
            reveal: Rc::new(Cell::new(true)),
        }
    }
}

pub(in crate::workspace) struct PendingCreation {
    pub preview: CreationPreview,
    pub group: String,
    pub position: usize,
    pub created_id: Option<String>,
    pub refresh_failed: bool,
    pub auto_select: bool,
    pub archive: bool,
    draft: Dialog,
}

impl Workspace {
    pub(in crate::workspace) fn creating_in_pane(&self, pane: &Tab) -> bool {
        self.sheep
            .creating
            .as_ref()
            .is_some_and(|pending| *pane == Tab::Library(pending.preview.pane))
    }

    pub(in crate::workspace) fn can_close_tab(&self, id: u64) -> bool {
        !self.tabs.is_sole_library_pane()
            && !self.sheep.creating.as_ref().is_some_and(|pending| {
                self.tabs.tab_id(&Tab::Library(pending.preview.pane)) == Some(id)
            })
    }

    pub(in crate::workspace) fn begin_creation_feedback(
        &mut self,
        params: &Value,
        cx: &mut Context<Self>,
    ) -> Option<Value> {
        let Dialog::Add { creation, .. } = self.creation_dialog()? else {
            return None;
        };
        let name = params["name"].as_str()?.to_owned();
        let group = params["group"].as_str().unwrap_or_default().to_owned();
        let artwork = match (&creation.icon, creation.selected_pack_artwork(cx)) {
            (None, Some(PackLogo::Ready(image))) => ImageSource::from(image),
            _ => library_icon_source(
                self.launcher.as_ref(),
                creation.icon.as_deref().unwrap_or("grass"),
            ),
        };
        let archive = creation.source == super::archive_import::SOURCE;
        self.clear_creation_error();
        let draft = self.creation_window.take()?;
        let folded = name.to_lowercase();
        let position = self
            .instances
            .iter()
            .filter(|instance| {
                instance.group.as_deref().unwrap_or_default() == group
                    && (self.sheep.refresh_after_launch || instance.name.to_lowercase() <= folded)
            })
            .count();
        if !matches!(self.tabs.selected(), Tab::Library(_)) {
            self.open_library_tab(cx);
        }
        let Tab::Library(pane) = *self.tabs.selected() else {
            return None;
        };
        self.sheep.creating = Some(PendingCreation {
            preview: CreationPreview::new(name.clone(), artwork, pane),
            group: group.clone(),
            position,
            created_id: None,
            refresh_failed: false,
            auto_select: true,
            archive,
            draft: draft.dialog,
        });
        let home = self.home;
        cx.defer(move |cx| {
            let _ = home.update(cx, |workspace, window, cx| {
                if workspace.sheep.creating.is_some() {
                    if !window.is_window_active() {
                        window.activate_window();
                    }
                    window.focus(&workspace.focus, cx);
                }
            });
        });
        Some(json!({"name": name, "group": group}))
    }

    pub(in crate::workspace) fn restore_creation(
        &mut self,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.sheep.creating.take() else {
            return;
        };
        if self.sheep.discovery_pending {
            self.discover_sheep(cx);
        }
        self.present_creation_window(pending.draft, cx);
        if let Some(error) = error {
            self.creation_error(error, cx);
        } else if pending.archive {
            self.sheep.archive_cancelled = true;
        }
        cx.notify();
    }

    pub(in crate::workspace) fn creation_refresh_failed(
        &mut self,
        error: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(pending) = &mut self.sheep.creating {
            pending.refresh_failed = true;
            self.report_error(error, cx);
        }
    }

    pub(in crate::workspace) fn retry_creation_refresh(&mut self, cx: &mut Context<Self>) {
        if self.sheep_backend().is_none() {
            return;
        }
        let Some(pending) = &mut self.sheep.creating else {
            return;
        };
        if !pending.refresh_failed {
            return;
        }
        pending.refresh_failed = false;
        self.discover_sheep(cx);
        cx.notify();
    }

    pub(in crate::workspace) fn finish_creation_feedback(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.sheep.creating.take() else {
            return;
        };
        let Some(id) = pending.created_id.as_deref() else {
            self.sheep.creating = Some(pending);
            return;
        };
        let Some(instance) = self.instances.iter().find(|instance| instance.id == id) else {
            self.sheep.creating = Some(pending);
            self.creation_refresh_failed(
                "The new instance could not be found in the library.".into(),
                cx,
            );
            return;
        };
        let group = instance.group.clone().unwrap_or_default();
        if self.settings.collapsed_groups.contains(&group) {
            self.toggle_group(&group, cx);
        }
        if !pending.auto_select {
            return;
        }
        if self.tabs.selected() == &Tab::Library(pending.preview.pane) {
            self.select_library_instance(pending.preview.pane, id, cx);
        } else if self
            .tabs
            .tab_id(&Tab::Library(pending.preview.pane))
            .is_some()
        {
            self.selected_instances
                .insert(pending.preview.pane, id.to_owned());
        }
    }
}

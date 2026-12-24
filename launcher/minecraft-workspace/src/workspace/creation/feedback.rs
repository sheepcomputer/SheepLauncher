use std::{cell::Cell, rc::Rc};

use gpui::{Context, ImageSource, SharedString};
use serde_json::{Value, json};

use super::{Dialog, PackLogo, Workspace};
use crate::{
    icons::library_icon_source,
    workspace::{Tab, view::creation_feedback::IconShine},
};

pub(in crate::workspace) struct PendingCreation {
    pub name: SharedString,
    pub group: String,
    pub artwork: ImageSource,
    pub shine: Rc<IconShine>,
    pub pane: u64,
    pub position: usize,
    pub created_id: Option<String>,
    pub auto_select: bool,
    pub archive: bool,
    pub reveal: Rc<Cell<bool>>,
    draft: Dialog,
}

impl Workspace {
    pub(in crate::workspace) fn creating_in_pane(&self, pane: &Tab) -> bool {
        self.sheep
            .creating
            .as_ref()
            .is_some_and(|pending| *pane == Tab::Library(pending.pane))
    }

    pub(in crate::workspace) fn can_close_tab(&self, id: u64) -> bool {
        !self.tabs.is_sole_library_pane()
            && !self
                .sheep
                .creating
                .as_ref()
                .is_some_and(|pending| self.tabs.tab_id(&Tab::Library(pending.pane)) == Some(id))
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
        let artwork = match (&creation.icon, &creation.project) {
            (None, Some(project)) if creation.modrinth_logo_key().is_some() => {
                match creation.pack_logo(project, cx) {
                    PackLogo::Ready(image) => ImageSource::from(image),
                    _ => library_icon_source(self.launcher.as_ref(), "grass"),
                }
            }
            _ => library_icon_source(
                self.launcher.as_ref(),
                creation.icon.as_deref().unwrap_or("grass"),
            ),
        };
        let archive = creation.source == super::archive_import::SOURCE;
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
            name: name.clone().into(),
            group: group.clone(),
            shine: Rc::new(IconShine::default()),
            artwork,
            pane,
            position,
            created_id: None,
            auto_select: true,
            archive,
            reveal: Rc::new(Cell::new(true)),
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

    pub(in crate::workspace) fn finish_creation_feedback(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.sheep.creating.take() else {
            return;
        };
        let Some(id) = pending.created_id.as_deref() else {
            self.sheep.creating = Some(pending);
            return;
        };
        let Some(instance) = self.instances.iter().find(|instance| instance.id == id) else {
            return;
        };
        let group = instance.group.clone().unwrap_or_default();
        if self.settings.collapsed_groups.contains(&group) {
            self.toggle_group(&group, cx);
        }
        if !pending.auto_select {
            return;
        }
        if self.tabs.selected() == &Tab::Library(pending.pane) {
            self.select_library_instance(pending.pane, id, cx);
        } else if self.tabs.tab_id(&Tab::Library(pending.pane)).is_some() {
            self.selected_instances.insert(pending.pane, id.to_owned());
        }
    }
}

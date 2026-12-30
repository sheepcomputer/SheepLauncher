use super::{Tab, Workspace, tabs::restoration::Snapshot};
use gpui::Context;
use std::path::Path;

pub(super) const KEY: &str = "RestoreWorkspace";

impl Workspace {
    pub(super) fn restore_workspace_from(&mut self, data: &Path, cx: &mut Context<Self>) {
        if !self.restore_workspace || self.workspace_restored {
            return;
        }
        match Snapshot::read(data) {
            Ok(snapshot) => {
                if let Some((mut tabs, instances)) = snapshot.restore() {
                    tabs.set_compact(
                        self.pane_appearance.style == super::pane_appearance::Style::Compact,
                    );
                    self.tabs = tabs;
                    self.selected_instances = instances;
                    self.workspace_restored = true;
                    self.publish_launcher_focus();
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => self.report_error(format!("Couldn’t restore the workspace: {error}"), cx),
        }
    }

    pub(super) fn save_workspace(&self) {
        if !self.restore_workspace || !self.sheep.library_loaded {
            return;
        }
        let Some(backend) = self.sheep_backend() else {
            return;
        };
        let snapshot = Snapshot::capture(&self.tabs, |pane| match pane {
            Tab::Library(pane) => self.selected_instances.get(pane).cloned(),
            Tab::Game(_) => self.pane_session(pane).map(|session| session.id.clone()),
            Tab::Console(_) => None,
        });
        if let Err(error) = snapshot.write(backend.data_directory()) {
            eprintln!("Couldn’t save the workspace: {error}");
        }
    }
}

use super::{Restart as RestartState, Session, Workspace, editor::Page};
use crate::client::Instance;
use gpui::{Context, Window};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum InstanceAction {
    Launch,
    Profiler,
    LaunchOffline,
    LaunchDemo,
    Stop,
    Restart,
    Edit,
    Memory,
    Content,
    Notes,
    Worlds,
    Screenshots,
    ChangeIcon,
    Rename,
    ChangeGroup,
    MinecraftFolder,
    ModsFolder,
    ConfigFolder,
    InstanceFolder,
    Copy,
    Export,
    Shortcut,
    Delete,
}

impl Session {
    pub(super) fn can_control(&self, action: InstanceAction) -> bool {
        match action {
            InstanceAction::Launch | InstanceAction::Stop => !self.launch_stop_pending(),
            InstanceAction::Restart => self.can_restart(),
            _ => false,
        }
    }
}

impl Workspace {
    pub(super) fn request_game_stop(
        &mut self,
        id: &str,
        action: InstanceAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(instance) = self.instances.iter().find(|i| i.id == id) else {
            return;
        };
        if !matches!(action, InstanceAction::Stop | InstanceAction::Restart)
            || !self.instance_action_enabled(instance, action)
        {
            return;
        }
        let Some(session) = self.session_for(id) else {
            return;
        };
        self.request_session_stop(session.backend_id.clone(), action, window, cx);
    }

    pub(super) fn request_session_stop(
        &mut self,
        launch_id: String,
        action: InstanceAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.sessions.iter().find(|s| s.backend_id == launch_id) else {
            return;
        };
        if self.busy
            || self.dialog.is_some()
            || self.palette.is_some()
            || self.sheep_backend().is_none()
            || !session.can_control(action)
        {
            return;
        }
        if session.game.is_none() {
            if action == InstanceAction::Restart {
                self.restart_game(launch_id, window.viewport_size(), cx);
            } else {
                self.cancel_launch(launch_id, cx);
            }
            return;
        }
        window.activate_window();
        self.show_dialog(
            super::Dialog::StopGame {
                launch_id,
                restart: (action == InstanceAction::Restart).then(|| window.viewport_size()),
                name: session.name.clone(),
            },
            cx,
        );
    }

    pub(super) fn cancel_launch(&mut self, launch_id: String, cx: &mut Context<Self>) {
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        let Some(session) = self.sessions.iter_mut().find(|session| {
            session.backend_id == launch_id
                && (session.game.is_none() || session.preparation.environment.is_some())
                && !session.launch_stop_pending()
        }) else {
            return;
        };
        session.canceling_preparation = true;
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            if let Err(error) = backend
                .request("launch.cancel", serde_json::json!({"launchId": launch_id}))
                .await
            {
                let _ = workspace.update(cx, |workspace, cx| {
                    if let Some(session) = workspace
                        .sessions
                        .iter_mut()
                        .find(|session| session.backend_id == launch_id)
                    {
                        session.canceling_preparation = false;
                        workspace.report_error(format!("Could not cancel the launch. {error}"), cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn restart_game(
        &mut self,
        launch_id: String,
        viewport: gpui::Size<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.backend_id == launch_id && session.can_restart())
        else {
            return;
        };
        let preparing = session.game.is_none();
        session.restart = RestartState::Requesting;
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let response = backend
                .request("launch.cancel", serde_json::json!({"launchId":launch_id}))
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                let Some(session) = workspace
                    .sessions
                    .iter_mut()
                    .find(|s| s.backend_id == launch_id)
                else {
                    return;
                };
                match response {
                    Ok(_) => {
                        session.restart = RestartState::Accepted {
                            viewport,
                            preparing,
                        }
                    }
                    Err(error) => {
                        session.restart = RestartState::None;
                        let message = format!("Could not restart the instance. {error}");
                        workspace.report_error(message, cx);
                    }
                }
                workspace.refresh(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn instance_action_label(&self, id: &str, action: InstanceAction) -> &'static str {
        Self::session_action_label(self.session_for(id), action)
    }

    pub(super) fn session_action_label(
        session: Option<&Session>,
        action: InstanceAction,
    ) -> &'static str {
        use InstanceAction::*;
        match action {
            Launch if session.is_some() => "Show Game",
            Launch => "Launch",
            Profiler => "Launch Profiler",
            LaunchOffline => "Launch Offline",
            LaunchDemo => "Launch Demo",
            Stop if session.is_some_and(|session| session.game.is_none()) => "Cancel Launch",
            Stop => "Stop Game",
            Restart if session.is_some_and(|session| session.game.is_none()) => "Restart Launch",
            Restart => "Restart Game",
            Edit => "Edit Instance",
            Memory => "Java Memory",
            Content => "Manage Mods",
            Notes => "Notes",
            Worlds => "Worlds Folder",
            Screenshots => "Screenshots Folder",
            ChangeIcon => "Change Icon",
            Rename => "Rename",
            ChangeGroup => "Change Group",
            MinecraftFolder => "Minecraft Folder",
            ModsFolder => "Mods Folder",
            ConfigFolder => "Config Folder",
            InstanceFolder => "Instance Folder",
            Copy => "Copy Instance",
            Export => "Export Instance…",
            Shortcut => "Create Shortcut",
            Delete => "Delete",
        }
    }

    pub(super) fn instance_action_enabled(
        &self,
        instance: &Instance,
        action: InstanceAction,
    ) -> bool {
        !self.busy
            && self.dialog.is_none()
            && self.palette.is_none()
            && self.instance_action_available(instance, action)
    }

    pub(super) fn instance_action_available(
        &self,
        instance: &Instance,
        action: InstanceAction,
    ) -> bool {
        if self.launcher.is_none() {
            return false;
        }
        use InstanceAction::*;
        let session = self.session_for(&instance.id).is_some();
        match action {
            Stop | Restart => {
                self.sheep_backend().is_some()
                    && self
                        .session_for(&instance.id)
                        .is_some_and(|s| s.can_control(action))
            }
            Delete if self.sessions.iter().any(|s| s.id == instance.id) => false,
            Copy if self.sheep.creating.is_some() => false,
            LaunchDemo if !instance.supports_demo => false,
            Launch => self.sheep_backend().is_some() && (session || !instance.locked),
            ChangeIcon | Edit | Content | Notes | MinecraftFolder | ModsFolder | ConfigFolder
            | InstanceFolder | Worlds | Screenshots => true,
            _ => self.sheep_backend().is_some() && !instance.locked && !session,
        }
    }

    pub(super) fn run_instance_action(
        &mut self,
        id: &str,
        action: InstanceAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(instance) = self.sidebar_instance().filter(|instance| instance.id == id) else {
            return;
        };
        if !self.instance_action_enabled(instance, action) {
            return;
        }
        use InstanceAction::*;
        match action {
            Profiler => self.open_profiler(id, cx),
            Launch => self.launch(id, window.viewport_size(), cx),
            LaunchOffline => self.open_offline_launch(instance.clone(), cx),
            LaunchDemo => self.open_demo_launch(instance.clone(), cx),
            Stop | Restart => self.request_game_stop(id, action, window, cx),
            Edit => self.open_instance_editor(id, window, cx),
            Content => self.open_editor(id, Some(Page::MODS), cx),
            Notes => self.open_editor(id, Some(Page::Notes), cx),
            Memory => self.open_edit(instance.clone(), cx),
            Worlds => self.open_instance_folder(id, Some("saves"), cx),
            Screenshots => self.open_instance_folder(id, Some("screenshots"), cx),
            ChangeIcon => self.open_instance_icons(instance.clone(), cx),
            ChangeGroup => self.open_group_picker(id, false, cx),
            MinecraftFolder => self.open_instance_folder(id, Some(""), cx),
            ModsFolder => self.open_instance_folder(id, Some("mods"), cx),
            ConfigFolder => self.open_instance_folder(id, Some("config"), cx),
            InstanceFolder => self.open_instance_folder(id, None, cx),
            Rename => self.open_instance_rename(id, cx),
            Copy => self.open_instance_copy(instance.clone(), cx),
            Export => self.open_instance_export(instance.id.clone(), instance.name.clone(), cx),
            Shortcut => self.open_instance_shortcut(instance.clone(), cx),
            Delete => self.open_instance_delete(instance.clone(), cx),
        }
    }
}

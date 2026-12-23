use gpui::{AppContext, Context, FocusHandle};

use super::{Dialog, QuickPlay, Tab, Workspace};
use crate::{backend::ShortcutLaunch, client::Instance};

pub(super) struct LaunchAccountChoice {
    pub(super) instance_uuid: String,
    pub(super) profile_id: String,
    pub(super) remember: bool,
}

pub(super) struct LaunchAccountDialog {
    pub(super) focus: FocusHandle,
    pub(super) instance_name: String,
    pub(super) selected: Option<String>,
    pub(super) remember: bool,
    instance_id: String,
    instance_uuid: String,
    target: Option<QuickPlay>,
    source_pane: Option<u64>,
    shortcut: Option<ShortcutLaunch>,
    offline_name: Option<String>,
    allow_invalid_username: bool,
}

pub(super) fn launch_name_allowed(name: &str, allow_invalid: bool) -> bool {
    if allow_invalid {
        !name.is_empty() && !name.contains(['\0', '\n', '\r'])
    } else {
        super::account_window::offline::valid_name(name)
    }
}

impl LaunchAccountDialog {
    pub(super) fn new(
        instance: &Instance,
        target: Option<QuickPlay>,
        source_pane: Option<u64>,
        shortcut: Option<ShortcutLaunch>,
        offline_name: Option<String>,
        allow_invalid_username: bool,
        cx: &Context<Workspace>,
    ) -> Self {
        Self {
            focus: cx.focus_handle(),
            instance_name: instance.name.clone(),
            selected: None,
            remember: false,
            instance_id: instance.id.clone(),
            instance_uuid: instance.uuid.clone(),
            target,
            source_pane,
            shortcut,
            offline_name,
            allow_invalid_username,
        }
    }

    pub(super) fn issue(&self, workspace: &Workspace) -> Option<&'static str> {
        if !workspace.instances.iter().any(|instance| {
            instance.id == self.instance_id
                && instance.uuid == self.instance_uuid
                && !instance.locked
                && instance.instance_account_id.is_none()
        }) || workspace.session_for(&self.instance_id).is_some()
            || self
                .source_pane
                .is_some_and(|pane| workspace.tabs.tab_id(&Tab::Library(pane)).is_none())
        {
            return Some(
                "The requested instance or its launch preferences changed. Close this dialog and launch again.",
            );
        }
        if workspace.active_account().is_some() || workspace.sheep.account_error.is_some() {
            return Some(
                "The launch account preferences changed. Close this dialog and launch again.",
            );
        }
        if self.selected.as_ref().is_some_and(|id| {
            !workspace
                .profiles()
                .iter()
                .any(|profile| profile.launch_eligible && &profile.id == id)
        }) {
            return Some(
                "The chosen Minecraft account is unavailable. Choose a signed-in account and retry.",
            );
        }
        None
    }

    pub(super) fn ready(&self, workspace: &Workspace) -> bool {
        self.selected.is_some() && self.issue(workspace).is_none()
    }
}

impl Workspace {
    pub(super) fn submit_launch_account(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::LaunchAccount(dialog)) = &self.dialog else {
            return;
        };
        if !dialog.ready(self) {
            return;
        }
        let Some(profile_id) = dialog.selected.clone() else {
            return;
        };
        let choice = LaunchAccountChoice {
            instance_uuid: dialog.instance_uuid.clone(),
            profile_id,
            remember: dialog.remember,
        };
        let id = dialog.instance_id.clone();
        let target = dialog.target.clone();
        let source_pane = dialog.source_pane;
        let shortcut = dialog.shortcut.clone();
        let offline_name = dialog.offline_name.clone();
        let allow_invalid_username = dialog.allow_invalid_username;
        self.close_dialog(cx);
        let home = self.home;
        cx.defer(move |cx| {
            let _ = home.update(cx, |workspace, window, cx| {
                workspace.launch_with_options(
                    &id,
                    source_pane,
                    window.viewport_size(),
                    super::LaunchOptions {
                        target,
                        offline_name,
                        allow_invalid_username,
                        shortcut: shortcut.as_ref(),
                        account_choice: Some(&choice),
                        ..Default::default()
                    },
                    cx,
                );
            });
        });
    }
}

impl Workspace {
    pub(super) fn prompt_launch_recovery(
        &mut self,
        recovery: crate::backend::AccountRecovery,
        reason: String,
        cx: &mut Context<Self>,
    ) {
        self.sheep.pending_recoveries.push_back((recovery, reason));
        self.show_pending_recovery(cx);
    }

    pub(super) fn show_pending_recovery(&mut self, cx: &mut Context<Self>) {
        if self.dialog.is_none()
            && self.palette.is_none()
            && !self.busy
            && !self.opening_accounts
            && let Some((recovery, reason)) = self.sheep.pending_recoveries.pop_front()
        {
            self.show_dialog(
                Dialog::LaunchRecovery {
                    focus: cx.focus_handle(),
                    recovery,
                    reason,
                },
                cx,
            );
        }
    }

    pub(super) fn open_offline_launch(&mut self, instance: Instance, cx: &mut Context<Self>) {
        let name = cx.new(|cx| {
            super::TextInput::new("", "Player name", cx)
                .accessible_id("launch-offline-name")
                .accessible_label("Offline player name")
        });
        cx.observe(&name, Self::launch_name_changed).detach();
        self.show_dialog(
            Dialog::OfflineLaunch {
                allow_invalid: false,
                rejected_name: None,
                id: instance.id,
                uuid: instance.uuid,
                name,
            },
            cx,
        );
    }

    pub(super) fn open_demo_launch(&mut self, instance: Instance, cx: &mut Context<Self>) {
        if !instance.supports_demo {
            self.report_error("This instance does not support demo mode.".into(), cx);
            return;
        }
        let name = cx.new(|cx| {
            super::TextInput::new("", "Player name", cx)
                .accessible_id("launch-demo-name")
                .accessible_label("Demo player name")
        });
        cx.observe(&name, Self::launch_name_changed).detach();
        self.show_dialog(
            Dialog::DemoLaunch {
                allow_invalid: false,
                rejected_name: None,
                id: instance.id,
                uuid: instance.uuid,
                name,
            },
            cx,
        );
    }

    fn launch_name_changed(
        &mut self,
        input: gpui::Entity<super::TextInput>,
        cx: &mut Context<Self>,
    ) {
        if let Some(
            Dialog::OfflineLaunch {
                name,
                rejected_name,
                ..
            }
            | Dialog::DemoLaunch {
                name,
                rejected_name,
                ..
            },
        ) = &mut self.dialog
            && name == &input
            && rejected_name.as_deref() != Some(input.read(cx).value())
        {
            *rejected_name = None;
        }
        cx.notify();
    }

    pub(super) fn submit_named_launch(&mut self, cx: &mut Context<Self>) {
        let (id, uuid, name, allow_invalid_username, rejected_name, demo) = match &mut self.dialog {
            Some(Dialog::OfflineLaunch {
                id,
                uuid,
                name,
                allow_invalid,
                rejected_name,
            }) => (id, uuid, name, *allow_invalid, rejected_name, false),
            Some(Dialog::DemoLaunch {
                id,
                uuid,
                name,
                allow_invalid,
                rejected_name,
            }) => (id, uuid, name, *allow_invalid, rejected_name, true),
            _ => return,
        };
        let name = name.read(cx).value();
        if name.is_empty() {
            return;
        }
        if !launch_name_allowed(name, allow_invalid_username) {
            *rejected_name = Some(name.to_owned());
            cx.notify();
            return;
        }
        let (id, uuid) = (id.clone(), uuid.clone());
        let (offline_name, demo_name) = if demo {
            (None, Some(name.to_owned()))
        } else {
            (Some(name.to_owned()), None)
        };
        self.close_dialog(cx);
        let home = self.home;
        cx.defer(move |cx| {
            let _ = home.update(cx, |workspace, window, cx| {
                if !workspace.instances.iter().any(|instance| {
                    instance.id == id
                        && instance.uuid == uuid
                        && !instance.locked
                        && (!demo || instance.supports_demo)
                }) || workspace.session_for(&id).is_some()
                {
                    workspace.report_error(
                        "The requested instance changed. Launch the instance again.".into(),
                        cx,
                    );
                    return;
                }
                workspace.launch_with_options(
                    &id,
                    None,
                    window.viewport_size(),
                    super::LaunchOptions {
                        offline_name,
                        allow_invalid_username,
                        demo_name,
                        expected_uuid: Some(&uuid),
                        ..Default::default()
                    },
                    cx,
                );
            });
        });
    }
}

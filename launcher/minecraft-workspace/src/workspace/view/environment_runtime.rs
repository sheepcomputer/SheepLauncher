use super::{Workspace, color, control};
use crate::workspace::{Restart, Tab, environment_runtime::Run};
use gpui::{Context, Div, Role, div, prelude::*, px};

const ROW: f32 = 38.;

impl Workspace {
    pub(super) fn environment_strip(&self, cx: &Context<Self>) -> Option<(Div, f32)> {
        let selected = self
            .selected_session()
            .and_then(|s| s.preparation.environment.as_ref());
        let run = self
            .environment_runs
            .iter()
            .find(|run| selected.is_some_and(|client| client.environment_id == run.env.id))
            .or_else(|| {
                self.environment_runs
                    .iter()
                    .find(|run| !run.failures.is_empty())
            })?;
        let id = run.env.id.clone();
        let expanded = self.environment_menu.as_ref() == Some(&id);
        let enabled = !self.busy && !self.toolbar_menu_blocked() && self.sheep_backend().is_some();
        let sessions = self
            .sessions
            .iter()
            .filter(|s| {
                s.preparation
                    .environment
                    .as_ref()
                    .is_some_and(|c| c.environment_id == id)
            })
            .collect::<Vec<_>>();
        let ready = enabled && !sessions.iter().any(|s| s.launch_stop_pending());
        let menu_id = id.clone();
        let menu = control("environment-actions", "Actions", enabled)
            .on_workspace_action(cx, move |workspace, _, cx| {
                workspace.environment_menu =
                    if workspace.environment_menu.as_ref() == Some(&menu_id) {
                        None
                    } else {
                        Some(menu_id.clone())
                    };
                cx.notify();
            })
            .aria_expanded(expanded);
        let status = div()
            .id("environment-status")
            .accessibility_id("environment-status")
            .role(Role::Status)
            .aria_label(run.env.name.clone())
            .max_w(px(170.))
            .truncate()
            .child(run.env.name.clone());
        let mut row = div()
            .id("environment-players")
            .flex()
            .items_center()
            .gap_2()
            .flex_1()
            .min_w_0()
            .overflow_x_scroll();
        for player in &run.env.players {
            let session = sessions.iter().find(|s| {
                s.preparation
                    .environment
                    .as_ref()
                    .is_some_and(|c| c.player_id == player.id)
            });
            let label = if let Some(session) = session {
                let state = if !matches!(session.restart, Restart::None) {
                    "Restarting"
                } else if session.canceling_preparation {
                    "Stopping"
                } else if session.game.is_none() {
                    "Starting"
                } else {
                    "Running"
                };
                format!("{} · {state}", player.name)
            } else if let Some(error) = run.failures.get(&player.id) {
                format!("{} · Failed · {error}", player.name)
            } else {
                continue;
            };
            let key = format!("environment-player/{}", player.id);
            let element = div()
                .id(key.clone())
                .accessibility_id(key)
                .flex_none()
                .aria_label(label.clone())
                .child(label);
            if let Some(session) = session {
                let tab = Tab::Game(session.key.clone());
                let element = element
                    .role(Role::Button)
                    .aria_selected(&tab == self.tabs.selected())
                    .when(&tab == self.tabs.selected(), |e| {
                        e.text_color(color("window.accent"))
                    });
                row = row.child(if enabled {
                    super::workspace_button_action(element, cx, move |workspace, _, cx| {
                        if workspace.pane_session(&tab).is_some() {
                            if workspace.tabs.tab_id(&tab).is_none() {
                                workspace.tabs.open_game(tab.clone(), None);
                            }
                            workspace.select_tab(tab.clone(), cx);
                        }
                    })
                } else {
                    super::disabled_control(element)
                });
            } else {
                row = row.child(
                    element
                        .role(Role::Status)
                        .text_color(color("window.danger")),
                );
            }
        }
        let bar = div()
            .flex()
            .items_center()
            .h(px(ROW))
            .px_2()
            .gap_3()
            .child(menu)
            .child(status)
            .child(row);
        let strip = div()
            .flex_none()
            .bg(super::theme::launcher_color())
            .text_size(px(13.))
            .child(bar)
            .when(expanded, |strip| {
                strip.child(self.environment_actions(run, ready, !sessions.is_empty(), cx))
            });
        Some((strip, if expanded { ROW * 2. } else { ROW }))
    }

    fn environment_actions(
        &self,
        run: &Run,
        ready: bool,
        active: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let id = run.env.id.clone();
        let retry = id.clone();
        let restore = id.clone();
        let env = run.env.clone();
        let mut actions = div()
            .id("environment-action-menu")
            .accessibility_id("environment-action-menu")
            .role(Role::Group)
            .aria_label("Environment actions")
            .h(px(ROW))
            .flex()
            .items_center()
            .px_2()
            .gap_2()
            .overflow_x_scroll()
            .child(
                control("environment-add-player", "Add Player", ready && active)
                    .on_workspace_action(cx, move |workspace, _, cx| {
                        workspace.open_environment_add_player(env.clone(), cx)
                    }),
            )
            .child(
                control(
                    "environment-restore-layout",
                    "Restore Layout",
                    ready && active,
                )
                .on_workspace_action(cx, move |workspace, _, cx| {
                    workspace.arrange_environment(&restore, cx)
                }),
            )
            .child(
                control(
                    "environment-restart-crashed",
                    "Restart Crashed",
                    ready && !run.failures.is_empty(),
                )
                .on_workspace_action(cx, move |workspace, window, cx| {
                    workspace.retry_environment(&retry, window, cx)
                }),
            );
        for (key, label, restart, reconnect, enabled) in [
            (
                "environment-restart-all",
                "Restart All Clients",
                true,
                false,
                active,
            ),
            (
                "environment-reconnect-all",
                "Restart and Reconnect All",
                true,
                true,
                active && run.env.server.is_some(),
            ),
            ("environment-stop", "Stop Environment", false, false, true),
        ] {
            let id = id.clone();
            actions = actions.child(control(key, label, ready && enabled).on_workspace_action(
                cx,
                move |workspace, window, cx| {
                    workspace.manage_environment(&id, restart, reconnect, window, cx)
                },
            ));
        }
        actions
    }
}

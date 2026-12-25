use super::{Workspace, color};
use crate::workspace::{Restart, Tab};
use gpui::{Context, Div, Role, div, prelude::*, px};

const ROW: f32 = 38.;

impl Workspace {
    pub(super) fn environment_strip(&self, cx: &Context<Self>) -> Option<(Div, f32)> {
        let run = self.environment_for_controls()?;
        let id = &run.env.id;
        let enabled = !self.busy && !self.toolbar_menu_blocked() && self.sheep_backend().is_some();
        let sessions = self
            .sessions
            .iter()
            .filter(|s| {
                s.preparation
                    .environment
                    .as_ref()
                    .is_some_and(|c| &c.environment_id == id)
            })
            .collect::<Vec<_>>();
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
            .when(self.toolbar.layout != super::Layout::Above, |bar| {
                bar.pl(px(super::BELOW_WINDOW_CHROME_WIDTH
                    + super::window_controls_inset(self.pane_appearance)))
            })
            .child(status)
            .child(row);
        Some((
            bar.bg(super::theme::launcher_color())
                .text_size(px(13.))
                .flex_none(),
            ROW,
        ))
    }
}

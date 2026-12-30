use super::*;
use crate::{client::QuickPlay, workspace::Tab};
use std::collections::HashSet;

fn section(label: &'static str, id: &'static str, rows: Div) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_2()
        .child(crate::workspace::editor::section_title(label).accessibility_id(id))
        .child(rows)
}

fn row(id: String, label: SharedString, value: String, divided: bool, player: bool) -> Div {
    let accessible = if player {
        label.clone()
    } else {
        format!("{label} {value}").into()
    };
    shell::card_row(divided).child(
        shell::setting_row()
            .id(id.clone())
            .accessibility_id(id)
            .role(Role::Status)
            .aria_label(accessible)
            .when(player, |row| row.aria_description(value.clone()))
            .child(div().min_w_0().truncate().child(label))
            .child(
                div()
                    .ml_auto()
                    .min_w_0()
                    .truncate()
                    .text_color(color("window.mutedText"))
                    .child(value),
            ),
    )
}

impl EnvironmentWindow {
    pub(super) fn artwork(&self, env: &Environment, cx: &Context<Self>) -> Div {
        let owner = self.owner.upgrade();
        let workspace = owner.as_ref().map(|owner| owner.read(cx));
        let icon = workspace.map_or("grass", |w| w.environment_icon_key(env));
        crate::icons::library_thumbnail(
            workspace.and_then(Workspace::workspace_store),
            icon,
            gpui::rems(0.375),
        )
    }

    fn state(&self, env: &Environment, cx: &Context<Self>) -> (&'static str, bool, bool) {
        self.owner
            .read_with(cx, |w, _| {
                let ready = w.library_ready();
                let run = w.environment_runs.iter().find(|run| run.env.id == env.id);
                let mut sessions = w
                    .sessions
                    .iter()
                    .filter(|session| {
                        session
                            .preparation
                            .environment
                            .as_ref()
                            .is_some_and(|client| client.environment_id == env.id)
                    })
                    .peekable();
                let active = sessions.peek().is_some();
                let status = if run.is_some_and(|run| !run.failures.is_empty()) {
                    "Failed"
                } else if sessions.any(|s| s.game.is_none()) {
                    "Starting"
                } else if active {
                    "Running"
                } else {
                    "Stopped"
                };
                (status, active, ready && (active || run.is_none()))
            })
            .unwrap_or(("Unavailable", false, false))
    }

    pub(super) fn overview_nav(&self, draft: &Draft, cx: &Context<Self>) -> Stateful<Div> {
        let active = self.page == Page::Overview;
        let id = "environment-nav-overview";
        let (status, _, _) = self.state(&draft.env, cx);
        let row = shell::row(
            id,
            translate("Overview"),
            Some(translate(status)),
            self.artwork(&draft.env, cx).size(px(32.)),
            active,
        )
        .h(px(48.))
        .aria_description(translate(status))
        .when(active, |row| {
            row.aria_label(format!(
                "{}, {}",
                translate("Overview"),
                translate("selected")
            ))
        });
        shell::action(row, id, !self.busy, cx, |this, w, cx| {
            this.select_page(Page::Overview, w, cx)
        })
    }

    pub(super) fn overview_launch(&self, draft: &Draft, cx: &Context<Self>) -> Stateful<Div> {
        let (_, active, ready) = self.state(&draft.env, cx);
        let label = if active { "Show Games" } else { "Launch" };
        let id = "environment-overview-launch";
        let enabled = !self.busy && ready && self.validate(&draft.value(cx), cx).is_ok();
        let target = draft.env.id.clone();
        shell::dropdown_action(
            primary(id, label, enabled),
            id,
            enabled,
            false,
            cx,
            move |this, _, cx| {
                this.pending_save = None;
                this.autosave(cx);
                if this.error.is_some() {
                    return;
                }
                let Ok(home) = this.owner.read_with(cx, |workspace, _| workspace.home) else {
                    return;
                };
                let id = target.clone();
                cx.defer(move |cx| {
                    let _ = home.update(cx, |workspace, window, cx| {
                        window.activate_window();
                        if let Some(session) = workspace.sessions.iter().find(|s| {
                            s.preparation
                                .environment
                                .as_ref()
                                .is_some_and(|client| client.environment_id == id)
                        }) {
                            let tab = Tab::Game(session.key.clone());
                            if workspace.tabs.tab_id(&tab).is_none() {
                                workspace.tabs.open_game(tab.clone(), None);
                            }
                            workspace.select_tab(tab, cx);
                        } else if !active
                            && let Some(env) = workspace
                                .environment_cards
                                .iter()
                                .find(|e| e.id == id)
                                .cloned()
                        {
                            workspace.launch_environment(env, window, cx);
                        }
                    });
                });
            },
        )
    }

    pub(super) fn overview(&self, draft: &Draft, cx: &Context<Self>) -> Div {
        let env = draft.value(cx);
        let owner = self.owner.upgrade();
        let workspace = owner.as_ref().map(|owner| owner.read(cx));
        let enabled = env.players.iter().filter(|p| p.enabled);
        let instances = enabled
            .clone()
            .map(|p| p.instance_uuid.as_str())
            .collect::<HashSet<_>>();
        let details = [
            (
                "accounts",
                "Accounts",
                format!(
                    "{} {} {}",
                    enabled.count(),
                    translate("of"),
                    env.players.len()
                ),
            ),
            ("instances", "Instances", instances.len().to_string()),
            ("layout", "Layout", layout_label(env.layout).to_string()),
        ];
        let summary = shell::card()
            .flex_none()
            .children(
                details
                    .into_iter()
                    .enumerate()
                    .map(|(index, (key, label, value))| {
                        row(
                            format!("environment-overview-{key}"),
                            translate(label),
                            value,
                            index > 0,
                            false,
                        )
                    }),
            );
        let accounts = shell::card()
            .flex_none()
            .children(env.players.iter().enumerate().map(|(index, p)| {
                let instance = workspace
                    .and_then(|w| w.instances.iter().find(|i| i.uuid == p.instance_uuid))
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| translate("Missing instance").to_string());
                let profile = workspace
                    .and_then(|w| w.environment_profile(p).ok())
                    .map(|a| a.display_name())
                    .unwrap_or_else(|| translate("Unavailable").to_string());
                let value = if p.enabled {
                    format!("{instance} · {profile}")
                } else {
                    format!("{instance} · {profile} · {}", translate("Disabled"))
                };
                row(
                    format!("environment-overview-player-{}", draft.players[index].index),
                    p.name.clone().into(),
                    value,
                    index > 0,
                    true,
                )
            }));
        let quick_play = shell::card()
            .flex_none()
            .children(env.players.iter().enumerate().map(|(index, player)| {
                let instance = workspace
                    .and_then(|w| w.instances.iter().find(|i| i.uuid == player.instance_uuid));
                let value = match instance.map(|i| &i.quick_play) {
                    Some(Some(QuickPlay::Server(address))) => {
                        format!("{} · {address}", translate("Server"))
                    }
                    Some(Some(
                        QuickPlay::World(world) | QuickPlay::SelectedWorld { name: world, .. },
                    )) => {
                        format!("{} · {world}", translate("World"))
                    }
                    Some(None) => translate("Off").to_string(),
                    None => translate("Missing instance").to_string(),
                };
                row(
                    format!(
                        "environment-overview-quick-play-{}",
                        draft.players[index].index
                    ),
                    player.name.clone().into(),
                    value,
                    index > 0,
                    false,
                )
            }));
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.identity_section(draft, cx))
            .child(section(
                "Environment Information",
                "environment-overview-information",
                summary,
            ))
            .child(section(
                "Accounts",
                "environment-overview-accounts-heading",
                accounts,
            ))
            .child(section(
                "Quick Play",
                "environment-overview-quick-play-heading",
                quick_play,
            ))
    }
}

use super::{
    ConsoleBehavior, LaunchOptions, LaunchPreparation, QuickPlay, Restart, Session, Tab, TabTarget,
    Workspace,
    environments::{Environment, Player},
    panes,
};
use gpui::{Context, Pixels, PromptLevel, Size, Window};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone)]
pub(super) struct Client {
    pub environment_id: String,
    pub player_id: String,
    pub profile: String,
}

impl Client {
    fn key(&self) -> PathBuf {
        PathBuf::from("environment")
            .join(&self.environment_id)
            .join(&self.player_id)
    }
}

pub(super) struct Run {
    pub env: Environment,
    pub failures: HashMap<String, String>,
}

impl Workspace {
    pub(super) fn launch_environment(
        &mut self,
        env: Environment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.environment_runs.iter().any(|run| run.env.id == env.id) {
            self.arrange_environment(&env.id, cx);
            return;
        }
        let players = env
            .players
            .iter()
            .filter(|player| player.enabled)
            .collect::<Vec<_>>();
        let target = env.auto_connect.then(|| env.server.clone()).flatten();
        let clients = match self.prepare_environment(&env, &players, target.is_some()) {
            Ok(clients) => clients,
            Err(error) => return self.report_error(error, cx),
        };
        let id = env.id.clone();
        self.environment_runs.push(Run {
            env,
            failures: HashMap::new(),
        });
        self.start_environment_clients(&id, clients, target, window.viewport_size(), cx);
    }

    pub(super) fn add_environment_player(
        &mut self,
        env: Environment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self
            .environment_runs
            .iter()
            .position(|run| run.env.id == env.id)
        else {
            return self.report_error("The environment has ended.".into(), cx);
        };
        let run = &self.environment_runs[index];
        let Some(player) = env
            .players
            .last()
            .filter(|p| p.enabled && !run.env.players.iter().any(|old| old.id == p.id))
        else {
            return self.report_error("Choose a new, enabled player.".into(), cx);
        };
        let mut updated = run.env.clone();
        updated.players.push(player.clone());
        let target = updated
            .auto_connect
            .then(|| updated.server.clone())
            .flatten();
        let clients = match self.prepare_environment(&updated, &[player], target.is_some()) {
            Ok(clients) => clients,
            Err(error) => return self.report_error(error, cx),
        };
        self.environment_runs[index].env = updated;
        self.start_environment_clients(&env.id, clients, target, window.viewport_size(), cx);
    }

    pub(super) fn environment_profile(
        &self,
        player: &Player,
    ) -> Result<&crate::backend::Account, String> {
        let instance = self
            .instances
            .iter()
            .find(|i| i.uuid == player.instance_uuid)
            .ok_or_else(|| format!("Choose an available instance for {}.", player.name))?;
        player
            .account_id
            .as_deref()
            .or(instance.instance_account_id.as_deref())
            .or_else(|| self.active_account().map(|a| a.id.as_str()))
            .and_then(|id| {
                self.profiles()
                    .iter()
                    .find(|a| a.id == id && a.launch_eligible)
            })
            .ok_or_else(|| format!("Choose an eligible account for {}.", player.name))
    }

    fn prepare_environment(
        &self,
        env: &Environment,
        players: &[&Player],
        connect: bool,
    ) -> Result<Vec<Client>, String> {
        env.validate()?;
        if self.busy || self.sheep_backend().is_none() {
            return Err("The launcher is busy or unavailable.".into());
        }
        if let Some(error) = &self.sheep.account_error {
            return Err(error.clone());
        }
        let mut clients: Vec<Client> = Vec::new();
        for player in players {
            let profile = self.environment_profile(player)?;
            if (connect && clients.iter().any(|c| c.profile == profile.id))
                || self.sessions.iter().any(|session| {
                    session
                        .preparation
                        .environment
                        .as_ref()
                        .is_some_and(|client| {
                            client.profile == profile.id
                                && (connect || session.preparation.target.is_some())
                        })
                })
            {
                return Err(format!(
                    "Choose a different account for {} before joining a server.",
                    player.name
                ));
            }
            clients.push(Client {
                environment_id: env.id.clone(),
                player_id: player.id.clone(),
                profile: profile.id.clone(),
            });
        }
        self.check_environment_memory(&players.iter().map(|p| (*p).clone()).collect::<Vec<_>>())?;
        Ok(clients)
    }

    fn start_environment_clients(
        &mut self,
        id: &str,
        clients: Vec<Client>,
        target: Option<String>,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self
            .environment_runs
            .iter_mut()
            .find(|run| run.env.id == id)
        else {
            return;
        };
        for client in &clients {
            run.failures.remove(&client.player_id);
        }
        let games = run
            .env
            .players
            .iter()
            .filter_map(|player| {
                clients
                    .iter()
                    .chain(
                        self.sessions
                            .iter()
                            .filter_map(|s| s.preparation.environment.as_ref()),
                    )
                    .find(|c| c.environment_id == id && c.player_id == player.id)
                    .map(|client| Tab::Game(client.key()))
            })
            .collect::<Vec<_>>();
        self.tabs.arrange_environment(&games, run.env.layout);
        self.environment_menu = None;
        for client in clients {
            self.relaunch_environment_client(
                &client,
                target.clone().map(QuickPlay::Server),
                viewport,
                cx,
            );
        }
        self.tab_selected(cx);
    }

    pub(super) fn relaunch_environment_client(
        &mut self,
        client: &Client,
        target: Option<QuickPlay>,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let key = client.key();
        let game = Tab::Game(key.clone());
        let Some(tab_id) = self.tabs.tab_id(&game) else {
            self.environment_exit(client, None);
            return;
        };
        let result = self.start_environment_client(client, target, viewport, tab_id, cx);
        if let Err(error) = result {
            self.tabs.remove(&game);
            self.environment_exit(client, Some(error));
            self.publish_selection();
            cx.notify();
        }
    }

    fn start_environment_client(
        &mut self,
        client: &Client,
        target: Option<QuickPlay>,
        viewport: Size<Pixels>,
        tab_id: u64,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let player = self
            .environment_runs
            .iter()
            .find(|run| run.env.id == client.environment_id)
            .and_then(|run| run.env.players.iter().find(|p| p.id == client.player_id))
            .ok_or("The player is unavailable.")?;
        let instance = self
            .instances
            .iter()
            .find(|i| i.uuid == player.instance_uuid)
            .ok_or("The source instance is unavailable.")?;
        let window_id = crate::macos::overview_window_id();
        let selection = self
            .selection
            .as_ref()
            .map_err(|_| "Couldn’t initialize the game tab controls.")?;
        if window_id == 0 || !crate::macos::track_overview_geometry(selection.path()) {
            return Err("Couldn’t track the launcher’s native window.".into());
        }
        let key = client.key();
        let [mut width, height] = Self::pane_area(
            viewport,
            self.pane_insets,
            self.fullscreen_chrome.map_or(0., |(_, inset)| inset),
        );
        if self.game_sidebar_open && self.instance_sidebar_fits(width) {
            width -= Self::sidebar_extent(width);
        }
        let [width, height] = panes::layout_size([width, height], self.pane_appearance);
        let (_, layout) = self
            .tabs
            .layout_for_tab(tab_id, width, height)
            .ok_or("The game tab has closed.")?;
        let rect = layout
            .rect(&Tab::Game(key.clone()))
            .ok_or("The player pane is hidden.")?;
        let [width, height] = panes::game_size(rect, [width, height], self.pane_appearance);
        let tab = TabTarget {
            window_id,
            top_inset: self.pane_insets[1] as f64,
            width: width.max(64.) as u32,
            height: height.max(64.) as u32,
            selection_path: selection.path().to_owned(),
        };
        let backend_id = self.sheep.next_launch();
        let uuid = instance.uuid.clone();
        let id = instance.id.clone();
        self.sessions.push(Session {
            restart: Restart::None,
            canceling_preparation: false,
            preparation: LaunchPreparation {
                environment: Some(client.clone()),
                target: target.clone(),
                profile: Some(client.profile.clone()),
            },
            deferred_start_error: None,
            temporary_player_name: false,
            uuid: uuid.clone(),
            id: id.clone(),
            key: key.clone(),
            name: player.name.clone(),
            game: None,
            backend_id: backend_id.clone(),
            progress: None,
            replaced_tab: None,
            console: ConsoleBehavior {
                show_on_launch: false,
                show_on_error: false,
                close_on_exit: false,
            },
            profiler_wait: None,
            hide_launcher_pending: false,
            quit_after_game_stop: false,
        });
        crate::launch::console::begin(&key, false);
        self.start_sheep_game(
            &backend_id,
            &id,
            &key,
            &tab,
            LaunchOptions {
                environment: Some(client),
                target,
                expected_uuid: Some(&uuid),
                ..Default::default()
            },
            cx,
        );
        Ok(())
    }

    pub(super) fn environment_exit(&mut self, client: &Client, error: Option<String>) {
        let Some(index) = self
            .environment_runs
            .iter()
            .position(|run| run.env.id == client.environment_id)
        else {
            return;
        };
        let run = &mut self.environment_runs[index];
        if let Some(error) = error {
            run.failures.insert(client.player_id.clone(), error);
        } else if run.failures.is_empty()
            && !self.sessions.iter().any(|s| {
                s.preparation
                    .environment
                    .as_ref()
                    .is_some_and(|c| c.environment_id == client.environment_id)
            })
        {
            self.environment_runs.remove(index);
        }
    }

    pub(super) fn arrange_environment(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(run) = self.environment_runs.iter().find(|run| run.env.id == id) else {
            return;
        };
        let games = run
            .env
            .players
            .iter()
            .filter_map(|player| {
                self.sessions
                    .iter()
                    .find(|s| {
                        s.preparation
                            .environment
                            .as_ref()
                            .is_some_and(|c| c.environment_id == id && c.player_id == player.id)
                    })
                    .map(|session| Tab::Game(session.key.clone()))
            })
            .collect::<Vec<_>>();
        self.tabs.arrange_environment(&games, run.env.layout);
        self.environment_menu = None;
        self.tab_selected(cx);
    }

    pub(super) fn retry_environment(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self.environment_runs.iter().find(|run| run.env.id == id) else {
            return;
        };
        let players = run
            .env
            .players
            .iter()
            .filter(|p| run.failures.contains_key(&p.id))
            .collect::<Vec<_>>();
        let target = run
            .env
            .auto_connect
            .then(|| run.env.server.clone())
            .flatten();
        let clients = match self.prepare_environment(&run.env, &players, target.is_some()) {
            Ok(clients) => clients,
            Err(error) => return self.report_error(error, cx),
        };
        self.start_environment_clients(id, clients, target, window.viewport_size(), cx);
    }

    pub(super) fn manage_environment(
        &mut self,
        id: &str,
        restart: bool,
        reconnect: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self.environment_runs.iter().find(|run| run.env.id == id) else {
            return;
        };
        let clients = self
            .sessions
            .iter()
            .filter(|s| {
                s.preparation
                    .environment
                    .as_ref()
                    .is_some_and(|c| c.environment_id == id)
            })
            .map(|s| s.backend_id.clone())
            .collect::<Vec<_>>();
        let target = if reconnect {
            run.env.server.clone()
        } else {
            None
        };
        if restart && clients.is_empty() {
            return;
        }
        if reconnect {
            let mut profiles = std::collections::HashSet::new();
            let duplicate = self
                .sessions
                .iter()
                .filter_map(|s| s.preparation.environment.as_ref())
                .any(|client| client.environment_id == id && !profiles.insert(&client.profile));
            let conflict = self
                .sessions
                .iter()
                .filter_map(|s| s.preparation.environment.as_ref())
                .any(|client| client.environment_id != id && profiles.contains(&client.profile));
            if target.is_none() || duplicate || conflict {
                return self.report_error(
                    "Set a server and choose distinct accounts before reconnecting.".into(),
                    cx,
                );
            }
        }
        let title = if reconnect {
            "Restart clients and reconnect?"
        } else if restart {
            "Restart all clients?"
        } else {
            "Stop environment?"
        };
        let detail = if clients.is_empty() {
            "Dismiss the launch failures?"
        } else {
            "This will force stop running games and cancel pending launches. Unsaved progress may be lost."
        };
        let viewport = window.viewport_size();
        let id = id.to_owned();
        let reply = window.prompt(
            PromptLevel::Warning,
            title,
            Some(detail),
            &["Cancel", "Continue"],
            cx,
        );
        cx.spawn(async move |workspace, cx| {
            if reply.await != Ok(1) {
                return;
            }
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.environment_menu = None;
                if !restart {
                    if let Some(run) = workspace
                        .environment_runs
                        .iter_mut()
                        .find(|run| run.env.id == id)
                    {
                        run.failures.clear();
                    }
                    if !workspace.sessions.iter().any(|s| {
                        s.preparation
                            .environment
                            .as_ref()
                            .is_some_and(|c| c.environment_id == id)
                    }) {
                        workspace.environment_runs.retain(|run| run.env.id != id);
                    }
                }
                for launch_id in clients {
                    let Some(session) = workspace
                        .sessions
                        .iter_mut()
                        .find(|s| s.backend_id == launch_id)
                    else {
                        continue;
                    };
                    if restart {
                        if let Some(server) = &target {
                            session.preparation.target = Some(QuickPlay::Server(server.clone()));
                        }
                        workspace.restart_game(launch_id, viewport, cx);
                    } else {
                        workspace.cancel_launch(launch_id, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

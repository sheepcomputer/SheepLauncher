use super::{
    ConsoleBehavior, LaunchOptions, LaunchPreparation, QuickPlay, Restart, Session, Tab, TabTarget,
    Workspace,
    environments::{Environment, Player},
    panes,
};
use gpui::{Context, Pixels, PromptLevel, Size, Window};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

#[derive(Clone)]
pub(super) struct Client {
    pub environment_id: String,
    pub player_id: String,
    pub profile: String,
    joins_server: bool,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EnvironmentAction {
    AddPlayer,
    RestoreLayout,
    RestartCrashed,
    RestartAll,
    Stop,
}

impl EnvironmentAction {
    pub(super) const ALL: [Self; 5] = [
        Self::AddPlayer,
        Self::RestoreLayout,
        Self::RestartCrashed,
        Self::RestartAll,
        Self::Stop,
    ];

    pub(super) fn command(self) -> (&'static str, &'static str) {
        match self {
            Self::AddPlayer => ("palette-environment-add-player", "Add Player"),
            Self::RestoreLayout => ("palette-environment-restore-layout", "Restore Layout"),
            Self::RestartCrashed => ("palette-environment-restart-crashed", "Restart Crashed"),
            Self::RestartAll => ("palette-environment-restart-all", "Restart All Clients"),
            Self::Stop => ("palette-environment-stop", "Stop Environment"),
        }
    }
}

impl Workspace {
    pub(super) fn environment_for_controls(&self) -> Option<&Run> {
        let selected = self
            .selected_session()
            .and_then(|s| s.preparation.environment.as_ref());
        self.environment_runs
            .iter()
            .find(|run| selected.is_some_and(|client| client.environment_id == run.env.id))
            .or_else(|| {
                self.environment_runs
                    .iter()
                    .find(|run| !run.failures.is_empty())
            })
    }

    pub(super) fn environment_action_available(
        &self,
        run: &Run,
        action: EnvironmentAction,
    ) -> bool {
        if self.busy || self.dialog.is_some() || self.sheep_backend().is_none() {
            return false;
        }
        let mut active = false;
        for session in self.sessions.iter().filter(|session| {
            session
                .preparation
                .environment
                .as_ref()
                .is_some_and(|client| client.environment_id == run.env.id)
        }) {
            if session.launch_stop_pending() {
                return false;
            }
            active = true;
        }
        match action {
            EnvironmentAction::AddPlayer
            | EnvironmentAction::RestoreLayout
            | EnvironmentAction::RestartAll => active,
            EnvironmentAction::RestartCrashed => !run.failures.is_empty(),
            EnvironmentAction::Stop => true,
        }
    }

    pub(super) fn run_environment_action(
        &mut self,
        id: &str,
        action: EnvironmentAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self
            .environment_for_controls()
            .filter(|run| run.env.id == id && self.environment_action_available(run, action))
        else {
            return;
        };
        match action {
            EnvironmentAction::AddPlayer => self.open_environment_add_player(run.env.clone(), cx),
            EnvironmentAction::RestoreLayout => self.arrange_environment(id, cx),
            EnvironmentAction::RestartCrashed => self.retry_environment(id, window, cx),
            EnvironmentAction::RestartAll => self.manage_environment(id, true, window, cx),
            EnvironmentAction::Stop => self.manage_environment(id, false, window, cx),
        }
    }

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
        let clients = match self.prepare_environment(&env, &players) {
            Ok(clients) => clients,
            Err(error) => return self.report_error(error, cx),
        };
        let id = env.id.clone();
        self.environment_runs.push(Run {
            env,
            failures: HashMap::new(),
        });
        self.start_environment_clients(&id, clients, window.viewport_size(), cx);
    }

    pub(super) fn add_environment_player(
        &mut self,
        env: Environment,
        saved: Option<&Environment>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let index = self
            .environment_runs
            .iter()
            .position(|run| run.env.id == env.id)
            .ok_or("The environment has ended.")?;
        let run = &self.environment_runs[index];
        let player = env
            .players
            .last()
            .filter(|p| p.enabled && !run.env.players.iter().any(|old| old.id == p.id))
            .ok_or("Choose a new, enabled player.")?;
        let mut updated = run.env.clone();
        updated.players.push(player.clone());
        let clients = self.prepare_environment(&updated, &[player])?;
        if let Some(original) = saved {
            let index = self
                .environment_cards
                .iter()
                .position(|card| card == original)
                .ok_or("The environment changed. Reopen Add Player and try again.")?;
            let mut definition = original.clone();
            definition.players.push(player.clone());
            self.save_environment(Some(original), &definition)?;
            self.environment_cards[index] = definition;
        }
        self.environment_runs[index].env = updated;
        self.start_environment_clients(&env.id, clients, window.viewport_size(), cx);
        Ok(())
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
    ) -> Result<Vec<Client>, String> {
        env.validate()?;
        if !self.library_ready() {
            return Err("The launcher is busy or unavailable.".into());
        }
        if let Some(error) = &self.sheep.account_error {
            return Err(error.clone());
        }
        let mut server_profiles: HashSet<_> = self
            .sessions
            .iter()
            .filter_map(|session| session.preparation.environment.as_ref())
            .filter(|client| client.joins_server)
            .map(|client| client.profile.as_str())
            .collect();
        let mut clients = Vec::new();
        let mut requested = Vec::new();
        for player in players {
            let profile = self.environment_profile(player)?;
            let instance = self
                .instances
                .iter()
                .find(|instance| instance.uuid == player.instance_uuid)
                .ok_or("The source instance is unavailable.")?;
            let joins_server = matches!(instance.quick_play, Some(QuickPlay::Server(_)));
            requested.push((
                player.id.as_str(),
                instance.id.as_str(),
                instance.uuid.as_str(),
            ));
            if joins_server && !server_profiles.insert(profile.id.as_str()) {
                return Err(format!(
                    "Choose a different account for {} before joining a server.",
                    player.name
                ));
            }
            clients.push(Client {
                environment_id: env.id.clone(),
                player_id: player.id.clone(),
                profile: profile.id.clone(),
                joins_server,
            });
        }
        self.sheep_backend()
            .ok_or("The launcher is unavailable.")?
            .check_environment_memory(&env.id, requested.into_iter())?;
        Ok(clients)
    }

    fn start_environment_clients(
        &mut self,
        id: &str,
        clients: Vec<Client>,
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
        for client in clients {
            self.relaunch_environment_client(&client, viewport, cx);
        }
        self.tab_selected(cx);
    }

    pub(super) fn relaunch_environment_client(
        &mut self,
        client: &Client,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let key = client.key();
        let game = Tab::Game(key.clone());
        let Some(tab_id) = self.tabs.tab_id(&game) else {
            self.environment_exit(client, None);
            return;
        };
        let result = self.start_environment_client(client, viewport, tab_id, cx);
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
        #[cfg(not(windows))]
        let window_id = crate::platform::overview_window_id();
        #[cfg(not(windows))]
        let selection = self
            .selection
            .as_ref()
            .map_err(|_| "Couldn’t initialize the game tab controls.")?;
        #[cfg(not(windows))]
        if window_id == 0 || !crate::platform::track_overview_geometry(selection.path()) {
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
            #[cfg(not(windows))]
            fullscreen: false,
            #[cfg(not(windows))]
            window_id,
            #[cfg(not(windows))]
            top_inset: self.pane_insets[1] as f64,
            width: width.max(64.) as u32,
            height: height.max(64.) as u32,
            #[cfg(not(windows))]
            selection_path: selection.path().to_owned(),
        };
        let backend_id = self.sheep.next_launch();
        let uuid = instance.uuid.clone();
        let id = instance.id.clone();
        let mut active_client = client.clone();
        active_client.joins_server = matches!(instance.quick_play, Some(QuickPlay::Server(_)));
        self.sessions.push(Session {
            restart: Restart::None,
            canceling_preparation: false,
            preparation: LaunchPreparation {
                environment: Some(active_client),
                target: None,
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
            exit: None,
        });
        crate::launch::console::begin(&key, false);
        self.start_sheep_game(
            &backend_id,
            &id,
            &key,
            &tab,
            LaunchOptions {
                environment: Some(client),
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
        let clients = match self.prepare_environment(&run.env, &players) {
            Ok(clients) => clients,
            Err(error) => return self.report_error(error, cx),
        };
        self.start_environment_clients(id, clients, window.viewport_size(), cx);
    }

    pub(super) fn manage_environment(
        &mut self,
        id: &str,
        restart: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        if restart && clients.is_empty() {
            return;
        }
        let title = if restart {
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
                    if !workspace.sessions.iter().any(|s| s.backend_id == launch_id) {
                        continue;
                    }
                    if restart {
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

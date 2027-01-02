mod creation;
mod overview;

use gpui::{
    Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, PathPromptOptions, Render, Role,
    ScrollHandle, SharedString, Stateful, WeakEntity, Window, WindowBackgroundAppearance, div,
    prelude::*, px,
};

use super::{
    CloseTab, Workspace,
    editor::{button, primary},
    environments::{Environment, Layout, Player, Selection},
    input::TextInput,
    notification::{self, Notification, Position},
    preferences::{shell, translate},
    scrollbar::with_scrollbar,
    theme::{self, color},
    view::add::{dropdown_menu, menu_choice},
};
use crate::{CloseAuxiliaryWindow, platform};

fn export_to_file(
    env: Environment,
    directory: std::path::PathBuf,
    writes: crate::client::BackgroundWrites,
    cx: &mut gpui::App,
) -> gpui::Task<Result<(), String>> {
    let name = env.name.replace(['/', ':'], "-");
    let prompt = cx.prompt_for_new_path(&directory, Some(&format!("{name}.json")));
    cx.spawn(async move |cx| match prompt.await {
        Ok(Ok(Some(path))) => {
            cx.background_spawn(async move {
                writes.run(|| {
                    sheep_engine::environments::export_definition(
                        &directory.join("environments"),
                        &env,
                        &path,
                    )
                })
            })
            .await
        }
        Ok(Ok(None)) => Ok(()),
        _ => Err("Could not open the save panel.".into()),
    })
}

pub(super) enum EditorTarget {
    New(Option<String>),
    Existing(String),
}

impl Workspace {
    pub(super) fn export_environment(&mut self, env: Environment, cx: &mut Context<Self>) {
        let Some(store) = self.workspace_store() else {
            return;
        };
        let export = export_to_file(env, store.root.clone(), self.background_writes.clone(), cx);
        cx.spawn(async move |owner, cx| {
            if let Err(error) = export.await {
                let _ = owner.update(cx, |this, cx| this.report_error(error, cx));
            }
        })
        .detach();
    }

    pub(super) fn new_environment(&mut self, cx: &mut Context<Self>) {
        self.new_environment_in_group(None, cx);
    }

    pub(super) fn new_environment_in_group(
        &mut self,
        group: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.open_environment_settings(EditorTarget::New(group), cx);
    }

    pub(super) fn edit_environment(&mut self, env: Environment, cx: &mut Context<Self>) {
        self.open_environment_settings(EditorTarget::Existing(env.id), cx);
    }

    pub(super) fn open_environment_add_player(&mut self, env: Environment, cx: &mut Context<Self>) {
        if self.opening_add_player {
            return;
        }
        if let Some(handle) = self.add_player_window
            && handle
                .update(cx, |_, window, cx| {
                    cx.activate(true);
                    window.activate_window();
                })
                .is_ok()
        {
            return;
        }
        self.opening_add_player = true;
        let owner = cx.weak_entity();
        let options =
            shell::standard_settings_options(translate("Add Player"), px(620.), px(420.), cx);
        let pending = cx.open_window(options, move |window, app| {
            #[cfg(windows)]
            crate::platform::round_window(window);
            platform::configure_settings_window(window, platform::SettingsWindow::AddPlayer);
            app.new(|cx| {
                let mut editor = EnvironmentWindow::new(owner, cx.focus_handle(), cx);
                editor.edit(env, DraftMode::Player, window, cx);
                cx.activate(true);
                window.activate_window();
                editor
            })
        });
        cx.spawn(async move |owner, cx| {
            let result = pending.await;
            let _ = owner.update(cx, |workspace, cx| {
                workspace.opening_add_player = false;
                match result {
                    Ok(handle) => workspace.add_player_window = Some(handle),
                    Err(error) => workspace.report_error(error.to_string(), cx),
                }
            });
        })
        .detach();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    General,
    Accounts,
}

pub(super) struct EnvironmentWindow {
    page: Page,
    back: Vec<Page>,
    forward: Vec<Page>,
    search: Entity<TextInput>,
    navigation_scroll: ScrollHandle,
    layouts: ScrollHandle,
    preview_scroll: ScrollHandle,
    pending_save: Option<gpui::Task<()>>,
    baseline: Option<Environment>,
    owner: WeakEntity<Workspace>,
    focus: FocusHandle,
    background: Option<WindowBackgroundAppearance>,
    scroll: ScrollHandle,
    list: Vec<Environment>,
    draft: Option<Draft>,
    confirm_delete: Option<Selection>,
    icon_picker: Option<super::creation::CreationIconPicker>,
    menu: Option<String>,
    busy: bool,
    error: Option<String>,
    error_position: Option<Position>,
    dismissals: notification::Dismissals,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DraftMode {
    Create,
    Edit,
    Import,
    Duplicate,
    Player,
}

struct Draft {
    env: Environment,
    name: Entity<TextInput>,
    new_group: Option<Entity<TextInput>>,
    creating_group: bool,
    editing_group: bool,
    group_scroll: ScrollHandle,
    players: Vec<PlayerField>,
    mode: DraftMode,
    next_index: usize,
    keep_player: bool,
}

struct PlayerField {
    player: Player,
    index: usize,
    name: Entity<TextInput>,
}

impl PlayerField {
    fn new(player: Player, index: usize, cx: &mut Context<EnvironmentWindow>) -> Self {
        let name = field(
            &player.name,
            "Player name",
            format!("environment-player-{index}-name"),
            cx,
        );
        Self {
            player,
            index,
            name,
        }
    }
}

fn field(
    value: &str,
    label: &'static str,
    id: impl Into<SharedString>,
    cx: &mut Context<EnvironmentWindow>,
) -> Entity<TextInput> {
    let id = id.into();
    let field = cx.new(|cx| {
        TextInput::new(value, label, cx)
            .accessible_id(id)
            .accessible_label(translate(label))
    });
    let mut previous = value.to_owned();
    let mut composing = false;
    cx.observe(&field, move |view, field, cx| {
        let input = field.read(cx);
        if input.is_composing() {
            composing = true;
            return;
        }
        if !std::mem::take(&mut composing) && input.value() == previous {
            return;
        }
        previous = input.value().to_owned();
        view.error = None;
        if view.draft.as_ref().is_some_and(Draft::autosaves) {
            view.pending_save = Some(cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
                let _ = view.update(cx, |this, cx| this.autosave(cx));
            }));
        }
        cx.notify();
    })
    .detach();
    field
}

impl Draft {
    fn runtime(&self) -> bool {
        self.mode == DraftMode::Player
    }

    fn autosaves(&self) -> bool {
        !matches!(self.mode, DraftMode::Create | DraftMode::Player)
    }

    fn composing(&self, cx: &Context<EnvironmentWindow>) -> bool {
        self.name.read(cx).is_composing()
            || (self.editing_group
                && self
                    .new_group
                    .as_ref()
                    .is_some_and(|field| field.read(cx).is_composing()))
            || self.players.iter().any(|p| p.name.read(cx).is_composing())
    }

    fn value(&self, cx: &Context<EnvironmentWindow>) -> Environment {
        let mut env = self.env.clone();
        env.name = self.name.read(cx).value().trim().to_string();
        if self.mode == DraftMode::Create && env.name.is_empty() {
            env.name.clone_from(&self.env.name);
        }
        let players = self.players.iter().map(|field| {
            let mut player = field.player.clone();
            player.name = field.name.read(cx).value().trim().to_string();
            player
        });
        if !self.runtime() {
            env.players.clear();
        }
        env.players.extend(players);
        env
    }
}

impl EnvironmentWindow {
    pub(super) fn new(
        owner: WeakEntity<Workspace>,
        focus: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            TextInput::search(cx)
                .inline()
                .accessible_label("Search environment settings")
                .accessible_id("environment-search")
        });
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        cx.on_app_quit(|this, cx| {
            this.autosave(cx);
            std::future::ready(())
        })
        .detach();
        let this = Self {
            search,
            back: Vec::new(),
            forward: Vec::new(),
            layouts: ScrollHandle::default(),
            preview_scroll: ScrollHandle::default(),
            navigation_scroll: ScrollHandle::default(),
            pending_save: None,
            baseline: None,
            page: Page::General,
            owner,
            focus,
            background: None,
            scroll: ScrollHandle::default(),
            list: Vec::new(),
            draft: None,
            confirm_delete: None,
            icon_picker: None,
            menu: None,
            busy: false,
            error: None,
            error_position: None,
            dismissals: Default::default(),
        };
        if let Some(owner) = this.owner.upgrade() {
            cx.observe(&owner, |editor, owner, cx| {
                let cards = &owner.read(cx).environment_cards;
                if editor.list != *cards {
                    let cards = cards.clone();
                    if let Some(draft) = &mut editor.draft
                        && !draft.runtime()
                        && let Some(previous) = editor.list.iter().find(|e| e.id == draft.env.id)
                    {
                        if let Some(updated) = cards.iter().find(|e| e.id == previous.id) {
                            if let Some(baseline) = &mut editor.baseline
                                && baseline.players == previous.players
                                && updated.players.starts_with(&previous.players)
                            {
                                for player in &updated.players[previous.players.len()..] {
                                    let field =
                                        PlayerField::new(player.clone(), draft.next_index, cx);
                                    draft.next_index += 1;
                                    draft.players.push(field);
                                    baseline.players.push(player.clone());
                                }
                            }
                            draft.env.group = updated.group.clone();
                            if let Some(baseline) = &mut editor.baseline {
                                baseline.group = updated.group.clone();
                            }
                            if updated.name != previous.name {
                                let name = updated.name.clone();
                                if draft.name.read(cx).value() != name {
                                    draft
                                        .name
                                        .update(cx, |input, cx| input.set_value(name.clone(), cx));
                                }
                                if let Some(baseline) = &mut editor.baseline {
                                    baseline.name = name;
                                }
                            }
                        } else {
                            editor.draft = None;
                            editor.pending_save = None;
                            editor.error = None;
                            editor.menu = None;
                        }
                    }
                    if editor
                        .confirm_delete
                        .as_ref()
                        .is_some_and(|target| !cards.contains(target.environment()))
                    {
                        editor.confirm_delete = None;
                    }
                    editor.list = cards;
                }
                cx.notify();
            })
            .detach();
        }
        this
    }

    pub(super) fn show(
        &mut self,
        target: EditorTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.try_close(cx) {
            return;
        }
        self.draft = None;
        self.menu = None;
        self.confirm_delete = None;
        match target {
            EditorTarget::New(group) => self.edit(
                Environment {
                    group,
                    ..Environment::default()
                },
                DraftMode::Create,
                window,
                cx,
            ),
            EditorTarget::Existing(id) => {
                if let Some(env) = self.list.iter().find(|item| item.id == id).cloned() {
                    self.edit(env, DraftMode::Edit, window, cx);
                }
            }
        }
    }

    pub(super) fn editing(&self) -> bool {
        self.draft.is_some()
    }

    pub(super) fn search(&self) -> Entity<TextInput> {
        self.search.clone()
    }

    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        match self
            .owner
            .read_with(cx, |workspace, _| workspace.environments())
        {
            Ok(Ok(list)) => {
                let _ = self.owner.update(cx, |workspace, cx| {
                    workspace.environment_cards = list.clone();
                    cx.notify();
                });
                self.list = list;
            }
            Ok(Err(error)) => self.error(error, cx),
            Err(error) => self.error(error.to_string(), cx),
        }
        cx.notify();
    }

    fn error(&mut self, error: String, cx: &Context<Self>) {
        self.error = Some(error);
        let position = self
            .owner
            .read_with(cx, |workspace, _| {
                workspace
                    .workspace_store()
                    .and_then(|store| store.read_preferences().ok())
                    .and_then(|config| crate::client::setting(&config, notification::POSITION_KEY))
                    .map_or_else(Position::default, |value| Position::from_key(&value))
            })
            .unwrap_or_default();
        self.error_position = Some(position);
    }

    fn error_popup(&self, error: &str, position: Position, cx: &Context<Self>) -> Div {
        let id = "environment-error-close";
        let dialog = "environment-error-dialog";
        let messages = vec![Notification::new("environment-error", error.to_owned())];
        let duration = self
            .owner
            .read_with(cx, |workspace, _| workspace.pane_motion.duration())
            .ok()
            .flatten();
        let close = self
            .dismissals
            .close(dialog, &messages, duration, |this: &mut Self, cx| {
                this.error_position = None;
                cx.notify();
            });
        self.dismissals.popup(
            dialog,
            translate("Environment error"),
            position,
            messages,
            shell::dropdown_action(
                button(id, "Close", true).aria_label(translate("Dismiss status")),
                id,
                true,
                false,
                cx,
                move |this, _, cx| close(this, cx),
            ),
        )
    }

    fn edit(
        &mut self,
        mut env: Environment,
        mode: DraftMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let runtime = mode == DraftMode::Player;
        if !runtime
            && env.players.len() == 1
            && env.players[0].instance_uuid.is_empty()
            && let Ok(Some(uuid)) = self.owner.read_with(cx, |workspace, _| {
                workspace
                    .sidebar_instance()
                    .or_else(|| workspace.instances.first())
                    .map(|instance| instance.uuid.clone())
            })
        {
            env.players[0].instance_uuid = uuid;
        }
        if mode == DraftMode::Create {
            env.name = self.suggested_name();
            env.icon_key = Some("grass".into());
        }
        let new_group = (!runtime).then(|| {
            let input = cx.new(|cx| {
                TextInput::new("", "Group name", cx)
                    .inline()
                    .accessible_id("environment-new-group-name")
                    .accessible_label(translate("Group name"))
            });
            cx.observe(&input, |_, _, cx| cx.notify()).detach();
            input
        });
        let name = field(&env.name, "Environment name", "environment-name", cx);
        let players: Vec<_> = if runtime {
            vec![PlayerField::new(
                Player {
                    name: format!("Player {}", env.players.len() + 1),
                    instance_uuid: env
                        .players
                        .first()
                        .map(|p| p.instance_uuid.clone())
                        .unwrap_or_default(),
                    ..Player::default()
                },
                0,
                cx,
            )]
        } else {
            env.players
                .iter()
                .cloned()
                .enumerate()
                .map(|(index, player)| PlayerField::new(player, index, cx))
                .collect()
        };
        let saved = mode == DraftMode::Edit;
        if saved {
            window.focus(&self.focus, cx);
        } else {
            let focus = if runtime { &players[0].name } else { &name };
            window.focus(&focus.read(cx).focus_handle(), cx);
        }
        let next_index = players.len();
        self.confirm_delete = None;
        self.page = if saved { Page::Overview } else { Page::General };
        self.back.clear();
        self.forward.clear();
        self.search
            .update(cx, |input, cx| input.set_value(String::new(), cx));
        self.layouts = ScrollHandle::default();
        self.preview_scroll = ScrollHandle::default();
        self.menu = None;
        self.icon_picker = None;
        self.draft = Some(Draft {
            new_group,
            creating_group: false,
            editing_group: false,
            group_scroll: ScrollHandle::new(),
            next_index,
            env,
            name,
            players,
            mode,
            keep_player: runtime,
        });
        self.pending_save = None;
        self.baseline = self.draft.as_ref().and_then(|draft| match draft.mode {
            DraftMode::Edit | DraftMode::Import => Some(draft.value(cx)),
            DraftMode::Player => self
                .owner
                .read_with(cx, |workspace, _| {
                    workspace
                        .environment_cards
                        .iter()
                        .find(|env| env.id == draft.env.id)
                        .cloned()
                })
                .ok()
                .flatten(),
            _ => None,
        });
        self.scroll = ScrollHandle::default();
        self.error = None;
        cx.notify();
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if self.icon_picker.is_some() {
            self.finish_icon(false, window, cx);
        } else if let Some(draft) = &mut self.draft
            && draft.editing_group
        {
            draft.editing_group = false;
            window.focus(&draft.name.read(cx).focus_handle(), cx);
            cx.notify();
        } else if self.menu.take().is_some() || self.confirm_delete.take().is_some() {
            cx.notify();
        } else if self.try_close(cx) {
            self.leave(window, cx);
        }
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_save = None;
        if self.draft.as_ref().is_none_or(|draft| !draft.runtime()) {
            self.draft = None;
            self.scroll = ScrollHandle::default();
            self.error = None;
            window.focus(&self.focus, cx);
            cx.notify();
        } else {
            window.remove_window();
        }
    }

    fn can_close(&self) -> bool {
        !self.busy
            && self
                .icon_picker
                .as_ref()
                .is_none_or(|picker| !picker.importing)
    }

    pub(super) fn try_close(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.can_close() {
            return false;
        }
        self.icon_picker = None;
        self.pending_save = None;
        self.autosave(cx)
    }

    fn validate(&self, env: &Environment, cx: &Context<Self>) -> Result<(), String> {
        if env
            .group
            .as_ref()
            .is_some_and(|name| name.trim().is_empty() || name.contains(char::is_control))
        {
            return Err("Enter a valid group name.".into());
        }
        env.validate().and_then(|()| {
            self.owner
                .read_with(cx, |workspace, _| {
                    for player in &env.players {
                        if !workspace
                            .instances
                            .iter()
                            .any(|i| i.uuid == player.instance_uuid)
                        {
                            return Err(format!(
                                "Choose an available instance for {}.",
                                player.name
                            ));
                        }
                        if let Some(id) = &player.account_id
                            && !workspace.profiles().iter().any(|p| &p.id == id)
                        {
                            return Err(format!("Choose a saved account for {}.", player.name));
                        }
                    }
                    Ok(())
                })
                .map_err(|error| error.to_string())?
        })
    }

    fn launch_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &self.draft else { return };
        if draft.composing(cx) {
            self.error("Finish editing the text before closing.".into(), cx);
            cx.notify();
            return;
        }
        let env = draft.value(cx);
        let result = self.validate(&env, cx).and_then(|()| {
            let saved = if draft.keep_player {
                Some(
                    self.baseline
                        .as_ref()
                        .ok_or("Reopen the environment and try again.")?,
                )
            } else {
                None
            };
            let home = self
                .owner
                .read_with(cx, |workspace, _| workspace.home)
                .map_err(|error| error.to_string())?;
            home.update(cx, |workspace, home, cx| {
                workspace.add_environment_player(env, saved, home, cx)?;
                home.activate_window();
                Ok(())
            })
            .map_err(|error| error.to_string())?
        });
        match result {
            Ok(()) => window.remove_window(),
            Err(error) => self.error(error, cx),
        }
        cx.notify();
    }

    fn autosave(&mut self, cx: &mut Context<Self>) -> bool {
        if self.draft.as_ref().is_none_or(|draft| !draft.autosaves()) {
            return true;
        }
        self.save_draft(cx)
    }

    fn save_draft(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(draft) = &self.draft else {
            return false;
        };
        if draft.composing(cx) {
            if self.pending_save.is_none() {
                self.error("Finish editing the text before closing.".into(), cx);
                cx.notify();
            }
            return false;
        }
        let mut env = draft.value(cx);
        if self.baseline.as_ref() == Some(&env) {
            if self.error.is_some() {
                self.error = None;
                cx.notify();
            }
            return true;
        }
        let saved_before = draft.mode == DraftMode::Edit;
        if let Err(error) = self.validate(&env, cx) {
            self.error(error, cx);
            cx.notify();
            return true;
        }
        let result = self
            .owner
            .update(cx, |workspace, _| {
                let original = if saved_before {
                    let current = workspace
                        .environment_cards
                        .iter()
                        .find(|item| item.id == env.id)
                        .ok_or_else(|| "This environment was deleted.".to_string())?;
                    env.group = current.group.clone();
                    let mut baseline = self
                        .baseline
                        .clone()
                        .ok_or("Reopen the environment and try again.")?;
                    baseline.group = current.group.clone();
                    Some(baseline)
                } else {
                    None
                };
                if env
                    .group
                    .as_ref()
                    .is_some_and(|group| !workspace.groups.contains_key(group))
                {
                    env.group = None;
                }
                workspace.save_environment(original.as_ref(), &env)
            })
            .map_err(|e| e.to_string())
            .and_then(|result| result);
        let saved = result.is_ok();
        match result {
            Ok(()) => {
                if let Some(draft) = &mut self.draft {
                    draft.env.group = env.group.clone();
                    draft.mode = DraftMode::Edit;
                }
                self.baseline = Some(env);
                self.reload(cx);
            }
            Err(error) => self.error(error, cx),
        }
        cx.notify();
        saved
    }

    fn launch(&mut self, env: Environment, window: &mut Window, cx: &mut Context<Self>) {
        let result = self
            .owner
            .read_with(cx, |workspace, _| workspace.home)
            .and_then(|handle| {
                handle.update(cx, |workspace, home, cx| {
                    workspace.launch_environment(env, home, cx);
                    home.activate_window();
                })
            });
        match result {
            Ok(()) => window.remove_window(),
            Err(error) => self.error(error.to_string(), cx),
        }
        cx.notify();
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.confirm_delete.take() else {
            return;
        };
        match target.delete() {
            Ok(()) => self.reload(cx),
            Err(error) => self.error(error, cx),
        }
        cx.notify();
    }
}
impl EnvironmentWindow {
    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.error = None;
        cx.notify();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = match prompt.await {
                Ok(Ok(Some(paths))) if !paths.is_empty() => {
                    cx.background_spawn(async move {
                        let text = std::fs::read_to_string(&paths[0]).map_err(|e| e.to_string())?;
                        Environment::import_json(&text).map(Some)
                    })
                    .await
                }
                Ok(Ok(_)) => Ok(None),
                _ => Err("Could not open the environment file picker.".into()),
            };
            let _ = view.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(Some(env)) => {
                        this.edit(env, DraftMode::Import, window, cx);
                    }
                    Ok(None) => {}
                    Err(error) => this.error(error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn export(&mut self, env: Environment, cx: &mut Context<Self>) {
        let Ok(Some((directory, writes))) = self.owner.read_with(cx, |workspace, _| {
            workspace
                .workspace_store()
                .map(|store| (store.root.clone(), workspace.background_writes.clone()))
        }) else {
            self.error("The library is unavailable.".into(), cx);
            return;
        };
        let export = export_to_file(env, directory, writes, cx);
        self.busy = true;
        self.error = None;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = export.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                if let Err(error) = result {
                    this.error(error, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn action(
        &self,
        id: impl Into<SharedString>,
        label: &'static str,
        primary_action: bool,
        cx: &Context<Self>,
        activate: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + Clone + 'static,
    ) -> Stateful<Div> {
        let id = id.into();
        let enabled = !self.busy;
        let control = if primary_action {
            primary(id.clone(), label, enabled)
        } else {
            button(id.clone(), label, enabled)
        };
        shell::dropdown_action(control, id, enabled, false, cx, activate)
    }

    fn list(&self, cx: &Context<Self>) -> Div {
        let mut body = column();
        if self.list.is_empty() {
            body = body.child(
                div()
                    .py_8()
                    .text_center()
                    .text_color(color("controls.secondary"))
                    .child(translate(
                        "Create an environment to launch multiple instances together.",
                    )),
            );
        }
        for (index, env) in self.list.iter().enumerate() {
            let id = |action| format!("environment-{index}-{action}");
            let players = env.players.iter().filter(|p| p.enabled).count();
            let summary = format!(
                "{} {} · {}",
                players,
                translate(if players == 1 { "Player" } else { "Players" }),
                layout_label(env.layout)
            );
            let mut row = card().child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.artwork(env, cx).size(px(32.)).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(env.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_color(color("controls.secondary"))
                                    .child(summary),
                            ),
                    ),
            );
            if self
                .confirm_delete
                .as_ref()
                .is_some_and(|target| target.environment() == env)
            {
                row = row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().child(translate(
                            "Delete this environment? Player files will be kept.",
                        )))
                        .child(self.action(
                            "environment-cancel",
                            "Cancel",
                            false,
                            cx,
                            |this, window, cx| this.cancel(window, cx),
                        ))
                        .child(
                            self.action(
                                "environment-confirm-delete",
                                "Delete",
                                false,
                                cx,
                                |this, _, cx| this.delete(cx),
                            )
                            .text_color(color("window.danger")),
                        ),
                );
            } else {
                let env = env.clone();
                let edit = env.clone();
                let duplicate = env.clone();
                let export = env.clone();
                let delete = env.clone();
                let launch_enabled = !self.busy
                    && self
                        .owner
                        .read_with(cx, |workspace, _| workspace.library_ready())
                        .unwrap_or(false);
                row = row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.action(
                            id("edit"),
                            "Edit",
                            false,
                            cx,
                            move |this, window, cx| {
                                this.edit(edit.clone(), DraftMode::Edit, window, cx)
                            },
                        ))
                        .child(self.action(
                            id("duplicate"),
                            "Duplicate",
                            false,
                            cx,
                            move |this, window, cx| {
                                this.edit(duplicate.duplicate(), DraftMode::Duplicate, window, cx);
                                this.autosave(cx);
                            },
                        ))
                        .child(self.action(
                            id("export"),
                            "Export",
                            false,
                            cx,
                            move |this, _, cx| this.export(export.clone(), cx),
                        ))
                        .child(self.action(
                            id("delete"),
                            "Delete",
                            false,
                            cx,
                            move |this, _, cx| {
                                match this.owner.read_with(cx, |workspace, _| {
                                    workspace.select_environment(&delete)
                                }) {
                                    Ok(Ok(target)) => {
                                        this.confirm_delete = Some(target);
                                        this.error = None;
                                    }
                                    Ok(Err(error)) => this.error(error, cx),
                                    Err(error) => this.error(error.to_string(), cx),
                                }
                                cx.notify();
                            },
                        ))
                        .child(div().flex_1())
                        .child(shell::dropdown_action(
                            primary(id("launch"), "Launch", launch_enabled),
                            id("launch"),
                            launch_enabled,
                            false,
                            cx,
                            move |this, window, cx| this.launch(env.clone(), window, cx),
                        )),
                );
            }
            body = body.child(row);
        }
        body
    }

    fn dismiss_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
    }

    fn select<T: Clone + 'static>(
        &self,
        id: String,
        label: &'static str,
        value: SharedString,
        options: impl IntoIterator<Item = (String, SharedString, T, bool)>,
        cx: &Context<Self>,
        apply: impl Fn(&mut Draft, T) + Clone + 'static,
    ) -> Div {
        let open = self.menu.as_ref() == Some(&id);
        let control = div()
            .id(id.clone())
            .role(Role::Button)
            .aria_label(translate(label))
            .aria_description(value.clone())
            .aria_expanded(open)
            .w_full()
            .min_w_0()
            .h(px(30.))
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(6.))
            .border_1()
            .border_color(color("window.border"))
            .bg(color("window.control"))
            .hover(|style| style.bg(color("controls.controlHover")))
            .px_2()
            .child(div().flex_1().min_w_0().truncate().child(value))
            .child(
                crate::icons::glyph("chevron-down", color("window.mutedText").into())
                    .size(px(12.))
                    .flex_none(),
            );
        let trigger_id = id.clone();
        let trigger =
            shell::dropdown_action(control, id.clone(), true, open, cx, move |this, _, cx| {
                this.menu = (!open).then(|| trigger_id.clone());
                cx.notify();
            });
        let menu = open.then(|| {
            let mut menu = div()
                .id(format!("{id}-options"))
                .accessibility_id(format!("{id}-options"))
                .role(Role::RadioGroup)
                .aria_label(translate(label))
                .gap(px(4.))
                .max_h(px(240.))
                .overflow_y_scroll()
                .flex()
                .flex_col();
            for (key, text, value, selected) in options {
                let id = format!("{id}-{key}");
                let choice = menu_choice(id.clone(), text, selected).h(px(30.)).py_0();
                let apply = apply.clone();
                menu = menu.child(shell::dropdown_action(
                    choice,
                    id,
                    true,
                    false,
                    cx,
                    move |this, _, cx| {
                        if let Some(draft) = &mut this.draft {
                            apply(draft, value.clone());
                        }
                        this.error = None;
                        this.dismiss_menu(cx);
                        this.autosave(cx);
                    },
                ));
            }
            div().child(menu)
        });
        dropdown_menu(trigger, menu, 225., cx, Self::dismiss_menu)
    }
}

fn column() -> Div {
    div().flex().flex_col().gap_3()
}

fn card() -> Div {
    shell::preferences_card()
        .flex()
        .flex_col()
        .flex_none()
        .gap_3()
        .py_3()
}

fn layout_preview(layout: Layout) -> Div {
    let pane = |active: bool| {
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .rounded(px(5.))
            .bg(if active {
                color("window.accent").opacity(0.68)
            } else {
                color("window.text").opacity(0.16)
            })
    };
    let strip = || div().flex().flex_1().gap(px(3.));
    let image = div()
        .size_full()
        .rounded(px(14.))
        .bg(color("window.settingsBackground"))
        .border_1()
        .border_color(color("controls.divider"))
        .p(px(6.))
        .flex()
        .gap(px(3.));
    match layout {
        Layout::Grid => image
            .flex_col()
            .child(strip().child(pane(true)).child(pane(false)))
            .child(strip().child(pane(false)).child(pane(false))),
        Layout::PrimaryWithSidebar => image.child(pane(true)).child(
            div()
                .w(px(32.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(pane(false))
                .child(pane(false)),
        ),
        Layout::SideBySide => image.child(pane(true)).child(pane(false)),
        Layout::Stacked => image.flex_col().child(pane(true)).child(pane(false)),
        Layout::Tabs => image
            .flex_col()
            .child(
                div()
                    .flex()
                    .gap(px(3.))
                    .h(px(9.))
                    .child(pane(true))
                    .child(pane(false))
                    .child(pane(false)),
            )
            .child(pane(true)),
    }
}

fn layout_label(layout: Layout) -> SharedString {
    translate(match layout {
        Layout::Grid => "Grid",
        Layout::PrimaryWithSidebar => "Primary with sidebar",
        Layout::SideBySide => "Side by side",
        Layout::Stacked => "Stacked",
        Layout::Tabs => "Tabs",
    })
}

impl EnvironmentWindow {
    fn show_page(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.page = page;
        self.scroll = ScrollHandle::default();
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn history(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        let (from, to) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        if let Some(page) = from.pop() {
            to.push(self.page);
            self.show_page(page, w, cx);
        } else if !forward {
            self.cancel(w, cx);
        }
    }

    fn select_page(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            self.back.push(self.page);
            self.forward.clear();
            self.show_page(page, w, cx);
        }
    }

    fn navigation(&self, cx: &Context<Self>) -> Div {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let mut rows = shell::navigation("environment-navigation", &self.navigation_scroll);
        if let Some(draft) = &self.draft
            && self.list.iter().any(|item| item.id == draft.env.id)
            && (translate("Overview").to_lowercase().contains(&query)
                || "environment information launch status group quick play server world name rename"
                    .contains(&query))
        {
            rows = rows.child(self.overview_nav(draft, cx));
        }
        for (page, id, label, icon, keywords) in [
            (
                Page::General,
                "environment-nav-general",
                "General",
                "settings",
                "environment name layout grid primary sidebar stacked side by side tabs",
            ),
            (
                Page::Accounts,
                "environment-nav-accounts",
                "Accounts",
                "accounts",
                "instance account players enabled add remove memory layout preview",
            ),
        ] {
            if !translate(label).to_lowercase().contains(&query) && !keywords.contains(&query) {
                continue;
            }
            let active = self.page == page;
            let row = shell::preferences_row(id, translate(label), icon, active)
                .focusable()
                .tab_stop(true)
                .focus_visible(|s| s.border_color(color("controls.focus")))
                .when(active, |row| {
                    row.aria_label(format!("{}, {}", translate(label), translate("selected")))
                });
            rows = rows.child(shell::action(
                row,
                id,
                !self.busy,
                cx,
                move |this, w, cx| {
                    this.select_page(page, w, cx);
                },
            ));
        }
        shell::preferences_sidebar(self.search.clone(), &self.navigation_scroll, rows)
    }

    fn choose_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.draft {
            draft.env.layout = layout;
            self.preview_scroll = ScrollHandle::default();
            self.autosave(cx);
            cx.notify();
        }
    }

    fn layout_picker(&self, selected: Layout, cx: &Context<Self>) -> Div {
        const PREVIEW_WIDTH: f32 = 112.;
        let region = super::scrollbar::Axis::Horizontal
            .region("environment-layout", &self.layouts)
            .accessibility_id("environment-layout")
            .role(Role::ListBox)
            .aria_label(translate("Layout"));
        let cards = [
            ("grid", Layout::Grid),
            ("primary-with-sidebar", Layout::PrimaryWithSidebar),
            ("side-by-side", Layout::SideBySide),
            ("stacked", Layout::Stacked),
            ("tabs", Layout::Tabs),
        ]
        .map(|(key, layout)| {
            let id = SharedString::from(format!("environment-layout-{key}"));
            let active = selected == layout;
            let ring = if active {
                color("window.accent")
            } else {
                gpui::transparent_black().into()
            };
            let label = layout_label(layout);
            let card = div()
                .id(id.clone())
                .role(Role::ListBoxOption)
                .aria_selected(active)
                .aria_label(label.clone())
                .focusable()
                .tab_stop(true)
                .cursor_pointer()
                .flex_none()
                .when(layout == Layout::Grid, |card| card.ml_auto())
                .when(layout == Layout::Tabs, |card| card.mr_auto())
                .flex()
                .flex_col()
                .min_w_0()
                .rounded_md()
                .focus_visible(|s| s.bg(color("window.selection")))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        if !event.is_held {
                            this.choose_layout(layout, cx);
                        }
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                }))
                .child(
                    shell::picker_preview(PREVIEW_WIDTH, ring)
                        .h(px(68.))
                        .child(layout_preview(layout)),
                )
                .child(shell::picker_caption(label, active).w(px(PREVIEW_WIDTH)));
            shell::action(card, id, true, cx, move |this, _, cx| {
                this.choose_layout(layout, cx)
            })
        });
        shell::picker_panel(&self.layouts, "environment-layout-track", region, cards)
    }

    fn account_preview(&self, draft: &Draft, cx: &Context<Self>) -> Div {
        let slots: Vec<_> = draft
            .players
            .iter()
            .filter(|slot| slot.player.enabled)
            .collect();
        let layout = draft.env.layout;
        let label = layout_label(layout);
        let mut frame = div()
            .id("environment-preview")
            .accessibility_id("environment-preview")
            .role(Role::Group)
            .aria_label(label.clone())
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("environment-preview-title")
                            .accessibility_id("environment-preview-title")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label(translate("Layout preview"))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(translate("Layout preview")),
                    )
                    .child(
                        div()
                            .id("environment-preview-layout")
                            .accessibility_id("environment-preview-layout")
                            .role(Role::Label)
                            .aria_label(label.clone())
                            .text_color(color("controls.secondary"))
                            .child(label),
                    ),
            );
        if slots.is_empty() {
            let message = translate("Enable an account to preview the layout.");
            return div().child(
                frame.child(
                    card().child(
                        div()
                            .id("environment-preview-empty")
                            .accessibility_id("environment-preview-empty")
                            .role(Role::Label)
                            .aria_label(message.clone())
                            .child(message),
                    ),
                ),
            );
        }
        let owner = self.owner.upgrade();
        let workspace = owner.as_ref().map(|owner| owner.read(cx));
        let slot = |field: &&PlayerField| {
            let name = field.name.read(cx).value().trim();
            let name = if name.is_empty() {
                format!("Player {}", field.index + 1)
            } else {
                name.to_owned()
            };
            let account = workspace.and_then(|w| w.environment_profile(&field.player).ok());
            let profile = account
                .map(|a| a.display_name())
                .unwrap_or_else(|| translate("Unavailable").to_string());
            let face = account.and_then(|a| a.face()).map_or_else(
                || crate::icons::inherited_glyph("noaccount"),
                |face| div().child(gpui::img(face).size_full()),
            );
            let id = format!("environment-preview-{}", field.index);
            div()
                .id(id.clone())
                .accessibility_id(id)
                .role(Role::Group)
                .aria_label(name.clone())
                .aria_description(profile.clone())
                .flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .rounded(px(7.))
                .border_1()
                .border_color(color("controls.divider"))
                .bg(color("window.control"))
                .when(layout == Layout::Tabs, |s| {
                    s.border_t_2()
                        .border_color(color("window.accent").opacity(0.55))
                })
                .items_center()
                .justify_center()
                .px_2()
                .gap(px(10.))
                .child(
                    face.flex_none()
                        .size(px(34.))
                        .rounded(px(6.))
                        .overflow_hidden(),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .truncate()
                                .line_height(px(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .line_height(px(16.))
                                .text_color(color("controls.secondary"))
                                .child(profile),
                        ),
                )
        };
        let strip = || div().flex().flex_1().min_w_0().min_h_0().gap(px(4.));
        let count = slots.len();
        let (model, rows, columns) = match layout {
            Layout::Grid => {
                let grid = Layout::grid_rows(&slots);
                let rows = grid.len();
                let columns = count.div_ceil(rows);
                (
                    strip()
                        .flex_col()
                        .children(grid.map(|row| strip().children(row.iter().map(slot)))),
                    rows,
                    columns,
                )
            }
            Layout::PrimaryWithSidebar if count > 1 => (
                strip()
                    .child(
                        div()
                            .flex()
                            .w(gpui::relative(Layout::PRIMARY_WIDTH))
                            .child(slot(&slots[0])),
                    )
                    .child(strip().flex_col().children(slots[1..].iter().map(slot))),
                count - 1,
                2,
            ),
            Layout::Stacked => (
                strip().flex_col().children(slots.iter().map(slot)),
                count,
                1,
            ),
            _ => (strip().children(slots.iter().map(slot)), 1, count),
        };
        let minimum = if layout == Layout::Tabs { 54. } else { 136. };
        let height = (rows as f32 * 54.).max(minimum);
        let viewport = super::scrollbar::Axis::Horizontal
            .region("account-preview-scroll", &self.preview_scroll)
            .w_full()
            .flex()
            .h(px(height))
            .child(model.min_w(px(columns as f32 * 122.)));
        frame = frame.child(
            shell::preferences_card()
                .id("environment-preview-card")
                .accessibility_id("environment-preview-card")
                .role(Role::Group)
                .relative()
                .py(px(10.))
                .min_w_0()
                .overflow_hidden()
                .child(super::scrollbar::horizontal_viewport(
                    &self.preview_scroll,
                    viewport,
                ))
                .child(div().absolute().left_0().right_0().bottom_0().px_3().child(
                    super::scrollbar::horizontal_track(
                        "account-preview-track",
                        &self.preview_scroll,
                    ),
                )),
        );
        div().flex_none().child(frame)
    }

    fn player(&self, field: &PlayerField, runtime: bool, cx: &Context<Self>) -> Div {
        let index = field.index;
        let id = |key| format!("environment-player-{index}-{key}");
        let player = &field.player;
        let workspace = self.owner.upgrade();
        let workspace = workspace.as_ref().map(|owner| owner.read(cx));
        let instances = workspace
            .map(|w| w.instances.as_slice())
            .unwrap_or_default();
        let profiles = workspace.map(Workspace::profiles).unwrap_or_default();
        let instance = instances.iter().find(|i| i.uuid == player.instance_uuid);
        let instance_label = match instance {
            Some(instance) => instance.name.clone().into(),
            None if player.instance_uuid.is_empty() => translate("Choose instance"),
            None => translate("Missing instance"),
        };
        let inherited = match instance.and_then(|item| item.instance_account_id.as_ref()) {
            Some(id) => profiles
                .iter()
                .find(|p| &p.id == id)
                .map(|profile| {
                    format!("{} ({})", translate("Instance account"), profile.name).into()
                })
                .unwrap_or_else(|| translate("Missing instance account")),
            None => translate("Default account"),
        };
        let account_label = match &player.account_id {
            None => inherited.clone(),
            Some(id) => profiles
                .iter()
                .find(|p| p.id == *id)
                .map(|p| p.name.clone().into())
                .unwrap_or_else(|| translate("Missing account")),
        };
        let instances = instances.iter().enumerate().map(|(i, item)| {
            (
                i.to_string(),
                item.name.clone().into(),
                item.uuid.clone(),
                item.uuid == player.instance_uuid,
            )
        });
        let accounts = std::iter::once((
            "0".to_string(),
            inherited,
            None,
            player.account_id.is_none(),
        ))
        .chain(profiles.iter().enumerate().map(|(i, p)| {
            (
                (i + 1).to_string(),
                p.name.clone().into(),
                Some(p.id.clone()),
                player.account_id.as_ref() == Some(&p.id),
            )
        }));
        let instance_picker = self.select(
            id("instance"),
            "Instance",
            instance_label,
            instances,
            cx,
            move |draft, value| {
                if let Some(field) = draft.players.iter_mut().find(|field| field.index == index) {
                    field.player.instance_uuid = value;
                }
            },
        );
        let account_picker = self.select(
            id("account"),
            "Account",
            account_label,
            accounts,
            cx,
            move |draft, value| {
                if let Some(field) = draft.players.iter_mut().find(|field| field.index == index) {
                    field.player.account_id = value;
                }
            },
        );
        let mut row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(field.name.clone()));
        if !runtime {
            let toggle = shell::launcher_toggle(
                id("enabled"),
                translate("Enable player"),
                player.enabled,
                true,
            );
            row = row
                .child(translate("Enabled"))
                .child(shell::dropdown_action(
                    toggle,
                    id("enabled"),
                    true,
                    false,
                    cx,
                    move |this, _, cx| {
                        if let Some(field) = this
                            .draft
                            .as_mut()
                            .and_then(|d| d.players.iter_mut().find(|f| f.index == index))
                        {
                            field.player.enabled = !field.player.enabled;
                            this.error = None;
                            this.autosave(cx);
                            cx.notify();
                        }
                    },
                ))
                .child(shell::dropdown_action(
                    super::account_window::hint_below(
                        shell::environment_icon(
                            id("remove").into(),
                            shell::EnvironmentAction::Remove,
                            !self.busy,
                        ),
                        translate("Remove"),
                    ),
                    id("remove"),
                    !self.busy,
                    false,
                    cx,
                    move |this, _, cx| {
                        if let Some(draft) = &mut this.draft {
                            draft.players.retain(|field| field.index != index);
                            this.error = None;
                            this.autosave(cx);
                            cx.notify();
                        }
                    },
                ));
        }
        card().child(row).child(
            div()
                .flex()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(translate("Instance"))
                        .child(instance_picker),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(translate("Account"))
                        .child(account_picker),
                ),
        )
    }

    fn form(&self, draft: &Draft, cx: &Context<Self>) -> Div {
        if !draft.runtime() {
            match self.page {
                Page::Overview => return self.overview(draft, cx),
                Page::General => {
                    return column()
                        .child(if draft.mode == DraftMode::Create {
                            self.identity_section(draft, cx)
                        } else {
                            shell::preferences_card().child(
                                shell::card_row(false).child(
                                    shell::setting_row()
                                        .child(translate("Environment name"))
                                        .child(div().w(px(260.)).child(draft.name.clone())),
                                ),
                            )
                        })
                        .child(
                            div()
                                .mt_4()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(translate("Layout")),
                        )
                        .child(self.layout_picker(draft.env.layout, cx));
                }
                Page::Accounts => {}
            }
        }
        let mut form = column();
        if !draft.runtime() {
            form = form.child(self.account_preview(draft, cx));
        }
        form = form.children(
            draft
                .players
                .iter()
                .map(|field| self.player(field, draft.runtime(), cx)),
        );
        if draft.runtime() {
            let id = "environment-player-keep";
            let label = translate("Keep player for future launches");
            let toggle = shell::launcher_toggle(id, label.clone(), draft.keep_player, !self.busy);
            form = form.child(
                card()
                    .child(shell::setting_row().child(label).child(shell::dropdown_action(
                        toggle, id, !self.busy, false, cx, |this, _, cx| {
                            if let Some(draft) = &mut this.draft {
                                draft.keep_player = !draft.keep_player;
                                this.error = None;
                                cx.notify();
                            }
                        },
                    )))
                    .child(translate("Temporary players keep their files in .environment-players but are omitted from future launches.")),
            );
        } else {
            form = form.child(self.action(
                "environment-add-player",
                "Add Player",
                false,
                cx,
                |this, window, cx| {
                    let Some(draft) = &mut this.draft else { return };
                    let index = draft.next_index;
                    draft.next_index += 1;
                    let player = Player {
                        name: format!("Player {}", index + 1),
                        instance_uuid: draft
                            .players
                            .first()
                            .map(|p| p.player.instance_uuid.clone())
                            .unwrap_or_default(),
                        ..Player::default()
                    };
                    let field = PlayerField::new(player, index, cx);
                    window.focus(&field.name.read(cx).focus_handle(), cx);
                    draft.players.push(field);
                    this.scroll.scroll_to_bottom();
                    this.error = None;
                    this.autosave(cx);
                    cx.notify();
                },
            ));
        }
        form
    }
}

impl EnvironmentWindow {
    pub(super) fn bind_escape(root: Div, cx: &Context<Self>) -> Div {
        root.on_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
            if event.keystroke.key == "escape"
                && (this.draft.is_some() || this.confirm_delete.is_some())
            {
                this.cancel(w, cx);
                w.prevent_default();
                cx.stop_propagation();
            }
        }))
    }

    pub(super) fn page(&self, window: &mut Window, history: Div, cx: &Context<Self>) -> Div {
        let editing = self.draft.as_ref().is_some_and(|draft| !draft.runtime());
        let title = match &self.draft {
            None => "Environments",
            Some(d) if d.runtime() => "Add Player",
            Some(_) => match self.page {
                Page::Overview => "Overview",
                Page::General => "General",
                Page::Accounts => "Accounts",
            },
        };
        let body = match &self.draft {
            Some(d) => self.form(d, cx),
            None => self.list(cx),
        };
        let background = theme::preset_color("settings.background", "window.settingsBackground");
        let history = if editing {
            super::editor::history_buttons(true, !self.forward.is_empty(), cx, Self::history)
        } else {
            history
        };
        let page_id = if self.draft.as_ref().is_some_and(|draft| draft.runtime()) {
            "environment-add-player-page"
        } else {
            "launcher-settings-page"
        };
        let mut header = shell::header(translate(title), history);
        if let Some(draft) = &self.draft
            && self.page == Page::Overview
            && editing
        {
            header = header.child(self.overview_launch(draft, cx).occlude());
        } else if let Some(draft) = &self.draft
            && draft.mode == DraftMode::Create
        {
            let enabled = !self.busy
                && self.icon_picker.is_none()
                && !draft.editing_group
                && !draft.composing(cx)
                && self.validate(&draft.value(cx), cx).is_ok();
            let id = "environment-create";
            header = header
                .child(
                    self.action(
                        "environment-create-cancel",
                        "Cancel",
                        false,
                        cx,
                        Self::cancel,
                    )
                    .occlude(),
                )
                .child(shell::dropdown_action(
                    primary(id, "Create Environment", enabled).occlude(),
                    id,
                    enabled,
                    false,
                    cx,
                    Self::create_environment,
                ));
        } else if self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.mode == DraftMode::Import)
        {
            header = header.child(
                self.action(
                    "environment-accept-import",
                    "Import",
                    true,
                    cx,
                    |this, _, cx| {
                        this.baseline = None;
                        this.autosave(cx);
                    },
                )
                .occlude(),
            );
        } else if self.draft.is_none() {
            header = header
                .child(
                    self.action("environment-import", "Import", false, cx, |this, w, cx| {
                        this.import(w, cx)
                    })
                    .occlude(),
                )
                .child(
                    self.action(
                        "environment-new",
                        "New Environment",
                        true,
                        cx,
                        |this, w, cx| this.edit(Environment::default(), DraftMode::Create, w, cx),
                    )
                    .occlude(),
                );
        } else if !editing {
            header = header.child(
                self.action(
                    "environment-save",
                    "Launch Player",
                    true,
                    cx,
                    |this, w, cx| this.launch_player(w, cx),
                )
                .occlude(),
            );
        }
        let content = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(with_scrollbar(
                "environment-scrollbar",
                &self.scroll,
                div()
                    .id("environment-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px_5()
                    .py_2()
                    .when(self.page == Page::Overview && editing, |s| s.py_3())
                    .child(body),
            ));
        div()
            .relative()
            .size_full()
            .flex()
            .when(editing, |root| {
                root.child(theme::dim_inactive_chrome(
                    self.navigation(cx),
                    window,
                    theme::preset_color("settings.sidebar", "sidebar.background"),
                    theme::number("sidebar.borderRadius"),
                ))
            })
            .child(shell::page(
                theme::dim_inactive_chrome(
                    shell::window_controls(header, self.can_close())
                        .id(page_id)
                        .accessibility_id(page_id)
                        .role(Role::Group)
                        .aria_label(translate(title)),
                    window,
                    background,
                    0.,
                ),
                content,
            ))
            .children(self.icon_dialog(window, cx))
            .when_some(
                self.error.as_deref().zip(self.error_position),
                |root, (error, position)| root.child(self.error_popup(error, position, cx)),
            )
    }
}

impl Render for EnvironmentWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::sync_background(window, &mut self.background);
        Self::bind_escape(shell::settings_root(&self.focus), cx)
            .on_action(cx.listener(|this, _: &CloseTab, w, cx| {
                if this.try_close(cx) {
                    w.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &CloseAuxiliaryWindow, w, cx| {
                if this.try_close(cx) {
                    w.remove_window();
                }
            }))
            .child(self.page(window, div().w(px(76.)), cx))
    }
}

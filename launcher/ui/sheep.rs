use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{Context, Window};
use sheep_engine::{
    CreateRequest, CreateSource, CreationOutcome, CreationSettings, GroupChange, ImportRequest,
    LaunchChoice, LaunchMode, LaunchPlayer, LaunchResponse,
};

use super::{
    Dialog, DownloadFailureDialog, DownloadPrompt, MemoryPrompt, Workspace,
    creation::feedback::PendingCreation, remote_pack::ImportLocation, tabs::Direction,
};
use crate::{
    backend::{self, Backend, Event, LaunchEvent, LaunchState, Library},
    client::{Instance, WorkspaceStore, setting},
    launch::{self, GameExit, RunningGame},
    platform::TabTarget,
};

pub(super) mod archive;

#[derive(Default)]
pub(super) struct LauncherState {
    pub(super) system_memory_mib: u64,
    pub(super) default_min_mib: u64,
    pub(super) default_max_mib: u64,
    pub(super) creating: Option<PendingCreation>,
    pub(super) archive_cancelled: bool,
    pub(super) archive_extraction: Option<archive::Extraction>,
    pub(super) packwiz_prompt: Option<archive::PackwizPrompt>,
    pub(super) archive_download: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub(super) data_override: Option<PathBuf>,
    pub(super) live_check: bool,
    pub(super) pending_recoveries: VecDeque<(backend::AccountRecovery, String)>,
    pub(super) pending_launches: VecDeque<backend::OpenRequest>,
    pub(super) mods_directory: Option<PathBuf>,
    pub(super) skins_directory: Option<PathBuf>,
    pub(super) refresh_after_launch: bool,
    pub(super) show_mod_issues: bool,
    backend: Option<Arc<Backend>>,
    profiles: Vec<backend::Account>,
    active_id: String,
    account_sequence: u64,
    pub(super) toolbar_selection: u64,
    pub(super) account_error: Option<String>,
    connecting: bool,
    #[cfg(not(windows))]
    agent: Option<tempfile::TempDir>,
    next_launch: u64,
    discovery: u64,
    discovering: bool,
    pub(super) discovery_pending: bool,
    pub(super) changing_group: Option<String>,
    renaming_instance: bool,
    pub(super) library_loaded: bool,
    pub(super) can_undo_trash: bool,
    pub(super) selection_dirty: bool,
    pub(super) select_instance: Option<String>,
    prompts: VecDeque<MemoryPrompt>,
    download_failures: VecDeque<DownloadFailureDialog>,
}

impl LauncherState {
    pub(super) fn open_policy(&self) -> backend::OpenPolicy {
        if self.backend.is_some() {
            backend::OpenPolicy::Ready
        } else if self.connecting {
            backend::OpenPolicy::Starting
        } else {
            backend::OpenPolicy::Failed
        }
    }

    fn library_load_failed(&mut self) {
        if !self.pending_launches.is_empty()
            && let Some(engine) = &self.backend
        {
            engine.record_cancelled_requests();
        }
        self.pending_launches.clear();
        self.select_instance = None;
        self.connecting = false;
    }

    fn request_discovery(&mut self) -> Option<u64> {
        if self.discovering
            || self.renaming_instance
            || self
                .creating
                .as_ref()
                .is_some_and(|pending| pending.created_id.is_none())
        {
            self.discovery_pending = true;
            return None;
        }
        self.discovery_pending = false;
        self.discovering = true;
        self.discovery += 1;
        Some(self.discovery)
    }

    fn finish_discovery(&mut self, revision: u64) -> bool {
        self.discovering = false;
        self.discovery == revision && !self.discovery_pending
    }

    fn accept_accounts(&mut self, mut accounts: backend::Accounts) -> bool {
        if accounts.sequence <= self.account_sequence {
            return false;
        }
        for profile in &mut accounts.accounts {
            if let Some(old) = self.profiles.iter().find(|p| p.id == profile.id) {
                profile.reuse_face(old);
            }
        }
        self.account_sequence = accounts.sequence;
        self.account_error = None;
        self.active_id = accounts.active_id;
        self.profiles = accounts.accounts;
        true
    }

    pub(super) fn next_launch(&mut self) -> String {
        self.next_launch += 1;
        format!("workspace-{}", self.next_launch)
    }

    #[cfg(not(windows))]
    fn window_agent(&mut self) -> Result<PathBuf, String> {
        use std::{fs::Permissions, os::unix::fs::PermissionsExt};
        if let Some(agent) = &self.agent {
            return Ok(agent.path().join("libminecraft_workspace_window.dylib"));
        }
        let directory = tempfile::Builder::new()
            .prefix("sheep-window-")
            .permissions(Permissions::from_mode(0o700))
            .tempdir()
            .map_err(|error| format!("Couldn’t create a game window agent directory: {error}"))?;
        let path = launch::prepare_window_agent(directory.path())?;
        self.agent = Some(directory);
        Ok(path)
    }
}

impl Workspace {
    pub(super) fn open_library(&mut self, cx: &mut Context<Self>) {
        if self.sheep.connecting || self.sheep.backend.is_some() {
            return;
        }
        cx.notify();
        let setup = || -> Result<_, String> {
            let support =
                WorkspaceStore::application_support().map_err(|error| error.to_string())?;
            let preferences = WorkspaceStore::open(&support)
                .map_err(|error| format!("Couldn’t open Sheep workspace settings: {error}"))?;
            let config =
                backend::Configuration::detect(&support, self.sheep.data_override.as_deref())?;
            Ok((preferences, config))
        };
        let (preferences, config) = match setup() {
            Ok(result) => result,
            Err(error) => {
                self.sheep.library_load_failed();
                self.pending_imports.clear();
                self.pending_errors.push_back(error);
                return;
            }
        };
        if self.launcher.is_none()
            && self.sheep.pending_launches.is_empty()
            && self.pending_imports.is_empty()
        {
            self.begin_first_run(&preferences, config.data_directory(), cx);
        }
        self.settings = preferences.settings().unwrap_or_default();
        super::preferences::apply_appearance(&preferences, cx);
        self.background =
            super::background::Background::load(&preferences.data.join("backgrounds"), cx);
        if let Ok(config) = preferences.read_preferences() {
            self.restore_workspace = crate::client::setting(&config, super::restoration::KEY)
                .is_none_or(|value| value.eq_ignore_ascii_case("true") || value == "1");
            self.left_toolbar_width =
                super::toolbar::width_from_config(&config, super::toolbar::LEFT_WIDTH_KEY);
            self.right_toolbar_width =
                super::toolbar::width_from_config(&config, super::toolbar::RIGHT_WIDTH_KEY);
            self.instance_card_size = super::instance_cards::Size::from_value(
                &crate::client::setting(&config, super::instance_cards::KEY).unwrap_or_default(),
            );
            self.tab_icon_preferences = super::tab_icons::Preferences::from_config(&config);
            self.toolbar_buttons = super::toolbar::Buttons::from_config(&config);
            self.set_toolbar_preferences(super::toolbar::Preferences::from_config(&config), cx);
            self.pause_animated_backgrounds =
                crate::client::setting(&config, super::background::PAUSE_KEY)
                    .is_some_and(|value| value.eq_ignore_ascii_case("true") || value == "1");
            let animation = crate::client::setting(&config, super::pane_animation::KEY);
            self.pane_motion
                .set_style(super::pane_animation::Style::from_value(
                    animation.as_deref().unwrap_or_default(),
                ));
            self.set_pane_appearance(
                super::pane_appearance::Preferences::from_config(&config),
                cx,
            );
        }
        self.ungrouped_collapsed = self.settings.collapsed_groups.contains("");
        self.launcher = Some(preferences);
        match self.environments() {
            Ok(cards) => self.environment_cards = cards,
            Err(error) => self.report_error(error, cx),
        }
        if let Some(data) = self.sheep.data_override.clone() {
            self.restore_workspace_from(&data, cx);
        }
        self.sheep.connecting = true;
        let live_check = self.sheep.live_check;
        let start = cx.background_executor().spawn(async move {
            let result = config.start().await;
            if live_check && let Ok((engine, _)) = &result {
                engine.record_startup();
            }
            result
        });
        cx.spawn(async move |workspace, cx| {
            let (backend, events) = match start.await {
                Ok(connection) => connection,
                Err(error) => {
                    let _ = workspace.update(cx, |workspace, cx| {
                        workspace.sheep.library_load_failed();
                        workspace.pending_imports.clear();
                        workspace.report_error(error, cx);
                    });
                    return;
                }
            };
            let backend = Arc::new(backend);
            let accounts = crate::backend::Accounts::load(&backend).await;
            if workspace
                .update(cx, |workspace, cx| {
                    workspace.sheep.connecting = false;
                    workspace.sheep.live_check = false;
                    workspace.sheep.backend = Some(backend.clone());
                    match accounts {
                        Ok(accounts) => workspace.set_accounts(accounts, cx),
                        Err(error) => workspace.sheep.account_error = Some(error),
                    }
                    workspace.discover_sheep(cx);
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
            while let Ok(event) = events.recv().await {
                if workspace
                    .update(cx, |workspace, cx| workspace.sheep_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn workspace_store(&self) -> Option<&WorkspaceStore> {
        self.launcher.as_ref()
    }

    pub(super) fn library_ready(&self) -> bool {
        self.sheep.library_loaded && self.sheep_backend().is_some() && !self.busy
    }

    pub(super) fn sheep_backend(&self) -> Option<&Arc<Backend>> {
        self.sheep.backend.as_ref()
    }

    pub(super) fn set_accounts(&mut self, accounts: backend::Accounts, cx: &mut Context<Self>) {
        if self.sheep.accept_accounts(accounts) {
            cx.notify();
        }
    }

    pub(super) fn profiles(&self) -> &[backend::Account] {
        &self.sheep.profiles
    }

    pub(super) fn active_account(&self) -> Option<&backend::Account> {
        self.profiles()
            .iter()
            .find(|p| p.id == self.sheep.active_id)
    }

    pub(super) fn recheck_launch_lock(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.sheep.discovering
            || self
                .instances
                .iter()
                .any(|instance| instance.id == id && instance.locked)
        {
            self.discover_sheep(cx);
        }
    }

    pub(super) fn discover_sheep(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.sheep;
        let Some(backend) = state.backend.clone() else {
            return;
        };
        let Some(revision) = state.request_discovery() else {
            return;
        };
        cx.spawn(async move |workspace, cx| {
            let instances = backend.instances().await;
            let _ = workspace.update(cx, |workspace, cx| {
                let state = &mut workspace.sheep;
                if !state.finish_discovery(revision) {
                    if state.discovery_pending {
                        workspace.discover_sheep(cx);
                    }
                    return;
                }
                match instances {
                    Ok(instances) => workspace.set_sheep_instances(instances, cx),
                    Err(error) => {
                        state.library_load_failed();
                        if state.creating.is_some() {
                            workspace.creation_refresh_failed(error, cx);
                        } else {
                            workspace.report_error(error, cx);
                        }
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn cancel_archive_download(&mut self) -> bool {
        let Some(cancel) = self.sheep.archive_download.take() else {
            return false;
        };
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        if self.sheep.creating.is_none() {
            self.busy = false;
        }
        true
    }

    pub(super) fn begin_instance_rename(
        &mut self,
        instance: &Instance,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.busy || self.sheep.renaming_instance {
            return Err("The launcher is busy. Try again shortly.".into());
        }
        if !self
            .instances
            .iter()
            .any(|current| current.id == instance.id && current.uuid == instance.uuid)
        {
            return Err("The requested instance has changed.".into());
        }
        self.busy = true;
        self.sheep.renaming_instance = true;
        self.sheep.discovery += 1;
        cx.notify();
        Ok(())
    }

    pub(super) fn finish_instance_rename(
        &mut self,
        id: &str,
        name: &str,
        result: Result<String, String>,
        cx: &mut Context<Self>,
    ) -> Result<Instance, String> {
        self.busy = false;
        self.sheep.renaming_instance = false;
        let updated = result.and_then(|saved| {
            let new_id = saved.as_str();
            let instance = self
                .instances
                .iter_mut()
                .find(|instance| instance.id == id)
                .ok_or("The instance is no longer available.")?;
            instance.name = name.to_owned();
            if id != new_id {
                let old_path = instance.path.clone();
                instance.path.set_file_name(new_id);
                if let Ok(relative) = instance.game_root.strip_prefix(&old_path) {
                    instance.game_root = instance.path.join(relative);
                }
                instance.id = new_id.to_owned();
            }
            let updated = instance.clone();
            if id != new_id {
                if let Some(handle) = self.editors.remove(id) {
                    self.editors.insert(new_id.to_owned(), handle);
                }
                if self.settings.selected_instance.as_deref() == Some(id) {
                    self.remember_instance(Some(new_id), cx);
                }
                for selected in self.selected_instances.values_mut() {
                    if selected == id {
                        *selected = new_id.to_owned();
                    }
                }
            }
            Ok(updated)
        });
        self.discover_sheep(cx);
        cx.notify();
        updated
    }

    pub(super) fn edit_library<T: Send + 'static, I: Send + 'static>(
        &mut self,
        source: Option<Instance>,
        operation: sheep_engine::Operation<T, I>,
        input: I,
        finish: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let Some(engine) = self.sheep_backend() else {
            self.report_error("The launcher is still starting.".into(), cx);
            return;
        };
        let editor = source.as_ref().map(|source| engine.for_editor(source));
        let reply = match editor.as_ref().unwrap_or(engine).queue(operation, input) {
            Ok(reply) => reply,
            Err(error) => {
                self.report_error(error, cx);
                return;
            }
        };
        self.dialog_error = None;
        self.busy = true;
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = reply
                .recv()
                .await
                .unwrap_or_else(|_| Err("The instance operation was interrupted.".into()));
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.busy = false;
                match result {
                    Ok(value) => {
                        finish(workspace, value, cx);
                        workspace.discover_sheep(cx);
                    }
                    Err(error) => {
                        workspace.report_error(error, cx);
                        if workspace.sheep.discovery_pending && workspace.sheep.creating.is_none() {
                            workspace.discover_sheep(cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn create_instance(&mut self, request: CreationRequest, cx: &mut Context<Self>) {
        let creating_in_window = self.creation_window.is_some();
        let Some(backend) = self.sheep_backend().cloned() else {
            if creating_in_window {
                self.creation_error("The launcher is still starting.".into(), cx);
            } else {
                self.report_error("The launcher is still starting.".into(), cx);
            }
            return;
        };
        if self.busy || self.sheep.creating.is_some() {
            return;
        }
        let importing = !matches!(request, CreationRequest::Create(_));
        if importing {
            self.sheep.archive_cancelled = false;
        }
        self.dialog_error = None;
        let prompt_window: gpui::AnyWindowHandle = self.home.into();
        let transfer = if matches!(
            request,
            CreationRequest::Archive(_, ImportLocation::Remote(_))
        ) {
            let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
            self.sheep.archive_download = Some(cancel.clone());
            Some(cancel)
        } else {
            None
        };
        let logo = match self.creation_dialog() {
            Some(Dialog::Add { creation, .. }) if matches!(&request, CreationRequest::Create(params) if params.settings.icon.is_none()) => {
                creation
                    .pack_logo_key()
                    .map(|key| (creation.source, key.to_owned()))
            }
            _ => None,
        };
        let settings = match &request {
            CreationRequest::Create(params) => &params.settings,
            CreationRequest::FtbApp(params) => &params.settings,
            CreationRequest::Archive(settings, _) => settings,
        };
        let preview = creating_in_window
            .then(|| self.begin_creation_feedback(settings, cx))
            .flatten();
        let creating_in_window = preview.is_some();
        self.busy = !creating_in_window;
        if let Some(preview) = preview {
            self.sheep.discovery += 1;
            if let Ok(reply) = backend.queue(Backend::instances_creation_position, preview) {
                let revision = self.sheep.discovery;
                cx.spawn(async move |workspace, cx| {
                    let Ok(Ok(position)) = reply.recv().await else {
                        return;
                    };
                    let _ = workspace.update(cx, |workspace, cx| {
                        if workspace.sheep.discovery == revision
                            && let Some(pending) = &mut workspace.sheep.creating
                            && pending.position != position
                        {
                            pending.position = position;
                            pending.preview.reveal.request();
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = match request {
                CreationRequest::FtbApp(params) => {
                    backend.run(Backend::instances_import, params).await
                }
                CreationRequest::Archive(settings, source) => {
                    let result = archive::ArchiveRequest {
                        backend,
                        workspace: workspace.clone(),
                        prompt_window,
                    }
                    .run(settings, source, transfer, cx)
                    .await;
                    match result {
                        Ok(None) => return,
                        Ok(Some(outcome)) => Ok(outcome),
                        Err(error) => Err(error),
                    }
                }
                CreationRequest::Create(params)
                    if matches!(params.source, CreateSource::Catalog { .. }) =>
                {
                    let result = super::pack_prompt::run(
                        &backend,
                        Backend::instances_create,
                        params,
                        workspace.clone(),
                        Some(prompt_window),
                        cx,
                    )
                    .await;
                    if let (Some((provider, key)), Ok(CreationOutcome::Created(created))) =
                        (logo, &result)
                    {
                        super::creation::install_pack_icon(
                            &backend,
                            &created.id,
                            provider,
                            &key,
                            cx,
                        )
                        .await;
                    }
                    result
                }
                CreationRequest::Create(params) => {
                    backend.run(Backend::instances_create, params).await
                }
            };
            let _ = workspace.update(cx, |workspace, cx| {
                if !creating_in_window {
                    workspace.busy = false;
                }
                match result {
                    Ok(CreationOutcome::Cancelled) => {
                        if creating_in_window {
                            workspace.restore_creation(None, cx);
                        }
                        if importing {
                            workspace.sheep.archive_cancelled = true;
                        }
                    }
                    Ok(CreationOutcome::Created(result) | CreationOutcome::Updated(result)) => {
                        if !creating_in_window {
                            workspace.close_dialog(cx);
                        }
                        if let Some(warning) = result.warning {
                            workspace.report_error(warning, cx);
                        }
                        if creating_in_window {
                            if let Some(pending) = &mut workspace.sheep.creating {
                                pending.created_id = Some(result.id);
                            } else {
                                workspace.restore_creation(
                                    Some("Sheep did not return an instance ID.".into()),
                                    cx,
                                );
                            }
                        } else {
                            workspace.sheep.select_instance = Some(result.id);
                        }
                        workspace.discover_sheep(cx);
                    }
                    Err(error) if error == "Aborted" => {
                        if creating_in_window {
                            workspace.restore_creation(None, cx);
                        }
                    }
                    Err(error) if creating_in_window => workspace.restore_creation(Some(error), cx),
                    Err(error) => workspace.report_error(error, cx),
                }
                if workspace.sheep.discovery_pending && workspace.sheep.creating.is_none() {
                    workspace.discover_sheep(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn edit_group(&mut self, change: GroupChange, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(backend) = self.sheep_backend() else {
            self.report_error("The launcher is still starting.".into(), cx);
            return;
        };
        let old_group = match &change {
            GroupChange::Rename { from, .. } | GroupChange::Remove(from) => Some(from.trim()),
            _ => None,
        };
        let changing_group = old_group.map(str::to_owned);
        let queued = if let Some(from) = old_group {
            if self
                .creating_environment
                .as_ref()
                .is_some_and(|item| item.group == from)
            {
                return self.report_error(
                    "Wait for the environment to finish saving before editing its group.".into(),
                    cx,
                );
            }
            let members = self
                .environment_cards
                .iter()
                .filter(|env| env.group.as_deref() == Some(from))
                .cloned()
                .collect::<Vec<_>>();
            let directory = match self.environment_directory() {
                Ok(directory) => directory,
                Err(error) => return self.report_error(error, cx),
            };
            let save = move |change: &GroupChange| {
                let (from, target) = match change {
                    GroupChange::Rename { from, to } => (from, Some(to.as_str())),
                    GroupChange::Remove(from) => (from, None),
                    _ => return Err("Invalid environment group change.".into()),
                };
                super::environments::change_group(&directory, &members, from, target)
            };
            backend.queue(Backend::edit_group_and_save, (change, save))
        } else if let GroupChange::Assign { instance, .. } = &change {
            let Some(row) = self.instances.iter().find(|row| row.id == *instance) else {
                self.report_error("Unknown instance.".into(), cx);
                return;
            };
            backend.for_editor(row).queue(Backend::edit_group, change)
        } else {
            backend.queue(Backend::edit_group, change)
        };
        let reply = match queued {
            Ok(reply) => reply,
            Err(error) => return self.report_error(error, cx),
        };
        self.sheep.changing_group = changing_group;
        self.busy = true;
        self.dialog_error = None;
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = reply
                .recv()
                .await
                .unwrap_or_else(|_| Err("The launcher closed while saving groups.".to_owned()));
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.sheep.changing_group = None;
                workspace.busy = false;
                match result {
                    Ok(saved) => {
                        workspace.close_dialog(cx);
                        workspace.apply_group_change(saved, cx);
                        workspace.discover_sheep(cx);
                    }
                    Err(error) => workspace.report_error(error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_group_change(&mut self, change: GroupChange, cx: &mut Context<Self>) {
        let (old, new) = match change {
            GroupChange::Create(name) => {
                self.groups.entry(name).or_insert(false);
                return;
            }
            GroupChange::Assign { instance, group } => {
                if let Some(row) = self.instances.iter_mut().find(|row| row.id == instance) {
                    row.group = (!group.is_empty()).then_some(group);
                }
                return;
            }
            GroupChange::Icon { .. } => return,
            GroupChange::Rename { from, to } => (from, Some(to)),
            GroupChange::Remove(name) => (name, None),
        };
        if self.settings.move_group_state(&old, new.as_deref()) {
            self.persist_group_state(cx);
        }
        self.groups.remove(&old);
        if let Some(name) = &new {
            self.groups
                .insert(name.clone(), self.settings.collapsed_groups.contains(name));
        }
        for row in &mut self.instances {
            if row.group.as_deref() == Some(&old) {
                row.group.clone_from(&new);
            }
        }
        if let Err(error) = self.refresh_environment_cards(cx) {
            self.report_error(error, cx);
        }
    }

    fn set_sheep_instances(
        &mut self,
        Library {
            instances: records,
            system_memory_mib,
            default_min_mib,
            default_max_mib,
            global_playtime,
            can_undo_trash,
            groups,
            mods_directory,
            skins_directory,
            refresh_after_launch,
            custom_icons,
            show_mod_issues,
            ..
        }: Library,
        cx: &mut Context<Self>,
    ) {
        if let Some(launcher) = &mut self.launcher {
            launcher.set_custom_icons(&custom_icons);
        }
        let defaults = self
            .workspace_store()
            .and_then(|launcher| launcher.read_preferences().ok())
            .unwrap_or_default();
        self.sheep.system_memory_mib = system_memory_mib;
        self.sheep.default_min_mib = default_min_mib;
        self.sheep.default_max_mib = default_max_mib;
        self.sheep.can_undo_trash = can_undo_trash;
        self.sheep.mods_directory = mods_directory;
        self.sheep.skins_directory = skins_directory.filter(|path| {
            !self.sheep_backend().is_some_and(|backend| {
                backend.data_directory().join("skins") == *path
                    && self
                        .workspace_store()
                        .is_some_and(|store| store.root.join("skins").is_dir())
            })
        });
        self.sheep.refresh_after_launch = refresh_after_launch;
        self.sheep.show_mod_issues = show_mod_issues;
        self.edit_instance_on_double_click = setting(&defaults, "EditInstanceOnDoubleClick")
            .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
        let state = &mut self.sheep;
        let mut ids = HashSet::new();
        self.instances = records
            .into_iter()
            .filter(|record| record.path.is_absolute() && ids.insert(record.id.clone()))
            .collect();
        self.groups = groups
            .into_iter()
            .chain(
                self.instances
                    .iter()
                    .filter_map(|instance| instance.group.clone()),
            )
            .filter(|name| !name.is_empty())
            .map(|name| {
                let collapsed = self.settings.collapsed_groups.contains(&name);
                (name, collapsed)
            })
            .collect();
        self.global_play_time = global_playtime;
        self.selected_instances.retain(|_, id| ids.contains(id));
        for session in &mut self.sessions {
            if session.preparation.environment.is_some() {
                continue;
            }
            if let Some(instance) = self
                .instances
                .iter()
                .find(|instance| instance.id == session.id)
            {
                session.name.clone_from(&instance.name);
            }
        }
        let selected = state.select_instance.take();
        let first_load = !std::mem::replace(&mut state.library_loaded, true);
        if self
            .settings
            .selected_instance
            .as_ref()
            .is_some_and(|id| !ids.contains(id))
        {
            self.remember_instance(None, cx);
        } else if self.sheep.selection_dirty {
            self.save_selection(cx);
        }
        if first_load
            && self.restore_workspace
            && !self.workspace_restored
            && selected.is_none()
            && let Some(id) = &self.settings.selected_instance
            && let super::Tab::Library(pane) = self.tabs.selected()
        {
            self.selected_instances.insert(*pane, id.clone());
        }
        self.finish_creation_feedback(cx);
        if let Some(id) = selected
            && let super::Tab::Library(pane) = self.tabs.selected()
        {
            self.select_library_instance(*pane, &id, cx);
        }
        cx.notify();
        let launches = if self.onboarding.is_some() {
            Default::default()
        } else {
            std::mem::take(&mut self.sheep.pending_launches)
        };
        for request in launches {
            let home = self.home;
            cx.defer(move |cx| {
                let _ = home.update(cx, |workspace, window, cx| {
                    workspace.launch_request(request, window, cx);
                });
            });
        }
        if first_load {
            self.open_smoke_test_panes(cx);
        }
    }

    fn open_smoke_test_panes(&mut self, cx: &mut Context<Self>) {
        let Ok(pair) = std::env::var("SHEEP_SPLIT_DEMO") else {
            return;
        };
        let Some((left, right)) = pair.split_once(',').filter(|(left, right)| {
            left != right
                && [left, right]
                    .iter()
                    .all(|id| self.instances.iter().any(|instance| &instance.id == *id))
        }) else {
            self.report_error("SHEEP_SPLIT_DEMO must name two distinct installed instance IDs separated by a comma.".into(), cx);
            return;
        };
        let home = self.home;
        let left = left.to_owned();
        let right = right.to_owned();
        cx.defer(move |cx| {
            let _ = home.update(cx, |workspace, window, cx| {
                let size = window.viewport_size();
                cx.activate(true);
                window.activate_window();
                let first_pane = workspace.tabs.selected().clone();
                let second_pane = workspace.tabs.split(Direction::Right);
                workspace.tabs.select(first_pane);
                workspace.launch(&left, size, cx);
                workspace.tabs.select(second_pane);
                workspace.launch(&right, size, cx);
            });
        });
    }

    pub(super) fn start_sheep_game(
        &mut self,
        launch_id: &str,
        instance: &str,
        key: &Path,
        tab: &TabTarget,
        options: super::LaunchOptions<'_>,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.sheep;
        let Some(backend) = state.backend.clone() else {
            self.finish_start(key, Err("The launcher is still starting.".into()), cx);
            return;
        };
        if options.demo_name.is_none()
            && let Some(error) = state.account_error.clone()
        {
            self.finish_start(key, Err(error), cx);
            return;
        }
        #[cfg(windows)]
        let agent: Option<std::path::PathBuf> = None;
        #[cfg(not(windows))]
        let agent = match state.window_agent() {
            Ok(agent) => Some(agent),
            Err(error) => {
                self.finish_start(key, Err(error), cx);
                return;
            }
        };
        let console_defaults = self
            .workspace_store()
            .and_then(|launcher| launcher.read_preferences().ok())
            .unwrap_or_default();
        let console = launch::console::writer(key, &console_defaults);
        let mut parameters = backend::launch_parameters(launch_id, instance, tab, agent.as_deref());
        #[cfg(windows)]
        {
            parameters.window_size = Some([tab.width, tab.height]);
        }
        parameters.interactive_downloads = true;
        parameters.instance_uuid = options
            .restart
            .map(|restart| restart.uuid.as_str())
            .or(options.expected_uuid)
            .map(str::to_owned);
        parameters.allow_invalid_username = options.allow_invalid_username;
        if let Some(name) = options.demo_name {
            parameters.mode = LaunchMode::Demo(name);
        } else {
            if let Some(client) = options.environment {
                parameters.player = Some(LaunchPlayer {
                    environment_id: client.environment_id.clone(),
                    player_id: client.player_id.clone(),
                });
                parameters.profile_id = Some(client.profile.clone());
            } else {
                parameters.account_id = Some(
                    self.active_account()
                        .map_or_else(String::new, |a| a.id.clone()),
                );
            }
            if let Some(name) = options.offline_name {
                parameters.mode = LaunchMode::Offline(name);
            }
            if let Some(profile) = options
                .restart
                .and_then(|restart| restart.preparation.as_ref())
                .and_then(|launch| launch.profile.as_ref())
            {
                parameters.profile_id = Some(profile.clone());
            }
            if let Some(request) = options.shortcut {
                parameters.instance_uuid = Some(request.uuid.clone());
                parameters.show_window = request.show_window;
                if let Some(profile) = &request.profile {
                    parameters.profile_id = Some(profile.clone());
                }
            }
            if let Some(choice) = options.account_choice {
                parameters.instance_uuid = Some(choice.instance_uuid.clone());
                parameters.chosen_profile_id = Some(choice.profile_id.clone());
                parameters.remember_account = choice.remember;
            }
            parameters.quick_play = options.target;
        }
        let pending = match backend.queue_launch(parameters, console) {
            Ok(pending) => pending,
            Err(error) => {
                self.finish_start(key, Err(error), cx);
                return;
            }
        };
        let launch_id = launch_id.to_owned();
        let key = key.to_owned();
        cx.spawn(async move |workspace, cx| {
            let result = pending
                .recv()
                .await
                .unwrap_or_else(|_| Err("The launcher closed during preparation.".into()));
            match result {
                Ok(result) if result.account_default_changed => {
                    let refreshed = crate::backend::Accounts::load(&backend).await;
                    let _ = workspace.update(cx, |workspace, cx| {
                        if !workspace
                            .sheep_backend()
                            .is_some_and(|current| Arc::ptr_eq(current, &backend))
                        {
                            return;
                        }
                        match refreshed {
                            Ok(accounts) => {
                                workspace.set_accounts(accounts, cx);
                                if let Some(handle) = workspace.accounts_window {
                                    let _ =
                                        handle.update(cx, |view, _, cx| view.reload_accounts(cx));
                                }
                            }
                            Err(error) => workspace.report_error(error, cx),
                        }
                    });
                }
                Err(error) => {
                    let _ = workspace.update(cx, |workspace, cx| {
                        if workspace
                            .sessions
                            .iter()
                            .any(|session| session.backend_id == launch_id)
                        {
                            workspace.finish_start(&key, Err(error), cx);
                        }
                    });
                }
                Ok(_) => {}
            }
        })
        .detach();
    }

    fn sheep_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::LibraryChanged => self.discover_sheep(cx),
            Event::Import(progress) => self.receive_archive_progress(progress, cx),
            Event::Launch(event) => self.sheep_launch_event(event, cx),
        }
    }

    fn sheep_launch_event(&mut self, event: LaunchEvent, cx: &mut Context<Self>) {
        let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.backend_id == event.id)
        else {
            return;
        };
        match event.state {
            LaunchState::Log { message, level } => {
                launch::console::backend_line(&session.key, &message, level)
            }
            LaunchState::Progress(progress) if session.game.is_none() => {
                if session.progress.as_ref() != Some(&progress) {
                    session.progress = Some(progress);
                    cx.notify();
                }
            }
            LaunchState::Progress(_) => {}
            LaunchState::Started {
                pid,
                #[cfg(windows)]
                process,
                identity,
                hide_launcher,
            } if pid > 0 && session.game.is_none() => {
                session.hide_launcher_pending =
                    hide_launcher && session.preparation.environment.is_none();
                let key = session.key.clone();
                #[cfg(windows)]
                self.games.track(pid, process);
                #[cfg(not(windows))]
                let origin = super::GameShortcutOrigin {
                    pid,
                    launch_id: session.backend_id.clone(),
                };
                #[cfg(windows)]
                let _shortcut_task = None;
                #[cfg(not(windows))]
                let _shortcut_task = Self::listen_for_shortcuts(self.home, Some(origin), cx)
                    .map_err(|error| {
                        self.pending_errors
                            .push_back(format!("Game shortcuts unavailable: {error}"));
                    })
                    .ok();
                self.finish_start(
                    &key,
                    Ok(RunningGame {
                        pid,
                        identity,
                        _shortcut_task,
                    }),
                    cx,
                );
            }
            LaunchState::ProfilerWait {
                prompt_id,
                name,
                message,
            } => {
                session.profiler_wait = Some(super::profiler::ProfilerWait {
                    prompt_id,
                    name,
                    message,
                    disable: false,
                    responding: false,
                    error: None,
                });
                cx.notify();
            }
            LaunchState::MemoryPressure { prompt_id, message } => {
                self.sheep.prompts.push_back(MemoryPrompt {
                    launch_id: event.id,
                    prompt_id,
                    message,
                    focus: cx.focus_handle(),
                });
                cx.notify();
            }
            LaunchState::DownloadFailure {
                prompt_id,
                failures,
            } => {
                if !session.launch_stop_pending() {
                    launch::console::report(
                        &session.key,
                        "Minecraft could not download all required files.",
                    );
                    self.sheep
                        .download_failures
                        .push_back(DownloadFailureDialog::new(
                            session.name.clone(),
                            failures,
                            Some(DownloadPrompt {
                                launch_id: event.id,
                                prompt_id,
                            }),
                            cx,
                        ));
                    cx.notify();
                }
            }
            LaunchState::Exited {
                exit_code,
                quit_after_game_stop,
                error,
                download_failures,
                account_recovery,
            } => {
                self.sheep
                    .prompts
                    .retain(|prompt| prompt.launch_id != event.id);
                if matches!(&self.dialog, Some(Dialog::MemoryPressure(prompt)) if prompt.launch_id == event.id)
                {
                    self.dialog = None;
                    self.focus_dialog = true;
                }
                self.sheep.download_failures.retain(|failure| {
                    failure
                        .prompt
                        .as_ref()
                        .is_none_or(|prompt| prompt.launch_id != event.id)
                });
                if matches!(&self.dialog, Some(Dialog::DownloadFailure(failure)) if failure.prompt.as_ref().is_some_and(|prompt| prompt.launch_id == event.id))
                {
                    self.dialog = None;
                    self.focus_dialog = true;
                }
                let exit = GameExit {
                    code: exit_code,
                    error,
                    quit_after_game_stop,
                };
                if session.game.is_some()
                    || (exit.succeeded()
                        && account_recovery.is_none()
                        && download_failures.is_empty())
                {
                    session.exit = Some(exit);
                    self.refresh(cx);
                } else {
                    let key = session.key.clone();
                    let error = exit.error.unwrap_or_else(|| match exit_code {
                        Some(code) => format!(
                            "{} stopped before its game window opened (exit code {code}).",
                            session.name
                        ),
                        None => format!("{} stopped before its game window opened.", session.name),
                    });
                    if !download_failures.is_empty() && !session.launch_stop_pending() {
                        self.sheep
                            .download_failures
                            .push_back(DownloadFailureDialog::new(
                                session.name.clone(),
                                download_failures,
                                None,
                                cx,
                            ));
                    }
                    self.finish_start(&key, Err(error.clone()), cx);
                    if let Some(recovery) = account_recovery {
                        self.prompt_launch_recovery(recovery, error, cx);
                    }
                }
            }
            LaunchState::Started { .. } => {}
        }
    }

    pub(super) fn show_next_download_failure(&mut self, cx: &mut Context<Self>) {
        if !self.busy
            && self.dialog.is_none()
            && let Some(failure) = self.sheep.download_failures.pop_front()
        {
            self.show_dialog(Dialog::DownloadFailure(failure), cx);
        }
    }

    pub(super) fn show_memory_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.dialog.is_some() || self.palette.is_some() || self.onboarding.is_some()
        {
            return;
        }
        while let Some(prompt) = self.sheep.prompts.pop_front() {
            if self.sessions.iter().any(|session| {
                session.backend_id == prompt.launch_id && !session.launch_stop_pending()
            }) {
                self.publish_launcher_focus();
                cx.activate(true);
                window.activate_window();
                self.show_dialog(Dialog::MemoryPressure(prompt), cx);
                return;
            }
        }
    }

    pub(super) fn answer_memory_prompt(&mut self, choice: LaunchChoice, cx: &mut Context<Self>) {
        let Some(Dialog::MemoryPressure(prompt)) = self.dialog.take() else {
            return;
        };
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        let reply = LaunchResponse {
            launch_id: prompt.launch_id.clone(),
            prompt_id: prompt.prompt_id,
            choice,
        };
        cx.spawn(async move |workspace, cx| {
            let result = backend.run(Backend::launch_respond, reply).await;
            let _ = workspace.update(cx, |workspace, cx| {
                if let Err(error) = result
                    && workspace.sessions.iter().any(|session| {
                        session.backend_id == prompt.launch_id && !session.launch_stop_pending()
                    })
                {
                    workspace.cancel_launch(prompt.launch_id, cx);
                    workspace.report_error(error, cx);
                }
                workspace.publish_selection();
                cx.notify();
            });
        })
        .detach();
    }
}

pub(super) enum CreationRequest {
    Create(CreateRequest),
    FtbApp(ImportRequest),
    Archive(CreationSettings, ImportLocation),
}

#[test]
fn late_account_replies_cannot_undo_a_newer_selection() {
    let mut state = LauncherState::default();
    let snapshot = |sequence, id: &str| {
        backend::Accounts::from_snapshot(sheep_engine::AccountSnapshot {
            sequence,
            configured: true,
            active_id: id.into(),
            accounts: vec![sheep_engine::ProfileSummary {
                id: id.into(),
                ..Default::default()
            }],
            login: None,
            provider: None,
        })
        .unwrap()
    };
    assert!(state.accept_accounts(snapshot(2, "new")));
    assert!(!state.accept_accounts(snapshot(1, "old")));
    assert_eq!(state.active_id, "new");
    assert_eq!(state.profiles[0].id, "new");
    assert!(state.accept_accounts(snapshot(3, "next")));
    assert_eq!(state.active_id, "next");
}

#[test]
fn library_refresh_preserves_one_followup_and_discards_stale_results() {
    let mut state = LauncherState::default();
    let first = state.request_discovery().unwrap();
    for _ in 0..32 {
        assert_eq!(state.request_discovery(), None);
    }
    assert!(!state.finish_discovery(first));
    assert!(state.discovery_pending);
    let latest = state.request_discovery().unwrap();
    assert_eq!(latest, first + 1);
    assert!(state.finish_discovery(latest));
    assert!(!state.discovery_pending);
    let interrupted = state.request_discovery().unwrap();
    state.renaming_instance = true;
    state.discovery += 1;
    assert_eq!(state.request_discovery(), None);
    assert!(!state.finish_discovery(interrupted));
    assert_eq!(state.request_discovery(), None);
    assert!(state.discovery_pending);
    state.renaming_instance = false;
    let after_rename = state.request_discovery().unwrap();
    assert!(state.finish_discovery(after_rename));
}

#[test]
fn failed_library_open_discards_commands_before_retry() {
    use crate::backend::OpenRequest;
    let mut state = LauncherState {
        connecting: true,
        live_check: true,
        select_instance: Some("Seed".into()),
        ..Default::default()
    };
    state
        .pending_launches
        .push_back(OpenRequest::Show { id: "Seed".into() });
    state.pending_launches.push_back(OpenRequest::Launch {
        id: "Seed".into(),
        profile: None,
        show_window: false,
        offline: None,
        world: None,
        server: None,
    });
    assert_eq!(state.open_policy(), backend::OpenPolicy::Starting);
    state.library_load_failed();
    assert_eq!(state.open_policy(), backend::OpenPolicy::Failed);
    assert!(state.live_check);
    assert!(!state.connecting);
    assert!(state.pending_launches.is_empty());
    assert!(state.select_instance.is_none());
    let retry = state.request_discovery().unwrap();
    assert!(state.finish_discovery(retry));
    assert!(state.pending_launches.is_empty());
}

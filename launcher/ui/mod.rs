use crate::backend::Backend;
use sheep_engine::GroupChange;
mod account_window;
mod background;
mod command_variables;
mod console_pane;
mod copy;
mod creation;
mod creation_window;
mod drag_preview;
mod editor;
mod environment_runtime;
mod environment_window;
mod environments;
mod export;
mod input;
mod instance_actions;
mod instance_cards;
mod instance_icons;
mod java_catalog;
mod launch_account;
mod notification;
mod onboarding;
mod open_request;
mod pack_drop;
mod pack_prompt;
mod palette;
mod pane_animation;
mod pane_appearance;
mod pane_highlight;
mod panes;
mod preferences;
mod profiler;
mod remote_pack;
mod resource_target;
mod restoration;
mod scrollbar;
mod sheep;
mod shortcut;
mod tab_icons;
mod table;
pub use preferences::OpenLauncherSettings;
mod tabs;
mod theme;
mod toolbar;
pub(crate) use theme::light_mode;
mod version_list;

#[derive(Default)]
struct LaunchOptions<'a> {
    environment: Option<&'a environment_runtime::Client>,
    offline_name: Option<String>,
    demo_name: Option<String>,
    allow_invalid_username: bool,
    expected_uuid: Option<&'a str>,
    target: Option<QuickPlay>,
    restart: Option<&'a RestartLaunch>,
    shortcut: Option<&'a crate::backend::ShortcutLaunch>,
    account_choice: Option<&'a launch_account::LaunchAccountChoice>,
}

mod view;

pub use palette::{CloseTab, NewTab, NextTab, OpenCommandPalette, PreviousTab, RenameTab};

gpui::actions!(launcher, [FocusTabBar]);

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AppContext, Context, Entity, FocusHandle, Keystroke, Pixels, PromptLevel, ScrollHandle, Size,
    Subscription, Task, Window, WindowHandle,
};

use crate::{
    client::{Instance, LauncherSettings, QuickPlay, WorkspaceStore},
    keybindings::{PaneAction, TabBinding, TabCommand, TabKeybindings},
    launch::{self, GameExit, RunningGame},
    platform::{self, TabTarget},
};

use input::TextInput;
use tabs::{Tab, Tabs};

const TAB_BAR_HEIGHT: f32 = if cfg!(windows) {
    view::BELOW_TAB_BAR_HEIGHT
} else {
    44.
};
const TAB_RAIL_WIDTH: f32 = if cfg!(windows) {
    toolbar::MIN_SIDE_WIDTH
} else {
    164.
};
const WINDOW_CHROME_HEIGHT: f32 = 32.;
pub(crate) const WINDOW_CONTROLS_LEFT: f32 = 13.;
const LAUNCHER_TITLE: &str = "Sheep Launcher";

#[cfg(any(not(windows), test))]
struct GameShortcutOrigin {
    pid: u32,
    launch_id: String,
}

#[cfg(any(not(windows), test))]
impl GameShortcutOrigin {
    fn is_current(
        &self,
        sessions: &[Session],
        frontmost: u32,
        visible: impl Fn(u32) -> bool,
    ) -> bool {
        self.pid == frontmost
            && sessions.iter().any(|session| {
                session.backend_id == self.launch_id
                    && session.game.as_ref().map(RunningGame::id) == Some(self.pid)
                    && session.exit.is_none()
                    && !session.launch_stop_pending()
            })
            && visible(self.pid)
    }
}

enum CloseTarget {
    Tab(u64),
    Pane { tab_id: u64, selected: Tab },
    Others { tab_id: u64, selected: Tab },
}

impl CloseTarget {
    fn members<'a>(
        &self,
        tabs: &Tabs,
        creating: impl Fn(&Tab) -> bool,
        session_for: impl Fn(&Tab) -> Option<&'a Session>,
    ) -> Vec<CloseMember> {
        let panes = match self {
            Self::Tab(id) => tabs
                .tab_by_id(*id)
                .map(|tab| tabs.tab_members(tab))
                .unwrap_or_default(),
            Self::Pane { tab_id, selected }
                if tabs.selected() == selected
                    && tabs.tab_id(selected) == Some(*tab_id)
                    && !tabs.is_sole_library_pane()
                    && !creating(selected) =>
            {
                vec![selected]
            }
            Self::Others { tab_id, selected }
                if tabs.selected() == selected && tabs.tab_id(selected) == Some(*tab_id) =>
            {
                tabs.tab_members(selected)
                    .into_iter()
                    .filter(|pane| *pane != selected && !creating(pane))
                    .collect()
            }
            _ => return Vec::new(),
        };
        panes
            .into_iter()
            .map(|pane| {
                let session = session_for(pane);
                CloseMember {
                    pane: pane.clone(),
                    launch_id: session.map(|session| session.backend_id.clone()),
                    pid: session
                        .and_then(|session| session.game.as_ref())
                        .map(RunningGame::id),
                    stopping: session.is_some_and(|session| {
                        session.launch_stop_pending() || session.exit.is_some()
                    }),
                }
            })
            .collect()
    }
}

#[derive(Debug, PartialEq)]
struct CloseMember {
    pane: Tab,
    launch_id: Option<String>,
    pid: Option<u32>,
    stopping: bool,
}

#[derive(Clone, Copy)]
enum Restart {
    None,
    Requesting,
    Accepted {
        viewport: Size<Pixels>,
        preparing: bool,
    },
}

#[derive(Clone)]
struct LaunchPreparation {
    environment: Option<environment_runtime::Client>,
    profile: Option<String>,
    target: Option<QuickPlay>,
}

struct RestartLaunch {
    id: String,
    uuid: String,
    key: PathBuf,
    viewport: Size<Pixels>,
    preparation: Option<LaunchPreparation>,
    replaced_tab: Option<Tab>,
}

struct Session {
    restart: Restart,
    canceling_preparation: bool,
    preparation: LaunchPreparation,
    deferred_start_error: Option<String>,
    temporary_player_name: bool,
    uuid: String,
    id: String,
    key: PathBuf,
    name: String,
    game: Option<RunningGame>,
    backend_id: String,
    progress: Option<crate::backend::LaunchProgress>,
    replaced_tab: Option<Tab>,
    console: ConsoleBehavior,
    profiler_wait: Option<profiler::ProfilerWait>,
    hide_launcher_pending: bool,
    exit: Option<GameExit>,
}

impl Session {
    fn launch_stop_pending(&self) -> bool {
        self.canceling_preparation || !matches!(self.restart, Restart::None)
    }

    fn can_restart(&self) -> bool {
        !self.temporary_player_name && !self.launch_stop_pending()
    }

    fn restart_launch(&self, viewport: Size<Pixels>, preparing: bool) -> RestartLaunch {
        RestartLaunch {
            id: self.id.clone(),
            uuid: self.uuid.clone(),
            key: self.key.clone(),
            viewport,
            preparation: (preparing || self.preparation.environment.is_some())
                .then(|| self.preparation.clone()),
            replaced_tab: self.replaced_tab.clone(),
        }
    }
}

#[derive(Clone, Copy)]
struct ConsoleBehavior {
    show_on_launch: bool,
    show_on_error: bool,
    close_on_exit: bool,
}

impl ConsoleBehavior {
    fn load(launcher: &WorkspaceStore, instance: &Instance) -> Self {
        let [show_on_launch, show_on_error, close_on_exit] =
            instance.console.unwrap_or_else(|| {
                let defaults = launcher.read_preferences().unwrap_or_default();
                let flag = |name, fallback| {
                    crate::client::setting(&defaults, name).map_or(fallback, |value| {
                        value.eq_ignore_ascii_case("true") || value == "1"
                    })
                };
                [
                    flag("ShowConsole", false),
                    flag("ShowConsoleOnError", true),
                    flag("AutoCloseConsole", false),
                ]
            });
        Self {
            show_on_launch,
            show_on_error,
            close_on_exit,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum GroupChoice {
    Ungrouped,
    Existing(String),
    New,
}

struct MemoryPrompt {
    launch_id: String,
    prompt_id: String,
    message: String,
    focus: FocusHandle,
}

struct DownloadPrompt {
    launch_id: String,
    prompt_id: String,
}

struct DownloadFailureDialog {
    prompt: Option<DownloadPrompt>,
    selected: std::collections::BTreeSet<usize>,
    anchor: usize,
    name: String,
    failures: Vec<crate::backend::DownloadFailure>,
    url_scroll: Vec<ScrollHandle>,
    focus: FocusHandle,
}

const QUICK_MEMORY_MIN: (&str, &str) = ("quick-memory-minimum", "Minimum memory (MiB)");
const QUICK_MEMORY_MAX: (&str, &str) = ("quick-memory-maximum", "Maximum memory (MiB)");

enum Dialog {
    LauncherError {
        message: String,
        retry: bool,
        focus: FocusHandle,
    },
    DownloadFailure(DownloadFailureDialog),
    MemoryPressure(MemoryPrompt),
    RenameTab {
        tab: u64,
        name: Entity<TextInput>,
    },
    Add {
        creation: Box<creation::Creation>,
        name: Entity<TextInput>,
        group: Option<String>,
        from_group: bool,
        versions: Vec<crate::backend::Release>,
        version: Option<String>,
        loading: bool,
    },
    Icon(Box<instance_icons::IconDialog>),
    Edit {
        instance: Box<Instance>,
        minimum: Entity<TextInput>,
        maximum: Entity<TextInput>,
        override_memory: bool,
    },
    Copy(Box<copy::CopyDialog>),
    Export(Box<export::ExportDialog>),
    Shortcut(Box<shortcut::ShortcutDialog>),
    ResourceTarget(Box<resource_target::ResourceTarget>),
    OfflineLaunch {
        allow_invalid: bool,
        rejected_name: Option<String>,
        id: String,
        uuid: String,
        name: Entity<TextInput>,
    },
    DemoLaunch {
        allow_invalid: bool,
        rejected_name: Option<String>,
        id: String,
        uuid: String,
        name: Entity<TextInput>,
    },
    LaunchRecovery {
        focus: FocusHandle,
        recovery: crate::backend::AccountRecovery,
        reason: String,
    },
    LaunchAccount(Box<launch_account::LaunchAccountDialog>),
    Profiler(profiler::ProfilerDialog),
    StopGame {
        restart: Option<Size<Pixels>>,
        launch_id: String,
        name: String,
    },
    Remove {
        instance: Box<Instance>,
        permanent_token: Option<sheep_engine::DeleteConfirmation>,
    },
    CreateGroup {
        name: Entity<TextInput>,
    },
    RenameEnvironment {
        target: Box<environments::Selection>,
        name: Entity<TextInput>,
    },
    DeleteEnvironment {
        target: Box<environments::Selection>,
    },
    RenameGroup {
        old_name: String,
        name: Entity<TextInput>,
    },
    RemoveGroup {
        name: String,
    },
}

impl Dialog {
    fn input(&self) -> Option<&Entity<TextInput>> {
        Some(match self {
            Self::OfflineLaunch { name, .. }
            | Self::DemoLaunch { name, .. }
            | Self::Add { name, .. }
            | Self::RenameTab { name, .. }
            | Self::CreateGroup { name }
            | Self::RenameEnvironment { name, .. }
            | Self::RenameGroup { name, .. } => name,
            Self::Copy(copy) => &copy.name,
            Self::Shortcut(shortcut) if shortcut.created.is_none() => &shortcut.name,
            Self::ResourceTarget(dialog)
                if matches!(dialog.result, Some(Ok(_))) && !dialog.installed =>
            {
                &dialog.query
            }
            Self::Edit { minimum, .. } => minimum,
            _ => return None,
        })
    }

    fn input_focus(&self, cx: &Context<Workspace>) -> Option<FocusHandle> {
        if let Self::MemoryPressure(prompt) = self {
            return Some(prompt.focus.clone());
        }
        if let Self::DownloadFailure(dialog) = self {
            return Some(dialog.focus.clone());
        }
        if let Self::LaunchRecovery { focus, .. } | Self::LauncherError { focus, .. } = self {
            return Some(focus.clone());
        }
        if let Self::LaunchAccount(dialog) = self {
            return Some(dialog.focus.clone());
        }
        if let Self::Profiler(dialog) = self {
            return Some(dialog.focus.clone());
        }
        if let Self::Icon(dialog) = self {
            return Some(dialog.focus.clone());
        }
        if let Self::Export(dialog) = self {
            return Some(dialog.focus.clone());
        }
        self.input().map(|input| input.read(cx).focus_handle())
    }
}

#[derive(Clone, Copy)]
struct TabStripDrag {
    outside: bool,
    ghost_since: Option<Instant>,
    over_pane: bool,
    source: u64,
    target: u64,
    grab: gpui::Point<Pixels>,
    width: Pixels,
}

type PaneHeaderHoverKey = (Tab, &'static str);
type PaneHeaderHoverZone = (PaneHeaderHoverKey, gpui::Bounds<Pixels>, bool);
type GamePaneBounds = (u32, gpui::Bounds<Pixels>);

pub struct Workspace {
    game_only: Option<u32>,
    accounts_window: Option<WindowHandle<account_window::AccountsWindow>>,
    opening_accounts: bool,
    add_player_window: Option<WindowHandle<environment_window::EnvironmentWindow>>,
    opening_add_player: bool,
    creation_window: Option<creation_window::Draft>,
    pending_pack_drops: VecDeque<PathBuf>,
    pack_drop_errors: Vec<String>,
    preferences: Option<WindowHandle<preferences::Preferences>>,
    environment_preferences: Option<WindowHandle<preferences::Preferences>>,
    opening_preferences: bool,
    background: background::Background,
    background_editor: Option<(u64, gpui::Entity<background::BackgroundEditor>)>,
    onboarding: Option<onboarding::Onboarding>,
    editors: std::collections::HashMap<String, Option<gpui::WindowHandle<editor::Editor>>>,
    console_panes: std::collections::HashMap<PathBuf, gpui::Entity<console_pane::ConsolePane>>,
    console_window_requests: std::collections::HashMap<String, editor::ConsoleWindowRequest>,
    home: WindowHandle<Self>,
    overview_dismissed: bool,
    focus: FocusHandle,
    tab_bar_focus: FocusHandle,
    toolbar_focus: FocusHandle,
    toolbar_keyboard_reveal: bool,
    toolbar: toolbar::Preferences,
    toolbar_buttons: toolbar::Buttons,
    pane_appearance: pane_appearance::Preferences,
    pause_animated_backgrounds: bool,
    pane_motion: pane_animation::Motion,
    pane_highlight: pane_highlight::Highlight,
    tab_icon_preferences: tab_icons::Preferences,
    side_toolbar_open: Option<bool>,
    left_toolbar_width: f32,
    right_toolbar_width: f32,
    side_toolbar_resize: Option<f32>,
    toolbar_revealed: bool,
    toolbar_overlay: Option<[f32; 4]>,
    pane_insets: [f32; 4],
    palette: Option<palette::CommandPalette>,
    window_background: Option<gpui::WindowBackgroundAppearance>,
    presented_backdrops: Vec<u32>,
    fullscreen_chrome: Option<(bool, f32)>,
    #[cfg(target_os = "macos")]
    native_titlebar_hidden: bool,
    native_controls_position: Option<gpui::Point<Pixels>>,
    focus_dialog: bool,
    #[cfg(not(windows))]
    selection: std::io::Result<platform::TabSelection>,
    #[cfg(windows)]
    games: platform::GameWindows,
    #[cfg(windows)]
    taskbar: platform::Taskbar,
    sessions: Vec<Session>,
    environment_runs: Vec<environment_runtime::Run>,
    tabs: Tabs,
    restore_workspace: bool,
    workspace_restored: bool,
    hovered_tab: Option<u64>,
    tooltip: Option<view::Tooltip>,
    floating_drag: Option<panes::FloatDrag>,
    placement_pending: bool,
    live_drag_pid: Option<u32>,
    rebound: Option<panes::Rebound>,
    moving_pane: Option<Tab>,
    pane_tab_timer: Option<(u64, Task<()>)>,
    tab_drag: Option<TabStripDrag>,
    tab_preview: Option<(u64, Entity<view::DraggedTabPill>)>,
    tab_landing: Option<(u64, gpui::Point<Pixels>)>,
    close_pending: bool,
    pane_size: [f32; 2],
    pane_resize: Option<panes::PaneDrag>,
    hovered_game: Option<u32>,
    _pane_focus: Option<Task<()>>,
    tab_scroll_handle: ScrollHandle,
    selected_instances: HashMap<u64, String>,
    instance_name_previews: HashMap<String, String>,
    frontend_lock: crate::backend::Owner,
    background_writes: crate::client::BackgroundWrites,
    pending_imports: std::collections::VecDeque<String>,
    sidebar_scroll: ScrollHandle,
    sidebar_bounds: Rc<std::cell::Cell<gpui::Bounds<Pixels>>>,
    sidebar_menu: Option<gpui::Point<Pixels>>,
    customizing_sidebar: bool,
    sidebar_picker_position: Option<gpui::Point<gpui::Pixels>>,
    sidebar_picker_drag_offset: Option<gpui::Point<gpui::Pixels>>,
    game_sidebar_open: bool,
    hovered_pane_header: Option<PaneHeaderHoverKey>,
    pane_header_hover_zones: Rc<RefCell<Vec<PaneHeaderHoverZone>>>,
    game_pane_bounds: Rc<RefCell<Vec<GamePaneBounds>>>,
    pane_header_focus: RefCell<HashMap<Tab, FocusHandle>>,
    library_scrolls: RefCell<HashMap<u64, ScrollHandle>>,
    library_keyboard: RefCell<HashMap<u64, view::LibraryKeyboard>>,
    toolbar_menu: Option<preferences::ToolbarMenu>,
    library_menu: Option<view::LibraryMenu>,
    launcher: Option<WorkspaceStore>,
    sheep: sheep::LauncherState,
    instances: Vec<Instance>,
    groups: std::collections::BTreeMap<String, bool>,
    environment_cards: Vec<environments::Environment>,
    creating_environment: Option<environments::PendingEnvironment>,
    ungrouped_collapsed: bool,
    global_play_time: Option<String>,
    instance_card_size: instance_cards::Size,
    edit_instance_on_double_click: bool,
    pending_errors: VecDeque<String>,
    settings: LauncherSettings,
    busy: bool,
    dialog: Option<Dialog>,
    dialog_error: Option<String>,
    _refresh: Task<()>,
    _game_shortcuts: Option<Task<()>>,
    _shortcut_recorder: Subscription,
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.frontend_lock.stop_accepting();
        self.background_writes.close();
        self.cancel_pane_resize();
        self.save_workspace();
        if let Some(backend) = self.sheep_backend() {
            backend.shutdown();
        }
        #[cfg(not(windows))]
        platform::register_tabs_hotkey(None);
    }
}

impl Workspace {
    fn should_close_overview(window: &mut Window, app: &mut gpui::App) -> bool {
        if app.windows().len() <= 1 {
            return true;
        }
        let Some(owner) = window.root::<Self>().flatten() else {
            return true;
        };
        owner.update(app, |workspace, _| {
            workspace.save_workspace();
            workspace.overview_dismissed = true;
        });
        #[cfg(not(windows))]
        platform::dismiss_overview();
        #[cfg(windows)]
        window.minimize_window();
        false
    }

    pub fn new(
        window: &mut Window,
        owner: crate::backend::Owner,
        invocation: crate::backend::Invocation,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(not(windows))]
        platform::bind_overview_window(window);
        window.on_window_should_close(cx, Self::should_close_overview);
        cx.observe_window_activation(window, |workspace, window, _cx| {
            #[cfg(windows)]
            let dismissing = false;
            #[cfg(not(windows))]
            let dismissing = platform::overview_is_dismissing();
            if window.is_window_active() && !dismissing {
                workspace.overview_dismissed = false;
                #[cfg(windows)]
                if !workspace.game_overlay_open()
                    && workspace
                        .selected_session()
                        .is_some_and(|s| s.game.is_some())
                {
                    workspace.publish_game_layout(true);
                    _cx.notify();
                }
            }
        })
        .detach();
        let overview = window.window_handle();
        let workspace = cx.weak_entity();
        cx.on_window_closed(move |app, _| {
            if app.windows().as_slice() == [overview] {
                let workspace = workspace.clone();
                app.defer(move |app| {
                    if app.windows().as_slice() == [overview]
                        && let Some(owner) = workspace.upgrade()
                        && owner.read(app).overview_dismissed
                    {
                        app.quit();
                    }
                });
            }
        })
        .detach();
        #[cfg(not(windows))]
        platform::set_overview_pane_insets([0., TAB_BAR_HEIGHT, 0., 0.]);
        #[cfg(target_os = "macos")]
        platform::accept_library_url_drops(window, cx);
        cx.observe_self(Self::advance_pack_drop).detach();
        cx.on_app_quit(|workspace, _| {
            workspace.frontend_lock.stop_accepting();
            workspace.background_writes.close();
            workspace.save_workspace();
            std::future::ready(())
        })
        .detach();
        let refresh = cx.spawn(async move |workspace, cx| {
            let mut last_session_check = Instant::now();
            #[cfg(not(windows))]
            let mut last_pane_tint_refresh = Instant::now();
            let mut interval = Duration::from_millis(400);
            loop {
                cx.background_executor().timer(interval).await;
                let Ok(next_interval) = workspace.update(cx, |workspace, cx| {
                    #[cfg(not(windows))]
                    let chrome = platform::fullscreen_chrome(TAB_BAR_HEIGHT);
                    #[cfg(not(windows))]
                    if chrome != workspace.fullscreen_chrome {
                        workspace.fullscreen_chrome = chrome;
                        cx.notify();
                    }
                    if last_session_check.elapsed() >= Duration::from_millis(400) {
                        last_session_check = Instant::now();
                        workspace.refresh(cx);
                    }
                    #[cfg(windows)]
                    return workspace.refresh_windows_games(cx);
                    #[cfg(not(windows))]
                    {
                        let watch_game_hover_header = workspace.pane_appearance.header_behavior
                            == pane_appearance::HeaderBehavior::Hover;
                        let watch_games = (watch_game_hover_header
                            || (workspace.tabs.has_split() && !workspace.tabs.is_zoomed()))
                            && workspace.game_only.is_none()
                            && !workspace.game_overlay_open()
                            && workspace.live_drag_pid.is_none()
                            && workspace
                                .selection
                                .as_ref()
                                .is_ok_and(|s| s.has_visible_games());
                        if last_pane_tint_refresh.elapsed() >= Duration::from_secs(2)
                            && workspace.game_only.is_none()
                            && workspace.pane_appearance.game_padding() != [0, 0]
                            && workspace
                                .selection
                                .as_ref()
                                .is_ok_and(|selection| selection.has_visible_games())
                        {
                            last_pane_tint_refresh = Instant::now();
                            cx.notify();
                        }
                        let (hovered, pointer) = watch_games
                            .then(platform::game_pane_pointer)
                            .unwrap_or_default();
                        if hovered != workspace.hovered_game {
                            workspace.hovered_game = hovered;
                            cx.notify();
                        }
                        let mut header_pids = Vec::new();
                        if watch_game_hover_header {
                            let next = pointer
                                .filter(|_| {
                                    !cx.has_active_drag() && workspace.pane_resize.is_none()
                                })
                                .and_then(|position| workspace.pane_header_at(position));
                            let zones = workspace.pane_header_hover_zones.borrow();
                            if watch_games {
                                let game_panes = workspace.game_pane_bounds.borrow();
                                header_pids = game_panes
                                    .iter()
                                    .filter_map(|(pid, game_bounds)| {
                                        zones
                                            .iter()
                                            .any(|((pane, _), bounds, focused)| {
                                                let active = *focused
                                                    || next.as_ref().is_some_and(|(hovered, _)| {
                                                        hovered == pane
                                                    });
                                                active
                                                    && (bounds.intersects(game_bounds)
                                                        || workspace
                                                            .pane_session(pane)
                                                            .and_then(|session| {
                                                                session.game.as_ref()
                                                            })
                                                            .is_some_and(|game| game.id() == *pid))
                                            })
                                            .then_some(*pid)
                                    })
                                    .collect();
                            }
                            if watch_games && workspace.hovered_pane_header != next {
                                workspace.hovered_pane_header = next;
                                cx.notify();
                            }
                        }
                        if workspace.publish_game_header_chrome(&header_pids) {
                            cx.notify();
                        }
                        Duration::from_millis(if chrome.is_some() || watch_games {
                            30
                        } else {
                            400
                        })
                    }
                }) else {
                    break;
                };
                interval = next_interval;
            }
        });

        #[cfg(windows)]
        let pane_focus = None;
        #[cfg(not(windows))]
        let pane_focus = platform::PaneFocus::listen().ok().map(|events| {
            cx.spawn(async move |workspace, cx| {
                while let Some(pid) = events.receive().await {
                    if workspace
                        .update(cx, |workspace, cx| {
                            if platform::frontmost_pid() == pid {
                                workspace.reflect_game_focus(pid, cx);
                                if workspace
                                    .selection
                                    .as_ref()
                                    .is_ok_and(|selection| selection.has_visible_games())
                                {
                                    cx.notify();
                                }
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
        });
        let home = overview.downcast::<Self>().expect("library window");
        #[cfg(windows)]
        let (game_shortcuts, shortcut_error) = (None, None);
        #[cfg(not(windows))]
        let (game_shortcuts, shortcut_error) = match Self::listen_for_shortcuts(home, None, cx) {
            Ok(task) => (Some(task), None),
            Err(error) => (
                None,
                Some(format!("Focus Tab Bar shortcut unavailable: {error}")),
            ),
        };
        let root = cx.weak_entity();
        let host = window.window_handle();
        let shortcut_recorder = cx.intercept_keystrokes(move |event, window, app| {
            if window.window_handle() != host {
                return;
            }
            if let Some(root) = root.upgrade()
                && root
                    .read(app)
                    .handles_palette_shortcut(&event.keystroke, app)
            {
                root.update(app, |workspace, cx| {
                    workspace.intercept_palette_shortcut(&event.keystroke, window, cx)
                });
            }
        });
        let root = cx.weak_entity();
        gpui::App::on_action(cx, move |_: &OpenLauncherSettings, app| {
            let root = root.clone();
            app.defer(move |app| {
                let _ = root.update(app, |workspace, cx| workspace.open_preferences(cx));
            });
        });
        let mut workspace = Self {
            game_only: None,
            accounts_window: None,
            opening_accounts: false,
            add_player_window: None,
            opening_add_player: false,
            creation_window: None,
            pending_pack_drops: VecDeque::new(),
            pack_drop_errors: Vec::new(),
            preferences: None,
            environment_preferences: None,
            opening_preferences: false,
            background: Default::default(),
            background_editor: None,
            onboarding: None,
            editors: Default::default(),
            console_window_requests: Default::default(),
            console_panes: Default::default(),
            home,
            overview_dismissed: false,
            focus: cx.focus_handle(),
            tab_bar_focus: cx.focus_handle(),
            toolbar_focus: cx.focus_handle(),
            toolbar_keyboard_reveal: false,
            toolbar: toolbar::Preferences::default(),
            toolbar_buttons: toolbar::Buttons::default(),
            pane_appearance: pane_appearance::Preferences::default(),
            pause_animated_backgrounds: false,
            pane_motion: Default::default(),
            pane_highlight: Default::default(),
            tab_icon_preferences: tab_icons::Preferences::default(),
            side_toolbar_open: None,
            left_toolbar_width: TAB_RAIL_WIDTH,
            right_toolbar_width: TAB_RAIL_WIDTH,
            side_toolbar_resize: None,
            toolbar_revealed: true,
            toolbar_overlay: None,
            pane_insets: [0., TAB_BAR_HEIGHT, 0., 0.],
            palette: None,
            window_background: None,
            presented_backdrops: Vec::new(),
            fullscreen_chrome: None,
            #[cfg(target_os = "macos")]
            native_titlebar_hidden: false,
            native_controls_position: None,
            focus_dialog: false,
            #[cfg(not(windows))]
            selection: platform::TabSelection::new(),
            #[cfg(windows)]
            games: platform::GameWindows::new(window),
            #[cfg(windows)]
            taskbar: platform::Taskbar::default(),
            sessions: Vec::new(),
            environment_runs: Vec::new(),
            tabs: Tabs::new(),
            restore_workspace: true,
            workspace_restored: false,
            hovered_tab: None,
            tooltip: None,
            floating_drag: None,
            placement_pending: false,
            live_drag_pid: None,
            rebound: None,
            moving_pane: None,
            pane_tab_timer: None,
            tab_drag: None,
            tab_preview: None,
            tab_landing: None,
            close_pending: false,
            pane_size: [1., 1.],
            pane_resize: None,
            hovered_game: None,
            _pane_focus: pane_focus,
            tab_scroll_handle: ScrollHandle::new(),
            selected_instances: HashMap::new(),
            instance_name_previews: HashMap::new(),
            frontend_lock: owner,
            background_writes: Default::default(),
            pending_imports: Default::default(),
            sidebar_scroll: ScrollHandle::new(),
            sidebar_bounds: Rc::default(),
            sidebar_menu: None,
            customizing_sidebar: false,
            sidebar_picker_position: None,
            sidebar_picker_drag_offset: None,
            game_sidebar_open: false,
            hovered_pane_header: None,
            pane_header_hover_zones: Rc::default(),
            game_pane_bounds: Rc::default(),
            pane_header_focus: RefCell::default(),
            library_scrolls: RefCell::default(),
            library_keyboard: RefCell::default(),
            toolbar_menu: None,
            library_menu: None,
            launcher: None,
            sheep: sheep::LauncherState::default(),
            instances: Vec::new(),
            groups: Default::default(),
            environment_cards: Vec::new(),
            creating_environment: None,
            ungrouped_collapsed: false,
            global_play_time: None,
            instance_card_size: instance_cards::Size::default(),
            edit_instance_on_double_click: false,
            pending_errors: shortcut_error.into_iter().collect(),
            settings: LauncherSettings::default(),
            busy: false,
            dialog: None,
            dialog_error: None,
            _refresh: refresh,
            _game_shortcuts: game_shortcuts,
            _shortcut_recorder: shortcut_recorder,
        };
        workspace.sheep.data_override = invocation.data;
        workspace.sheep.live_check = invocation.live_check;
        workspace.receive_open_request(invocation.request, cx);
        workspace.open_library(cx);
        workspace.apply_shortcuts(cx);
        workspace
    }

    #[cfg(not(windows))]
    fn listen_for_shortcuts(
        home: WindowHandle<Self>,
        origin: Option<GameShortcutOrigin>,
        cx: &mut Context<Self>,
    ) -> std::io::Result<Task<()>> {
        let shortcuts = platform::GameShortcuts::listen(origin.as_ref().map(|origin| origin.pid))?;
        Ok(cx.spawn(async move |_, cx| {
            while let Some(shortcut) = shortcuts.receive().await {
                if home
                    .update(cx, |workspace, window, cx| {
                        workspace.game_shortcut(shortcut, origin.as_ref(), window, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        }))
    }

    #[cfg(not(windows))]
    fn game_shortcut(
        &mut self,
        shortcut: platform::GameShortcut,
        origin: Option<&GameShortcutOrigin>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.close_pending {
            return;
        }
        if matches!(shortcut, platform::GameShortcut::FocusTabBar) {
            if self.editing_palette_shortcut()
                && let Some(binding) = self.settings.keybindings.binding(TabCommand::FocusTabBar)
            {
                self.record_global_palette_shortcut(&binding.keystroke(), window, cx);
            } else if self.dialog.is_none() {
                self.run_command(TabCommand::FocusTabBar, window, cx);
            }
            return;
        }
        let Some(origin) = origin else {
            return;
        };
        if !origin.is_current(&self.sessions, platform::frontmost_pid(), |pid| {
            !self.game_overlay_open()
                && self
                    .visible_games()
                    .iter()
                    .any(|(visible, _)| *visible == pid)
        }) {
            return;
        }
        self.reflect_game_focus(origin.pid, cx);
        if self
            .selected_session()
            .is_none_or(|session| session.backend_id != origin.launch_id)
            || platform::frontmost_pid() != origin.pid
        {
            return;
        }
        self.handle_shortcut(shortcut, window, cx);
        if self.game_overlay_open()
            || self
                .selected_session()
                .is_none_or(|session| session.game.is_none())
        {
            cx.activate(true);
            window.activate_window();
        }
    }

    fn has_open_editors(&self, cx: &gpui::App) -> bool {
        self.editors
            .values()
            .any(|handle| handle.is_none_or(|window| window.read(cx).is_ok()))
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.show_pending_recovery(cx);
        while let Some(request) = self
            .frontend_lock
            .requests
            .pop_for_engine(self.sheep.open_policy())
        {
            self.receive_open_request(request, cx);
        }
        self.handle_resource_open(cx);
        self.refresh_preparing_restarts(cx);
        if self.game_overlay_open() && self.presented_backdrops != self.game_backdrops() {
            cx.notify();
        }
        let mut exited = Vec::new();
        let mut environment_exits = Vec::new();
        let mut restarts = Vec::new();
        let mut consoles = Vec::new();
        let mut quit_after_game_stop = false;
        let restart_blocked = self.restart_blocked();
        self.sessions.retain_mut(|session| {
            if matches!(session.restart, Restart::Requesting) {
                return true;
            }
            if matches!(session.restart, Restart::Accepted { preparing, .. }
                if preparing || session.preparation.environment.is_some()
            ) && restart_blocked
                && self.tabs.tab_id(&Tab::Game(session.key.clone())).is_some()
            {
                return true;
            }
            let Some(exit) = session.exit.take() else {
                return true;
            };
            let message = exit.message(&session.name);
            let failed = !exit.succeeded();
            launch::console::report(&session.key, &message);
            #[cfg(windows)]
            if let Some(game) = &session.game {
                self.games.forget(game.id(), cx);
            }
            #[cfg(not(windows))]
            if let (Some(game), Ok(selection)) = (&session.game, &self.selection) {
                selection.forget_game(game.id());
            }
            if let Restart::Accepted {
                viewport,
                preparing,
            } = session.restart
            {
                restarts.push(session.restart_launch(viewport, preparing));
            } else if let Some(client) = &session.preparation.environment {
                environment_exits.push((
                    client.clone(),
                    (failed && !session.canceling_preparation).then_some(message),
                ));
            } else {
                consoles.push((session.id.clone(), session.console, failed));
                quit_after_game_stop = exit.should_quit();
            }
            if matches!(session.restart, Restart::None) {
                exited.push((Tab::Game(session.key.clone()), session.replaced_tab.take()));
            }
            false
        });
        for (client, error) in environment_exits {
            self.environment_exit(&client, error);
        }
        if exited.is_empty() && restarts.is_empty() {
            self.refresh_game_only(cx);
            return;
        }
        if let Some(Dialog::StopGame { launch_id, .. }) = &self.dialog
            && !self.sessions.iter().any(|s| &s.backend_id == launch_id)
        {
            self.close_dialog(cx);
        }
        self.discover_sheep(cx);
        let previous = self.tabs.selected().clone();
        let visible_exit = exited
            .iter()
            .any(|(tab, _)| self.tabs.tab_id(tab) == self.tabs.tab_id(&previous));
        for (tab, replaced) in exited {
            self.tabs.finish_game(&tab, replaced);
        }
        if visible_exit {
            self.cancel_pane_resize();
            self.publish_selection_with_activation(self.tabs.selected() != &previous);
        }
        for (id, behavior, failed) in consoles {
            if failed && behavior.show_on_error {
                self.open_instance_console(&id, cx);
            } else if !failed && behavior.close_on_exit {
                self.close_instance_console(&id, cx);
            }
        }
        let restarting = !restarts.is_empty();
        for restart in restarts {
            self.relaunch(restart, cx);
        }
        if !restarting
            && quit_after_game_stop
            && self.sessions.is_empty()
            && self.sheep.pending_launches.is_empty()
            && self.pending_imports.is_empty()
            && !self.busy
            && self.sheep.creating.is_none()
            && self.dialog.is_none()
            && !self.has_open_editors(cx)
            && !self.opening_preferences
            && self
                .environment_preferences
                .is_none_or(|window| window.read(cx).is_err())
            && self
                .preferences
                .is_none_or(|window| window.read(cx).is_err())
            && self
                .accounts_window
                .is_none_or(|window| window.read(cx).is_err())
        {
            cx.quit();
        }
        cx.notify();
    }

    fn refresh_preparing_restarts(&mut self, cx: &mut Context<Self>) {
        let blocked = self.restart_blocked();
        let ready = self
            .sessions
            .iter_mut()
            .filter(|session| {
                session.deferred_start_error.is_some()
                    && match session.restart {
                        Restart::Requesting => false,
                        Restart::Accepted { .. } => {
                            !blocked || self.tabs.tab_id(&Tab::Game(session.key.clone())).is_none()
                        }
                        Restart::None => true,
                    }
            })
            .filter_map(|session| {
                session
                    .deferred_start_error
                    .take()
                    .map(|error| (session.key.clone(), error))
            })
            .collect::<Vec<_>>();
        for (key, error) in ready {
            self.finish_start(&key, Err(error), cx);
        }
    }

    fn restart_blocked(&self) -> bool {
        self.busy || self.dialog.is_some() || self.palette.is_some()
    }

    fn relaunch(&mut self, restart: RestartLaunch, cx: &mut Context<Self>) {
        let tab = Tab::Game(restart.key.clone());
        if let Some(preparation) = &restart.preparation
            && let Some(client) = &preparation.environment
        {
            self.relaunch_environment_client(client, restart.viewport, cx);
            return;
        }
        if restart.preparation.is_some() && self.tabs.tab_id(&tab).is_none() {
            return;
        }
        if !self.restart_blocked()
            && self.instances.iter().any(|instance| {
                instance.id == restart.id
                    && instance.uuid == restart.uuid
                    && instance.path == restart.key
            })
        {
            self.tabs.select(tab.clone());
            self.launch_with_options(
                &restart.id,
                None,
                restart.viewport,
                LaunchOptions {
                    target: restart
                        .preparation
                        .as_ref()
                        .and_then(|launch| launch.target.clone()),
                    restart: Some(&restart),
                    ..Default::default()
                },
                cx,
            );
        } else if self.sheep_backend().is_some() {
            self.report_error(
                "Could not restart the instance. Launch it again when ready.".into(),
                cx,
            );
        }
        if self.session_for(&restart.id).is_none() {
            self.tabs.finish_game(&tab, restart.replaced_tab);
            self.publish_selection();
        }
    }

    #[cfg(windows)]
    fn refresh_windows_games(&mut self, cx: &mut Context<Self>) -> Duration {
        if self.games.poll(cx) || (self.hovered_tab.is_some() && self.games.has_games()) {
            cx.notify();
        }
        if let Some(pid) = self.games.focus_pid() {
            self.reflect_game_focus(pid, cx);
        }
        if let Some((pid, command)) = self.games.keyboard_command(
            !self.close_pending && !self.game_overlay_open(),
            &self.settings.keybindings,
        ) {
            let bindings = self.settings.keybindings.clone();
            let home = self.home;
            cx.defer(move |cx| {
                let _ = home.update(cx, |workspace, window, cx| {
                    if bindings == workspace.settings.keybindings
                        && !workspace.close_pending
                        && !workspace.game_overlay_open()
                        && workspace.games.focus_pid() == Some(pid)
                        && workspace
                            .selected_session()
                            .and_then(|s| s.game.as_ref())
                            .map(RunningGame::id)
                            == Some(pid)
                    {
                        workspace.run_command(command, window, cx);
                    }
                });
            });
        }
        if self.games.has_games() && !self.game_overlay_open() && self.game_only.is_none() {
            let hovered = self
                .games
                .pointer()
                .and_then(|point| self.pane_header_at(point));
            if self.hovered_pane_header != hovered {
                self.hovered_pane_header = hovered;
                cx.notify();
            }
        }
        if self.sessions.iter().any(|session| session.game.is_some()) {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(400)
        }
    }

    fn refresh_game_only(&mut self, cx: &mut Context<Self>) {
        if self.game_overlay_open() || self.game_only.is_some() {
            return;
        }
        let Tab::Game(key) = self.tabs.selected() else {
            return;
        };
        let Some(session) = self.sessions.iter_mut().find(|session| &session.key == key) else {
            return;
        };
        let Some(pid) = session.game.as_ref().map(RunningGame::id) else {
            return;
        };
        #[cfg(windows)]
        let presented = self.games.visible(pid);
        #[cfg(not(windows))]
        let presented = self
            .selection
            .as_ref()
            .is_ok_and(|selection| selection.has_presented_pane(pid));
        if session.hide_launcher_pending && !session.launch_stop_pending() && presented {
            session.hide_launcher_pending = false;
            self.game_only = Some(pid);
            self.hovered_game = None;
            self.tooltip = None;
            #[cfg(windows)]
            self.publish_game_layout(self.games.focus_pid() == Some(pid));
            #[cfg(not(windows))]
            self.publish_game_layout(platform::frontmost_pid() == pid);
            cx.notify();
        }
    }

    fn selected_session(&self) -> Option<&Session> {
        self.pane_session(self.tabs.selected())
    }

    #[cfg(windows)]
    fn game_backdrops(&self) -> Vec<u32> {
        Vec::new()
    }

    #[cfg(not(windows))]
    fn game_backdrops(&self) -> Vec<u32> {
        let Ok(selection) = &self.selection else {
            return Vec::new();
        };
        if !self.requires_game_underlay() {
            return self
                .visible_games()
                .into_iter()
                .map(|(pid, _)| pid)
                .filter(|pid| {
                    selection.needs_header_backdrop(*pid)
                        || (self.presented_backdrops.contains(pid)
                            && selection.awaiting_front(*pid))
                })
                .collect();
        }
        self.visible_games()
            .into_iter()
            .map(|(pid, _)| pid)
            .filter(|pid| {
                self.presented_backdrops.contains(pid) || selection.has_presented_pane(*pid)
            })
            .collect()
    }

    fn tab_identity(&self, tab: &Tab) -> Option<&sheep_engine::LaunchIdentity> {
        if !self.tab_icon_preferences.use_username {
            return None;
        }
        self.pane_session(tab)?.game.as_ref()?.identity.as_ref()
    }

    fn tab_title<'a>(&'a self, tab: &'a Tab) -> &'a str {
        self.tab_identity(tab).map_or_else(
            || self.pane_name(tab),
            |identity| identity.username.as_str(),
        )
    }

    fn pane_name<'a>(&'a self, tab: &'a Tab) -> &'a str {
        match tab {
            Tab::Library(_) => LAUNCHER_TITLE,
            Tab::Console(path) if !self.instances.iter().any(|instance| instance.path == *path) => {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Console")
            }
            Tab::Console(_) => "Console",
            Tab::Game(key) => self
                .sessions
                .iter()
                .find(|session| &session.key == key)
                .map_or("Minecraft", |session| &session.name),
        }
    }

    fn display_tab_title(&self, tab: &Tab) -> String {
        self.tabs
            .custom_title(tab)
            .unwrap_or_else(|| self.tab_title(tab))
            .to_owned()
    }

    fn open_tab_rename(&mut self, cx: &mut Context<Self>) {
        let selected = self.tabs.selected();
        let tab = self
            .tabs
            .tab_id(selected)
            .expect("selected tab is in the tab strip");
        let title = self.display_tab_title(selected);
        let name = cx.new(|cx| TextInput::new("", title, cx).verbatim_placeholder());
        self.show_dialog(Dialog::RenameTab { tab, name }, cx);
    }

    fn publish_selection(&mut self) {
        self.publish_selection_with_activation(true);
    }

    fn publish_launcher_focus(&mut self) {
        self.publish_selection_with_activation(false);
    }

    fn scroll_to_selected_tab(&self) {
        if let Some(index) = self.tabs.iter().position(|tab| tab == self.tabs.selected()) {
            self.tab_scroll_handle.scroll_to_item(index);
        }
    }

    fn publish_selection_with_activation(&mut self, activate_game: bool) {
        self.scroll_to_selected_tab();
        self.publish_game_layout(activate_game);
    }

    fn round_game_pane_top(&self) -> bool {
        self.game_only.is_none()
            && self.pane_appearance.style == pane_appearance::Style::Comfortable
            && self.pane_appearance.header_behavior != pane_appearance::HeaderBehavior::Always
    }

    #[cfg(not(windows))]
    fn publish_game_header_chrome(&mut self, hovered_pids: &[u32]) -> bool {
        let round_top = self.round_game_pane_top();
        let radius = self.game_corner_radius();
        if let Ok(selection) = &mut self.selection
            && selection.set_header_chrome(
                round_top,
                radius,
                hovered_pids,
                &self.presented_backdrops,
            )
        {
            self.update_game_placement();
            return true;
        }
        false
    }

    fn publish_game_layout(&mut self, activate_game: bool) {
        let pid = self
            .selected_session()
            .and_then(|session| session.game.as_ref())
            .map(RunningGame::id);
        self.placement_pending = false;
        let overlay = self.requires_game_underlay();
        #[cfg(not(windows))]
        if !overlay && self.floating_game_gesture().is_some() {
            self.hovered_pane_header = None;
            self.publish_game_header_chrome(&[]);
        }
        if self.game_only != pid || overlay {
            self.game_only = None;
        }
        if activate_game && pid.is_some() {
            self.tooltip = None;
        }
        #[cfg(windows)]
        self.games
            .activate(if activate_game && !overlay { pid } else { None });
        #[cfg(not(windows))]
        {
            let panes = self.visible_games();
            let cutouts = self.game_occlusions(&panes);
            let result = self
                .selection
                .as_mut()
                .map_err(|error| error.to_string())
                .and_then(|selection| {
                    selection.set_pane_occlusions(&cutouts);
                    selection
                        .select_layout(pid, &panes, overlay, activate_game)
                        .map_err(|error| error.to_string())
                });
            self.sync_live_drag();
            if let Err(error) = result {
                if !overlay && activate_game && pid.is_some() {
                    self.pending_errors
                        .push_back(format!("Couldn’t switch the game tab: {error}"));
                }
            } else if let Some(pid) = pid
                && !overlay
                && activate_game
            {
                platform::yield_to_game(pid);
            }
        }
    }

    #[cfg(not(windows))]
    fn sync_live_drag(&mut self) {
        let pid = self
            .floating_game_gesture()
            .filter(|_| !self.requires_game_underlay());
        if self.live_drag_pid != pid {
            self.live_drag_pid = pid;
            platform::set_live_pane_drag(pid);
        }
    }

    fn update_game_placement(&mut self) {
        self.placement_pending = false;
        #[cfg(not(windows))]
        {
            let panes = self.visible_games();
            let cutouts = self.game_occlusions(&panes);
            if let Ok(selection) = &mut self.selection
                && (selection.has_visible_games() || !panes.is_empty())
            {
                selection.set_pane_occlusions(&cutouts);
                let _ = selection.update_placement(&panes);
            }
        }
    }

    fn set_toolbar_preferences(&mut self, prefs: toolbar::Preferences, cx: &mut Context<Self>) {
        if self.toolbar == prefs {
            return;
        }
        if self.toolbar.layout != prefs.layout {
            self.tab_scroll_handle = ScrollHandle::new();
            self.toolbar_revealed = false;
        }
        let sidebar_side_changed = (self.toolbar.layout == toolbar::Layout::Right)
            != (prefs.layout == toolbar::Layout::Right);
        self.toolbar = prefs;
        if sidebar_side_changed {
            self.update_game_placement();
        }
        self.side_toolbar_open = None;
        self.side_toolbar_resize = None;
        self.toolbar_keyboard_reveal = false;
        cx.notify();
    }

    fn set_pane_appearance(&mut self, prefs: pane_appearance::Preferences, cx: &mut Context<Self>) {
        if self.pane_appearance == prefs {
            return;
        }
        self.tabs
            .set_compact(prefs.style == pane_appearance::Style::Compact);
        self.hovered_pane_header = None;
        if self.pane_appearance.style != prefs.style
            && let Some((_, editor)) = &self.background_editor
        {
            editor.update(cx, |_, cx| cx.notify());
        }
        self.pane_appearance = prefs;
        self.pane_highlight = Default::default();
        self.update_game_placement();
        cx.notify();
    }

    fn vertical_tab_bar(&self) -> bool {
        self.toolbar.layout.is_vertical()
    }

    fn focus_tab_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.game_only = None;
        if let Tab::Game(key) = self.tabs.selected()
            && let Some(session) = self.sessions.iter_mut().find(|session| &session.key == key)
        {
            session.hide_launcher_pending = false;
        }
        self.publish_launcher_focus();
        #[cfg(not(windows))]
        platform::focus_tabs();
        self.toolbar_keyboard_reveal = true;
        window.focus(&self.tab_bar_focus, cx);
        self.scroll_to_selected_tab();
        cx.notify();
    }

    fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tabs.select(tab) {
            self.tab_selected(cx);
        }
    }

    fn tab_selected(&mut self, cx: &mut Context<Self>) {
        self.cancel_pane_resize();
        self.hovered_tab = None;
        if matches!(self.tabs.selected(), Tab::Library(_)) && !self.busy {
            self.load_library(cx);
        }
        if self.tab_drag.is_some() {
            self.publish_game_layout(false);
        } else {
            self.publish_selection();
        }
        cx.notify();
    }

    fn open_library_tab(&mut self, cx: &mut Context<Self>) {
        let tab = self.tabs.add_library();
        self.select_tab(tab, cx);
    }

    fn next_tab(&mut self, cx: &mut Context<Self>) {
        self.tabs.cycle(true);
        self.tab_selected(cx);
    }

    fn previous_tab(&mut self, cx: &mut Context<Self>) {
        self.tabs.cycle(false);
        self.tab_selected(cx);
    }

    fn detach_session(&mut self, pane: &Tab) {
        let Tab::Game(key) = pane else {
            return;
        };
        let Some(session) = self.sessions.iter_mut().find(|session| &session.key == key) else {
            return;
        };
        session.replaced_tab = None;
        if session.game.is_none() && !session.launch_stop_pending() {
            let id = session.backend_id.clone();
            if session.preparation.environment.is_some() {
                session.canceling_preparation = true;
            }
            self.cancel_sheep_launch(&id);
        }
    }

    fn cancel_sheep_launch(&self, launch_id: &str) {
        if let Some(backend) = self.sheep_backend() {
            let _ = backend.queue(Backend::launch_cancel, launch_id.to_owned());
        }
    }

    fn request_close_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.request_close(CloseTarget::Tab(id), window, cx);
    }

    fn close_members(&self, target: &CloseTarget) -> Vec<CloseMember> {
        if let CloseTarget::Tab(id) = target
            && !self.can_close_tab(*id)
        {
            return Vec::new();
        }
        target.members(
            &self.tabs,
            |pane| self.creating_in_pane(pane),
            |pane| self.pane_session(pane),
        )
    }

    fn request_close(&mut self, target: CloseTarget, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_pending {
            return;
        }
        let members = self.close_members(&target);
        if members.is_empty() {
            return;
        }
        if !members
            .iter()
            .any(|member| matches!(member.pane, Tab::Game(_)))
        {
            self.apply_close(target, &members, false, window, cx);
            return;
        }

        let (title, button) = match &target {
            CloseTarget::Tab(id) => {
                let Some(tab) = self.tabs.tab_by_id(*id) else {
                    return;
                };
                (
                    format!("Close tab “{}”?", self.display_tab_title(tab)),
                    "Close Tab",
                )
            }
            CloseTarget::Pane { selected, .. } => (
                format!("Close pane “{}”?", self.tab_title(selected)),
                "Close Pane",
            ),
            CloseTarget::Others { .. } => ("Close other panes?".into(), "Close Other Panes"),
        };
        let detail = if members
            .iter()
            .any(|member| member.launch_id.is_some() && member.pid.is_none())
        {
            "Pending launches will be cancelled. Running Minecraft sessions will continue in the background."
        } else {
            "Running Minecraft sessions will continue in the background."
        };
        #[cfg(windows)]
        let resume_game = self.games.focus_pid().is_some();
        #[cfg(not(windows))]
        let resume_game = self
            .selected_session()
            .and_then(|session| session.game.as_ref())
            .is_some_and(|game| game.id() == platform::frontmost_pid());
        self.close_pending = true;
        self.publish_launcher_focus();
        cx.activate(true);
        window.activate_window();
        let reply = window.prompt(
            PromptLevel::Warning,
            &title,
            Some(detail),
            &["Cancel", button],
            cx,
        );
        let home = self.home;
        cx.spawn(async move |_, cx| {
            let confirmed = reply.await == Ok(1);
            let _ = home.update(cx, |workspace, window, cx| {
                workspace.close_pending = false;
                if confirmed && workspace.close_members(&target) == members {
                    workspace.apply_close(target, &members, resume_game, window, cx);
                } else {
                    workspace.publish_selection_with_activation(resume_game);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn apply_close(
        &mut self,
        target: CloseTarget,
        members: &[CloseMember],
        resume_game: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for member in members {
            self.detach_session(&member.pane);
        }
        match target {
            CloseTarget::Tab(id) => {
                let changed = self
                    .tabs
                    .tab_by_id(id)
                    .cloned()
                    .is_some_and(|tab| self.tabs.remove_tab(&tab));
                if changed || resume_game {
                    self.publish_selection();
                }
                cx.notify();
            }
            CloseTarget::Pane { .. } => {
                self.apply_pane_action(PaneAction::Close, members, window, cx);
            }
            CloseTarget::Others { .. } => {
                self.apply_pane_action(PaneAction::CloseOthers, members, window, cx);
            }
        }
    }

    fn launch(&mut self, id: &str, viewport: Size<Pixels>, cx: &mut Context<Self>) {
        self.launch_target(id, None, None, viewport, cx);
    }

    fn launch_target(
        &mut self,
        id: &str,
        target: Option<QuickPlay>,
        source_pane: Option<u64>,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.launch_with_options(
            id,
            source_pane,
            viewport,
            LaunchOptions {
                target,
                ..Default::default()
            },
            cx,
        );
    }

    fn launch_with_options(
        &mut self,
        id: &str,
        source_pane: Option<u64>,
        viewport: Size<Pixels>,
        options: LaunchOptions<'_>,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        if self.sheep_backend().is_none() {
            self.report_error("The launcher is still starting.".into(), cx);
            return;
        }
        let Some(launcher) = self.launcher.clone() else {
            return;
        };
        let Some(instance) = self.instances.iter().find(|instance| instance.id == id) else {
            return;
        };
        let LaunchOptions {
            shortcut,
            account_choice,
            restart,
            ..
        } = options;
        if let Some(choice) = account_choice
            && (instance.uuid != choice.instance_uuid
                || instance.locked
                || self.session_for(id).is_some()
                || source_pane.is_some_and(|pane| self.tabs.tab_id(&Tab::Library(pane)).is_none()))
        {
            self.report_error(
                "The requested instance changed. Launch the instance again.".into(),
                cx,
            );
            return;
        }
        let key = instance.path.clone();
        let game_tab = Tab::Game(key.clone());
        if let Some(session) = self.sessions.iter_mut().find(|session| session.key == key) {
            if let Some(library) = self.tabs.open_game(game_tab, source_pane)
                && session.game.is_none()
            {
                session.replaced_tab = Some(library);
            }
            self.tab_selected(cx);
            return;
        }
        let demo = options.demo_name.is_some();
        if !demo && let Some(error) = self.sheep.account_error.clone() {
            self.report_error(error, cx);
            return;
        }
        let restart_preparation = restart.and_then(|restart| restart.preparation.as_ref());
        if restart_preparation.is_some_and(|launch| launch.profile.is_none()) {
            self.report_error(
                "The launch account preferences have changed. Launch the instance again.".into(),
                cx,
            );
            return;
        }
        let pinned = if demo {
            None
        } else {
            restart_preparation
                .and_then(|launch| launch.profile.as_deref())
                .or_else(|| shortcut.and_then(|shortcut| shortcut.profile.as_deref()))
                .or(instance.instance_account_id.as_deref())
        };
        if !demo && pinned.is_none() && account_choice.is_none() && self.active_account().is_none()
        {
            if self.dialog.is_none() && self.palette.is_none() {
                if !self
                    .profiles()
                    .iter()
                    .any(|profile| profile.launch_eligible)
                {
                    self.prompt_launch_recovery(
                        crate::backend::AccountRecovery::SignIn,
                        "No signed-in account is available to play Minecraft: Java Edition.".into(),
                        cx,
                    );
                    return;
                }
                let dialog = launch_account::LaunchAccountDialog::new(
                    instance,
                    options.target,
                    source_pane,
                    shortcut.cloned(),
                    options.offline_name,
                    options.allow_invalid_username,
                    cx,
                );
                self.show_dialog(Dialog::LaunchAccount(Box::new(dialog)), cx);
            } else if shortcut.is_some() {
                let message =
                    "Close the open dialog or command palette, then open the shortcut again.";
                if self.dialog.is_some() {
                    self.report_error(message.into(), cx);
                } else {
                    let home = self.home;
                    cx.defer(move |cx| {
                        if let Ok(reply) = home.update(cx, |_, window, cx| {
                            window.prompt(
                                PromptLevel::Warning,
                                "Shortcut needs an account",
                                Some(message),
                                &["OK"],
                                cx,
                            )
                        }) {
                            cx.spawn(async move |_| {
                                let _ = reply.await;
                            })
                            .detach();
                        }
                    });
                }
            }
            return;
        }
        #[cfg(not(windows))]
        let window_id = platform::overview_window_id();
        #[cfg(not(windows))]
        let Ok(selection) = &self.selection else {
            self.pending_errors
                .push_back("Couldn’t initialize the game tab controls.".into());
            cx.notify();
            return;
        };
        #[cfg(not(windows))]
        if window_id == 0 || !platform::track_overview_geometry(selection.path()) {
            self.pending_errors
                .push_back("Couldn’t track the launcher’s native window.".into());
            cx.notify();
            return;
        }

        let single_game = !instance.locked
            && self.sessions.is_empty()
            && self.tabs.iter().count() == 1
            && self.tabs.tab_members(self.tabs.selected()).len() == 1;
        #[cfg(windows)]
        let viewport = if single_game {
            self.games
                .fit_first_game(
                    instance
                        .window_size
                        .map(|size| self.preferred_viewport_size(size)),
                    instance.launch_maximized,
                )
                .unwrap_or(viewport)
        } else {
            viewport
        };
        #[cfg(not(windows))]
        let viewport = if single_game && let Some(preferred) = instance.window_size {
            platform::fit_overview_content(Some(self.preferred_viewport_size(preferred)))
                .unwrap_or(viewport)
        } else {
            viewport
        };
        let [mut width, height] = Self::pane_area(
            viewport,
            self.pane_insets,
            self.fullscreen_chrome.map_or(0., |(_, inset)| inset),
        );
        if self.game_sidebar_open && self.instance_sidebar_fits(width) {
            width -= Self::sidebar_extent(width);
        }
        let [width, height] = panes::layout_size([width, height], self.pane_appearance);
        let rect = self
            .tabs
            .layout(width, height)
            .rect(self.tabs.selected())
            .expect("the focused pane is visible");
        let [game_width, game_height] =
            panes::game_size(rect, [width, height], self.pane_appearance);
        let tab = TabTarget {
            #[cfg(not(windows))]
            fullscreen: single_game && instance.launch_maximized,
            #[cfg(not(windows))]
            window_id,
            #[cfg(not(windows))]
            top_inset: f64::from(TAB_BAR_HEIGHT),
            width: game_width.max(64.) as u32,
            height: game_height.max(64.) as u32,
            #[cfg(not(windows))]
            selection_path: selection.path().to_owned(),
        };
        let id = id.to_owned();
        let name = instance.name.clone();
        let console = ConsoleBehavior::load(&launcher, instance);
        let profile = if demo {
            None
        } else {
            pinned
                .or(account_choice.map(|choice| choice.profile_id.as_str()))
                .or_else(|| self.active_account().map(|account| account.id.as_str()))
                .map(str::to_owned)
        };
        let backend_id = self.sheep.next_launch();
        let replaced_tab = self
            .tabs
            .open_game(game_tab, source_pane)
            .or_else(|| restart.and_then(|restart| restart.replaced_tab.clone()));
        self.sessions.push(Session {
            restart: Restart::None,
            canceling_preparation: false,
            preparation: LaunchPreparation {
                environment: None,
                target: options.target.clone(),
                profile,
            },
            deferred_start_error: None,
            temporary_player_name: options.offline_name.is_some() || demo,
            uuid: instance.uuid.clone(),
            id: id.clone(),
            key: key.clone(),
            name,
            game: None,
            backend_id: backend_id.clone(),
            progress: None,
            replaced_tab,
            console,
            profiler_wait: None,
            hide_launcher_pending: false,
            exit: None,
        });
        self.tab_selected(cx);
        let editor_open = self
            .editors
            .get(&id)
            .and_then(Option::as_ref)
            .is_some_and(|editor| editor.read(cx).is_ok());
        launch::console::begin(&key, editor_open);
        if console.show_on_launch {
            let id = id.clone();
            cx.spawn(async move |workspace, cx| {
                _ = workspace.update(cx, |workspace, cx| {
                    if workspace.session_for(&id).is_some() {
                        workspace.show_launch_console(&id, cx);
                    }
                });
            })
            .detach();
        }

        self.start_sheep_game(&backend_id, &id, &key, &tab, options, cx);
    }

    fn finish_start(
        &mut self,
        key: &Path,
        result: Result<RunningGame, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.sessions.iter().position(|session| session.key == key) else {
            return;
        };
        let game_tab = Tab::Game(key.to_owned());
        let selected = self.tabs.selected() == &game_tab;
        match result {
            Ok(game) => {
                let session = &mut self.sessions[index];
                session.game = Some(game);
                session.progress = None;
                session.profiler_wait = None;
                session.replaced_tab = None;
                if self.sheep.refresh_after_launch {
                    self.discover_sheep(cx);
                }
            }
            Err(error) => {
                match self.sessions[index].restart {
                    Restart::Requesting => {
                        self.sessions[index].deferred_start_error = Some(error);
                        return;
                    }
                    Restart::Accepted {
                        viewport,
                        preparing,
                    } => {
                        if self.restart_blocked() && self.tabs.tab_id(&game_tab).is_some() {
                            self.sessions[index].deferred_start_error = Some(error);
                            return;
                        }
                        let session = self.sessions.remove(index);
                        self.relaunch(session.restart_launch(viewport, preparing), cx);
                        cx.notify();
                        return;
                    }
                    Restart::None => {}
                }
                let session = self.sessions.remove(index);
                self.recheck_launch_lock(&session.id, cx);
                launch::console::report(&session.key, &error);
                if self.tabs.tab_id(&game_tab) == self.tabs.tab_id(self.tabs.selected()) {
                    self.cancel_pane_resize();
                }
                self.tabs.finish_game(&game_tab, session.replaced_tab);
                if let Some(client) = &session.preparation.environment {
                    self.environment_exit(
                        client,
                        (!session.canceling_preparation).then_some(error),
                    );
                } else if session.console.show_on_error {
                    self.open_instance_console(&session.id, cx);
                }
            }
        }
        #[cfg(windows)]
        let pending = false;
        #[cfg(not(windows))]
        let pending = self
            .selection
            .as_ref()
            .is_ok_and(|selection| selection.pending_game_focus())
            && platform::frontmost_pid() == std::process::id();
        self.publish_selection_with_activation(selected || pending);
        cx.notify();
    }

    fn apply_shortcuts(&mut self, cx: &mut Context<Self>) {
        let bindings = &self.settings.keybindings;
        if let Err(error) = crate::configure_shortcuts(bindings, cx) {
            self.pending_errors.push_back(error);
        }
        #[cfg(not(windows))]
        if let Ok(selection) = &self.selection
            && let Err(error) = selection.publish_keybindings(&bindings.native_config())
        {
            self.pending_errors
                .push_back(format!("Couldn’t update game shortcuts: {error}"));
        }
    }

    fn load_library(&mut self, cx: &mut Context<Self>) {
        self.discover_sheep(cx);
    }

    fn session_for(&self, id: &str) -> Option<&Session> {
        self.sessions
            .iter()
            .find(|session| session.id == id && session.preparation.environment.is_none())
    }

    fn show_dialog(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.dialog = Some(dialog);
        self.sheep.archive_cancelled = false;
        if self.game_overlay_open() {
            self.publish_launcher_focus();
        }
        self.focus_dialog = true;
        self.dialog_error = None;
        cx.notify();
    }

    fn close_dialog(&mut self, cx: &mut Context<Self>) {
        if matches!(self.dialog, Some(Dialog::Add { .. })) && self.creation_window.is_none() {
            if self.busy && self.archive_can_cancel_extraction() {
                self.cancel_archive_extraction(cx);
                return;
            }
            self.cancel_archive_download();
        }
        if !self.busy {
            let was_overlay = self.game_overlay_open();
            let finished_palette = self.has_palette_form();
            if finished_palette {
                self.palette = None;
            }
            if matches!(self.dialog, Some(Dialog::MemoryPressure(_))) {
                self.answer_memory_prompt(sheep_engine::LaunchChoice::Cancel, cx);
            }
            if let Some(Dialog::DownloadFailure(failure)) = &self.dialog
                && let Some(prompt) = &failure.prompt
            {
                self.cancel_launch(prompt.launch_id.clone(), cx);
            }
            self.dialog = None;
            if finished_palette {
                self.publish_selection();
            } else if was_overlay {
                #[cfg(windows)]
                self.publish_game_layout(true);
                #[cfg(not(windows))]
                self.publish_launcher_focus();
            }
            self.focus_dialog = true;
            self.dialog_error = None;
            cx.notify();
        }
    }

    fn open_add(&mut self, cx: &mut Context<Self>) {
        self.open_add_to_group(None, cx);
    }

    fn open_add_in_group(&mut self, name: &str, cx: &mut Context<Self>) {
        self.open_add_to_group(Some(name.to_owned()), cx);
    }

    fn open_add_to_group(&mut self, group: Option<String>, cx: &mut Context<Self>) {
        if self.activate_creation_window(cx)
            || self.sheep.creating.is_some()
            || self.busy
            || self.dialog.is_some()
            || self.sheep_backend().is_none()
        {
            return;
        }
        let dialog = Self::creation_form(group, cx);
        self.present_creation_window(dialog, cx);
        self.load_creation_options(cx);
    }

    fn open_palette_add(&mut self, cx: &mut Context<Self>) {
        if self.busy
            || self.sheep.creating.is_some()
            || self.sheep_backend().is_none()
            || self.creation_window.is_some()
        {
            return;
        }
        let dialog = Self::creation_form(None, cx);
        self.show_dialog(dialog, cx);
        self.load_creation_options(cx);
    }

    fn creation_form(group: Option<String>, cx: &mut Context<Self>) -> Dialog {
        let name = cx.new(|cx| {
            TextInput::new("", "Instance name", cx)
                .accessible_label("Instance name")
                .accessible_id("creation-instance-name")
        });
        let creation = Box::new(creation::Creation::new(cx));
        Dialog::Add {
            creation,
            name,
            from_group: group.is_some(),
            group,
            versions: Vec::new(),
            version: None,
            loading: false,
        }
    }

    fn load_creation_options(&mut self, cx: &mut Context<Self>) {
        self.load_instance_versions(false, cx);
        self.load_creation_template(cx);
        self.load_creation_roots(cx);
    }

    fn load_instance_versions(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let Some(backend) = self.sheep_backend().cloned() else {
            self.creation_error("The launcher is still starting.".into(), cx);
            return;
        };
        if self.busy {
            return;
        }
        let Some(Dialog::Add {
            name,
            loading,
            creation,
            ..
        }) = self.creation_dialog_mut()
        else {
            return;
        };
        if *loading {
            return;
        }
        let name = name.clone();
        *loading = true;
        creation.catalog_refresh = None;
        if let Some(draft) = &mut self.creation_window {
            draft
                .dismissed
                .retain(|notice| notice.id != creation::CATALOG_FEEDBACK_ID);
        }
        self.clear_creation_error();
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = backend.versions(refresh).await;
            _ = workspace.update(cx, |this, cx| {
                let Some(Dialog::Add {
                    versions,
                    version,
                    loading,
                    name: current_name,
                    creation,
                    ..
                }) = this.creation_dialog_mut()
                else {
                    return;
                };
                if !*loading || *current_name != name {
                    return;
                }
                *loading = false;
                match result {
                    Ok(available) => {
                        creation.correct_version(&available.versions, version);
                        creation.loaders = available.loaders;
                        *versions = available.versions;
                        if refresh {
                            creation.catalog_refresh = Some(Ok(()));
                        }
                    }
                    Err(_) if creation.source == "import" => {}
                    Err(error) if refresh => creation.catalog_refresh = Some(Err(error)),
                    Err(error) => this.creation_error(error, cx),
                }
                this.update_creation_name(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn open_edit(&mut self, instance: Instance, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let minimum = cx.new(|cx| {
            TextInput::new(instance.min_mib.unwrap_or(512).to_string(), "", cx)
                .accessible_id(QUICK_MEMORY_MIN.0)
                .accessible_label(QUICK_MEMORY_MIN.1)
        });
        let maximum = cx.new(|cx| {
            TextInput::new(instance.max_mib.unwrap_or(4096).to_string(), "", cx)
                .accessible_id(QUICK_MEMORY_MAX.0)
                .accessible_label(QUICK_MEMORY_MAX.1)
        });
        self.show_dialog(
            Dialog::Edit {
                override_memory: instance.max_mib.is_some(),
                instance: Box::new(instance),
                minimum,
                maximum,
            },
            cx,
        );
    }

    fn open_instance_delete(&mut self, instance: Instance, cx: &mut Context<Self>) {
        if self.session_for(&instance.id).is_some() {
            return;
        }
        self.show_dialog(
            Dialog::Remove {
                instance: Box::new(instance),
                permanent_token: None,
            },
            cx,
        );
    }

    fn open_create_group(&mut self, cx: &mut Context<Self>) {
        let name = cx.new(|cx| {
            TextInput::new("", "Group name", cx)
                .accessible_id("new-group-name")
                .accessible_label("Group name")
        });
        cx.observe(&name, |_, _, cx| cx.notify()).detach();
        self.show_dialog(Dialog::CreateGroup { name }, cx);
    }

    fn open_rename_group(&mut self, name: &str, cx: &mut Context<Self>) {
        if name.is_empty() || !self.groups.contains_key(name) {
            return;
        }
        let old_name = name.to_owned();
        let name = cx.new(|cx| {
            TextInput::new(name, "Group name", cx)
                .accessible_id("rename-group-name")
                .accessible_label("Group name")
        });
        cx.observe(&name, |_, _, cx| cx.notify()).detach();
        self.show_dialog(Dialog::RenameGroup { old_name, name }, cx);
    }

    fn open_remove_group(&mut self, name: &str, cx: &mut Context<Self>) {
        self.show_dialog(
            Dialog::RemoveGroup {
                name: name.to_owned(),
            },
            cx,
        );
    }

    fn submit_dialog(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        match &self.dialog {
            Some(Dialog::RenameTab { tab, name }) => {
                let title = name.read(cx).value().trim();
                self.tabs
                    .set_title(*tab, (!title.is_empty()).then(|| title.to_owned()));
                self.close_dialog(cx);
            }
            Some(Dialog::Add { .. }) => self.submit_creation(cx),
            Some(Dialog::Edit {
                instance,
                minimum,
                maximum,
                override_memory,
            }) => {
                let memory = if *override_memory {
                    match (
                        minimum.read(cx).value().trim().parse::<u32>(),
                        maximum.read(cx).value().trim().parse::<u32>(),
                    ) {
                        (Ok(minimum), Ok(maximum)) => Some(sheep_engine::MemoryLimits {
                            minimum_mib: Some(minimum),
                            maximum_mib: maximum,
                        }),
                        _ => {
                            self.report_error("Enter memory limits in whole megabytes.".into(), cx);
                            return;
                        }
                    }
                } else {
                    None
                };
                self.edit_library(
                    Some((**instance).clone()),
                    Backend::instances_memory,
                    memory,
                    |workspace, (), cx| workspace.close_dialog(cx),
                    cx,
                );
            }
            Some(Dialog::Copy(_)) => self.submit_copy(cx),
            Some(Dialog::Export(_)) => self.submit_export(cx),
            Some(Dialog::Shortcut(_)) => self.submit_shortcut(cx),
            Some(Dialog::ResourceTarget(_)) => self.submit_resource_target(cx),
            Some(Dialog::OfflineLaunch { .. } | Dialog::DemoLaunch { .. }) => {
                self.submit_named_launch(cx)
            }
            Some(Dialog::LaunchRecovery { recovery, .. }) => {
                let recovery = recovery.clone();
                self.close_dialog(cx);
                self.open_accounts_for_login(Some(recovery), cx);
            }
            Some(Dialog::LaunchAccount(_)) => self.submit_launch_account(cx),
            Some(Dialog::CreateGroup { name }) => {
                if name.read(cx).value().trim().is_empty() {
                    return;
                }
                self.edit_group(GroupChange::Create(name.read(cx).value().to_owned()), cx);
            }
            Some(Dialog::RenameEnvironment { target, name }) => {
                let name = name.read(cx).value().trim().to_owned();
                match target
                    .rename(name)
                    .and_then(|()| self.refresh_environment_cards(cx))
                {
                    Ok(()) => self.close_dialog(cx),
                    Err(error) => self.report_error(error, cx),
                }
            }
            Some(Dialog::DeleteEnvironment { target }) => {
                match target
                    .delete()
                    .and_then(|()| self.refresh_environment_cards(cx))
                {
                    Ok(()) => self.close_dialog(cx),
                    Err(error) => self.report_error(error, cx),
                }
            }
            Some(Dialog::RenameGroup { old_name, name }) => {
                let replacement = name.read(cx).value().trim();
                if replacement.is_empty() {
                    return;
                }
                if replacement == old_name {
                    self.close_dialog(cx);
                    return;
                }
                self.edit_group(
                    GroupChange::Rename {
                        from: old_name.clone(),
                        to: replacement.to_owned(),
                    },
                    cx,
                );
            }
            Some(Dialog::RemoveGroup { name }) => {
                self.edit_group(GroupChange::Remove(name.clone()), cx);
            }
            Some(Dialog::StopGame {
                launch_id, restart, ..
            }) => {
                let (launch_id, restart) = (launch_id.clone(), *restart);
                self.close_dialog(cx);
                if let Some(viewport) = restart {
                    self.restart_game(launch_id, viewport, cx);
                } else if self.sessions.iter().any(|session| {
                    session.backend_id == launch_id
                        && session.game.is_some()
                        && matches!(session.restart, Restart::None)
                }) {
                    self.cancel_sheep_launch(&launch_id);
                }
            }
            Some(Dialog::Remove {
                instance,
                permanent_token,
            }) => {
                if self.sessions.iter().any(|s| s.id == instance.id) {
                    self.report_error("Stop the instance before removing it.".into(), cx);
                    return;
                }
                self.edit_library(
                    Some((**instance).clone()),
                    Backend::instances_remove,
                    *permanent_token,
                    |workspace, outcome, cx| match outcome {
                        sheep_engine::Removal::Confirm(token) => {
                            if let Some(Dialog::Remove {
                                permanent_token, ..
                            }) = &mut workspace.dialog
                            {
                                *permanent_token = Some(token);
                            }
                        }
                        sheep_engine::Removal::Removed { warning } => {
                            workspace.close_dialog(cx);
                            if let Some(warning) = warning {
                                workspace.report_error(warning.into(), cx);
                            }
                        }
                    },
                    cx,
                );
            }
            Some(Dialog::LauncherError { retry, .. }) => {
                let retry = *retry;
                self.close_dialog(cx);
                if retry {
                    self.open_library(cx);
                }
            }
            Some(Dialog::Icon(_)) => self.finish_instance_icons(cx),
            Some(Dialog::MemoryPressure(_)) => {
                self.answer_memory_prompt(sheep_engine::LaunchChoice::Continue, cx);
                self.close_dialog(cx);
            }
            Some(Dialog::DownloadFailure(_)) => self.retry_download(cx),
            Some(Dialog::Profiler(_)) => self.submit_profiler(cx),
            None => {}
        }
    }

    fn show_pending_error(&mut self, cx: &mut Context<Self>) {
        if self.busy
            || self.game_overlay_open()
            || self.creation_window.is_some()
            || self.library_menu.is_some()
        {
            return;
        }
        let message = self.pending_errors.pop_front().or_else(|| {
            if self.pending_pack_drops.is_empty() && !self.pack_drop_errors.is_empty() {
                Some(std::mem::take(&mut self.pack_drop_errors).join("\n"))
            } else {
                None
            }
        });
        if let Some(message) = message {
            self.show_dialog(
                Dialog::LauncherError {
                    message,
                    retry: self.sheep_backend().is_none(),
                    focus: cx.focus_handle(),
                },
                cx,
            );
        }
    }

    fn report_error(&mut self, error: String, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.dialog_error = Some(error);
        } else {
            self.pending_errors.push_back(error);
        }
        cx.notify();
    }

    fn change_tab_keybinding(
        &mut self,
        command: TabCommand,
        stroke: Option<&Keystroke>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut bindings = self.settings.keybindings.clone();
        bindings.set(command, stroke.map(TabBinding::from_keystroke).transpose()?)?;
        self.save_tab_keybindings(bindings, cx)
    }

    fn record_tab_keybinding(
        &mut self,
        command: TabCommand,
        index: usize,
        stroke: &Keystroke,
        insert: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if command == TabCommand::FocusTabBar {
            return self.change_tab_keybinding(command, Some(stroke), cx);
        }
        let mut bindings = self.settings.keybindings.clone();
        bindings.update_at(command, index, TabBinding::from_keystroke(stroke)?, insert)?;
        self.save_tab_keybindings(bindings, cx)
    }

    fn reset_tab_keybinding(
        &mut self,
        command: TabCommand,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut bindings = self.settings.keybindings.clone();
        bindings.reset(command)?;
        self.save_tab_keybindings(bindings, cx)
    }

    fn save_tab_keybindings(
        &mut self,
        bindings: TabKeybindings,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let launcher = self
            .workspace_store()
            .ok_or("Launcher settings are unavailable.")?;
        let focus_changed = self.settings.keybindings.binding(TabCommand::FocusTabBar)
            != bindings.binding(TabCommand::FocusTabBar);
        if focus_changed {
            crate::configure_focus_shortcut(&bindings)?;
        }
        if let Err(error) = launcher.save_keybindings(&bindings) {
            if focus_changed
                && let Err(restore_error) =
                    crate::configure_focus_shortcut(&self.settings.keybindings)
            {
                #[cfg(not(windows))]
                platform::register_tabs_hotkey(None);
                return Err(format!("Couldn’t save shortcuts: {error}. {restore_error}"));
            }
            return Err(format!("Couldn’t save shortcuts: {error}"));
        }
        crate::configure_launcher_shortcuts(&bindings, cx);
        self.settings.keybindings = bindings;
        #[cfg(not(windows))]
        if let Ok(selection) = &self.selection {
            selection
                .publish_keybindings(&self.settings.keybindings.native_config())
                .map_err(|error| {
                    format!("Saved shortcuts, but couldn’t update the running games: {error}")
                })?;
        }
        Ok(())
    }

    fn open_instance_folder(&mut self, id: &str, part: Option<&str>, cx: &mut Context<Self>) {
        let path = self
            .instances
            .iter()
            .find(|instance| instance.id == id)
            .map(|instance| match part {
                None => instance.path.clone(),
                Some(part) => instance.game_root.join(part),
            })
            .filter(|path| path.is_absolute())
            .ok_or("This instance folder is unavailable.");
        match path {
            Ok(path) => self.open_folder(&path, cx),
            Err(error) => self.report_error(error.to_string(), cx),
        }
    }

    fn open_folder(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !path.is_dir() {
            self.report_error(
                format!("This folder doesn’t exist yet: {}", path.display()),
                cx,
            );
            return;
        }
        let path = path.to_owned();
        let task = cx
            .background_executor()
            .spawn(async move { open_folder_in_finder(&path) });
        cx.spawn(async move |workspace, cx| {
            if let Err(error) = task.await {
                _ = workspace.update(cx, |this, cx| this.report_error(error, cx));
            }
        })
        .detach();
    }
}

fn open_folder_in_finder(path: &Path) -> Result<(), String> {
    platform::open_folder(path)
        .map_err(|error| format!("Couldn’t open {}: {error}", path.display()))
}

impl crate::backend::Account {
    fn display_name(&self) -> String {
        if self.offline {
            format!("{} ({})", self.name, preferences::translate("Offline"))
        } else {
            self.name.clone()
        }
    }
}

#[cfg(test)]
mod pane_command_tests {
    use super::*;
    use tabs::Direction;

    fn session(launch_id: &str, pid: u32) -> Session {
        Session {
            restart: Restart::None,
            canceling_preparation: false,
            preparation: LaunchPreparation {
                environment: None,
                profile: None,
                target: None,
            },
            deferred_start_error: None,
            temporary_player_name: false,
            uuid: String::new(),
            id: String::new(),
            key: launch_id.into(),
            name: String::new(),
            game: Some(RunningGame {
                pid,
                identity: None,
                _shortcut_task: None,
            }),
            backend_id: launch_id.into(),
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
        }
    }

    #[test]
    fn game_shortcuts_require_the_original_visible_launch() {
        let mut tabs = Tabs::new();
        let mut games = [session("first", 10), session("second", 20)];
        let first = Tab::Game(games[0].key.clone());
        let second = Tab::Game(games[1].key.clone());
        let origin = GameShortcutOrigin {
            pid: 10,
            launch_id: "first".into(),
        };
        let accepts = |tabs: &Tabs, sessions: &[Session], frontmost: u32| {
            origin.is_current(sessions, frontmost, |pid| {
                pid == 10 && tabs.layout(800., 600.).rect(&first).is_some()
            })
        };
        tabs.open_game(first.clone(), None);
        assert!(accepts(&tabs, &games, 10));
        tabs.open_game(second.clone(), None);
        assert!(!accepts(&tabs, &games, 10));
        tabs.select(first.clone());
        tabs.split(Direction::Right);
        tabs.open_game(second, None);
        assert!(accepts(&tabs, &games, 10));
        assert!(!accepts(&tabs, &games, 20));
        assert!(!origin.is_current(&games, 10, |_| false));
        tabs.toggle_zoom();
        assert!(!accepts(&tabs, &games, 10));
        tabs.toggle_zoom();
        games[0].restart = Restart::Requesting;
        assert!(!accepts(&tabs, &games, 10));
        games[0].restart = Restart::None;
        games[0].backend_id = "replacement".into();
        assert!(!accepts(&tabs, &games, 10));
        assert!(!accepts(&tabs, &games[1..], 10));
    }

    #[test]
    fn close_confirmation_tracks_launch_and_pane_identity() {
        let mut tabs = Tabs::new();
        let mut game = session("first", 10);
        let pane = Tab::Game(game.key.clone());
        tabs.open_game(pane.clone(), None);
        let tab_id = tabs.tab_id(&pane).unwrap();
        let close = CloseTarget::Pane {
            tab_id,
            selected: pane.clone(),
        };
        let tab = CloseTarget::Tab(tab_id);
        let members = |target: &CloseTarget, tabs: &Tabs, game: &Session| {
            target.members(tabs, |_| false, |leaf| (leaf == &pane).then_some(game))
        };
        let running = members(&close, &tabs, &game);
        assert_eq!(running.len(), 1);
        assert_eq!(running, members(&tab, &tabs, &game));
        game.game = None;
        assert_ne!(running, members(&close, &tabs, &game));
        game.game = Some(RunningGame {
            pid: 10,
            identity: None,
            _shortcut_task: None,
        });
        game.backend_id = "replacement".into();
        assert_ne!(running, members(&tab, &tabs, &game));
        let selected = tabs.split(Direction::Right);
        assert!(members(&close, &tabs, &game).is_empty());
        let others = CloseTarget::Others {
            tab_id,
            selected: selected.clone(),
        };
        let siblings = members(&others, &tabs, &game);
        assert_eq!(siblings.len(), 1);
        assert_eq!(siblings[0].pane, pane);
        let protected = tabs.split(Direction::Down);
        tabs.select(selected);
        assert_ne!(siblings, members(&others, &tabs, &game));
        assert_eq!(
            siblings,
            others.members(
                &tabs,
                |leaf| leaf == &protected,
                |leaf| (leaf == &pane).then_some(&game)
            )
        );
        tabs.select(pane.clone());
        assert!(members(&others, &tabs, &game).is_empty());
    }
}

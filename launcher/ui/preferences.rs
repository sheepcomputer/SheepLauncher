mod global;
mod launcher;
pub(super) use launcher::{ColorThemeCache, appearance, apply_theme, schemes};
mod notifications;
mod runtime;
mod services;
pub(in crate::workspace) mod shell;
mod shortcuts;
mod toolbar_menu;
pub(super) use toolbar_menu::ToolbarMenu;

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use gpui::{
    AnyElement, Context, Div, Entity, FocusHandle, Render, Role, ScrollHandle, SharedString,
    WeakEntity, Window, WindowBackgroundAppearance, div, prelude::*, px,
};

use super::{
    Workspace,
    account_window::hint_below,
    command_variables, editor,
    environment_window::{EditorTarget, EnvironmentWindow},
    input::TextInput,
    notification::{self, Notification},
    pane_animation, pane_appearance, tab_icons,
    theme::{self, color},
    toolbar,
};
use crate::{CloseAuxiliaryWindow, client::WorkspaceStore, platform};

use launcher::general;
pub(super) use launcher::translate;

pub(super) fn apply_appearance(launcher: &WorkspaceStore, cx: &mut gpui::App) {
    launcher::apply_appearance(launcher, cx)
}

gpui::actions!(launcher, [OpenLauncherSettings]);

struct PageSpec {
    label: &'static str,
    icon: &'static str,
    sections: &'static [Group],
}
struct Group {
    label: &'static str,
    fields: &'static [Field],
}

#[derive(Clone, Copy)]
enum Field {
    Toggle(&'static str, &'static str, bool),
    Text(&'static str, &'static str, &'static str),
    Secret(&'static str, &'static str, &'static str),
    Folder(&'static str, &'static str, &'static str),
    Number(&'static str, &'static str, &'static str),
    Choice(
        &'static str,
        &'static str,
        &'static str,
        &'static [(&'static str, &'static str)],
    ),
    Action(&'static str, &'static str),
    Custom(&'static str),
    Subpage(&'static PageSpec),
    SectionNotice(&'static str, &'static str),
    Appearance,
    ToolbarLayout,
    PaneAnimation,
    PaneStyle,
    AppearanceSlider(theme::glass::Control),
    #[cfg_attr(windows, allow(dead_code))]
    DockIcon,
    ThemeGallery(bool),
    ThemeTools,
    IconThemes,
    NotificationPosition,
}

impl Field {
    fn initial(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Toggle(key, _, value) => Some((key, if value { "true" } else { "false" })),
            Self::Text(key, _, value)
            | Self::Secret(key, _, value)
            | Self::Folder(key, _, value)
            | Self::Number(key, _, value)
            | Self::Choice(key, _, value, _) => Some((key, value)),
            Self::IconThemes => Some(("IconTheme", "workspace")),
            Self::NotificationPosition => Some((notifications::POSITION_KEY, "bottom-right")),
            Self::AppearanceSlider(_) => None,
            Self::ToolbarLayout => Some((toolbar::LAYOUT_KEY, "above")),
            Self::PaneAnimation => Some((pane_animation::KEY, "natural")),
            Self::PaneStyle => Some((pane_appearance::STYLE, "comfortable")),
            Self::DockIcon => Some(("DockIcon", platform::dock_icon::SYSTEM)),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Toggle(_, label, _)
            | Self::Text(_, label, _)
            | Self::Secret(_, label, _)
            | Self::Folder(_, label, _)
            | Self::Number(_, label, _)
            | Self::Choice(_, label, _, _)
            | Self::Action(_, label)
            | Self::SectionNotice(_, label)
            | Self::Custom(label) => label,
            Self::Subpage(page) => page.label,
            Self::Appearance => "Color scheme, interface style, glass, theme tint",
            Self::ToolbarLayout => "Toolbar layout",
            Self::PaneAnimation => "Animation style",
            Self::PaneStyle => "Pane style",
            Self::AppearanceSlider(control) => control.label,
            Self::DockIcon => "Dock icon",
            Self::IconThemes => "Icons, icon themes",
            Self::NotificationPosition => "Notification position, popup placement",
            Self::ThemeTools => "Import, edit and manage themes",
            Self::ThemeGallery(_) => "Color theme",
        }
    }
}

static LAUNCHER_LOGS_PAGE: PageSpec = PageSpec {
    label: "Launcher Logs",
    icon: "logs",
    sections: &[],
};

static ENVIRONMENTS_PAGE: PageSpec = PageSpec {
    label: "Environments",
    icon: "workflow",
    sections: &[],
};

pub(super) const JVM_ARGS_PLACEHOLDER: &str = "Enter JVM arguments separated by spaces";

const PAGE_GROUPS: &[&[&PageSpec]] = &[
    &[
        &launcher::LAUNCHER_PAGE,
        &ENVIRONMENTS_PAGE,
        &runtime::MINECRAFT_PAGE,
        &runtime::JAVA_PAGE,
    ],
    &[
        &launcher::APPEARANCE_SETTINGS,
        &launcher::INTERFACE_SETTINGS,
        &launcher::ICON_THEME_SETTINGS,
        &launcher::LANGUAGE_SETTINGS,
    ],
    &[
        &shortcuts::SHORTCUTS_PAGE,
        &notifications::PAGE,
        &services::SERVICES_PAGE,
        &services::TOOLS_PAGE,
        &services::PROXY_PAGE,
        &LAUNCHER_LOGS_PAGE,
    ],
];

fn pages() -> impl Iterator<Item = &'static PageSpec> {
    PAGE_GROUPS
        .iter()
        .flat_map(|group| group.iter().copied())
        .chain(std::iter::once(&launcher::CUSTOMIZE_PANES))
}

pub(super) struct Preferences {
    sheep: Option<Arc<crate::backend::Backend>>,
    java_runtimes: Option<crate::backend::JavaRuntimes>,
    java_busy: bool,
    clearing_metadata: bool,
    java_downloader: bool,
    system_memory_mib: u64,
    runtime: runtime::RuntimePreferences,
    world_tools: services::WorldTools,
    profiler_checks: BTreeMap<&'static str, services::ProfilerCheck>,
    global: global::GlobalState,
    owner: WeakEntity<Workspace>,
    launcher_logs: Option<Entity<editor::Editor>>,
    environments: Option<Entity<EnvironmentWindow>>,
    launcher: WorkspaceStore,
    page: &'static PageSpec,
    back: Vec<&'static PageSpec>,
    forward: Vec<&'static PageSpec>,
    focus: FocusHandle,
    popup_menu: Option<super::view::context_menu::Popup<Self>>,
    search: Entity<TextInput>,
    scroll: editor::SectionScroll,
    navigation: ScrollHandle,
    initial: Edits,
    values: Edits,
    inputs: BTreeMap<&'static str, Entity<TextInput>>,
    pending_save: Option<gpui::Task<()>>,
    save_error: Option<String>,
    operation_error: Option<String>,
    dismissed_status: Vec<Notification>,
    dismissals: notification::Dismissals,
    background: Option<WindowBackgroundAppearance>,
    color_themes: launcher::ColorThemeCache,
    icon_gallery: launcher::IconGallery,
    dock_icon_scroll: ScrollHandle,
    appearance_slider_drag: Option<&'static str>,
    appearance_slides: HashMap<&'static str, launcher::appearance::SelectionSlide>,
    icon_menu_trigger: FocusHandle,
    icon_menu_rows: [FocusHandle; 7],
    open_choice: Option<&'static str>,
    highlighted_choice: Option<usize>,
    console_fonts: Arc<[(SharedString, SharedString)]>,
    font_choice_scroll: ScrollHandle,
    shortcut_recording: Option<shortcuts::ShortcutRecording>,
    instance_folder_add: Option<general::InstanceFolderAdd>,
    closing_shortcut_rows: Vec<shortcuts::ShortcutRecording>,
    _shortcut_interceptor: gpui::Subscription,
}

impl Workspace {
    pub(super) fn open_preferences(&mut self, cx: &mut Context<Self>) {
        self.open_preferences_at(None, cx);
    }

    pub(super) fn open_preferences_at(
        &mut self,
        tab: Option<editor::settings::Tab>,
        cx: &mut Context<Self>,
    ) {
        let target = tab.map(|tab| match tab {
            editor::settings::Tab::Minecraft => &runtime::MINECRAFT_PAGE,
            editor::settings::Tab::Java => &runtime::JAVA_PAGE,
        });
        self.open_preferences_page(target, cx);
    }

    fn open_preferences_page(&mut self, target: Option<&'static PageSpec>, cx: &mut Context<Self>) {
        self.open_settings(target, None, cx);
    }

    pub(super) fn open_environment_settings(
        &mut self,
        target: EditorTarget,
        cx: &mut Context<Self>,
    ) {
        self.open_settings(Some(&ENVIRONMENTS_PAGE), Some(target), cx);
    }

    fn track_environment_editor(
        &mut self,
        previous: gpui::WindowHandle<Preferences>,
        editor: Entity<EnvironmentWindow>,
        cx: &mut Context<Self>,
    ) {
        self.environment_preferences = Some(previous);
        cx.observe(&editor, move |workspace, editor, cx| {
            if editor.read(cx).editing() || workspace.environment_preferences != Some(previous) {
                return;
            }
            if workspace
                .preferences
                .is_none_or(|settings| settings.read(cx).is_err())
            {
                workspace.environment_preferences = None;
                workspace.preferences = Some(previous);
                return;
            }
            let owner = cx.weak_entity();
            cx.defer(move |cx| {
                let closed = previous.update(cx, |prefs, window, cx| {
                    if !prefs.try_close(window, cx) {
                        return false;
                    }
                    window.remove_window();
                    true
                });
                let _ = owner.update(cx, |workspace, cx| {
                    if workspace.environment_preferences == Some(previous)
                        && !matches!(closed, Ok(false))
                    {
                        workspace.environment_preferences = None;
                        if matches!(closed, Ok(true)) {
                            workspace.open_preferences_page(Some(&ENVIRONMENTS_PAGE), cx);
                        }
                    }
                });
            });
        })
        .detach();
    }

    fn focus_environment_editor(&self, cx: &mut Context<Self>) -> bool {
        let Some(handle) = self
            .environment_preferences
            .filter(|handle| handle.read(cx).is_ok())
        else {
            return false;
        };
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                cx.activate(true);
                window.activate_window();
            });
        });
        true
    }

    fn open_settings(
        &mut self,
        target: Option<&'static PageSpec>,
        environment: Option<EditorTarget>,
        cx: &mut Context<Self>,
    ) {
        if self.onboarding.is_some() || self.opening_preferences {
            return;
        }
        let current = environment
            .as_ref()
            .and(self.environment_preferences)
            .filter(|handle| handle.read(cx).is_ok())
            .or(self.preferences)
            .filter(|handle| handle.read(cx).is_ok());
        let draft = current.and_then(|handle| {
            let editor = handle.read(cx).ok()?.environments.as_ref()?;
            editor.read(cx).editing().then(|| (handle, editor.clone()))
        });
        if let Some(handle) = current
            && (environment.is_some() || draft.is_none())
        {
            cx.defer(move |cx| {
                let _ = handle.update(cx, |prefs, window, cx| {
                    if let Some(page) = target {
                        window.focus(&prefs.focus, cx);
                        prefs
                            .search
                            .update(cx, |input, cx| input.set_value(String::new(), cx));
                        prefs.select(page, None, cx);
                        if let Some(index) = pages().position(|p| p.label == page.label) {
                            prefs.navigation.scroll_to_item(index);
                        }
                    }
                    cx.activate(true);
                    window.activate_window();
                    if let Some(target) = environment {
                        prefs.show_environment(target, window, cx);
                    }
                });
            });
            return;
        }
        let Some(launcher) = self.workspace_store().cloned() else {
            self.report_error("Launcher settings could not be loaded.".into(), cx);
            return;
        };
        let sheep = self.sheep_backend().cloned();
        let config = match launcher.read_preferences() {
            Ok(config) => config,
            Err(error) => {
                self.report_error(error.to_string(), cx);
                return;
            }
        };
        let owner = cx.weak_entity();
        self.opening_preferences = true;
        let options = shell::standard_settings_options("Launcher Settings", px(620.), px(420.), cx);
        #[rustfmt::skip]
        let pending = cx.open_window(
            options,
            move |window, app| {
                #[cfg(windows)]
                crate::platform::round_window(window);
                platform::configure_settings_window(window, platform::SettingsWindow::Launcher);
                app.new(|cx| {
                    if let Some(workspace) = owner.upgrade() {
                        cx.observe(&workspace, |prefs: &mut Preferences, workspace, cx| {
                            if prefs.page.label == shortcuts::SHORTCUTS_PAGE.label {
                                cx.notify();
                            }
                            let next = workspace.read(cx).sheep_backend();
                            match (&prefs.sheep, next) {
                                (None, None) => return,
                                (Some(old), Some(new)) if Arc::ptr_eq(old, new) => return,
                                _ => {}
                            }
                            prefs.sheep = next.cloned();
                            prefs.runtime.reset_backend();
                            prefs.profiler_checks.clear();
                            prefs.java_runtimes = None;
                            prefs.load_global_settings(cx);
                            if prefs.java_busy {
                                prefs.operation_error = None;
                                prefs.java_busy = false;
                            }
                            if prefs.page.label == runtime::JAVA_PAGE.label {
                                prefs.load_sheep_java(cx);
                            }
                            cx.notify();
                        })
                        .detach();
                    }
                    let mut values =
                        launcher::theme_preferences(&config, &launcher.data.join("themes"));
                    for field in pages().flat_map(|p| p.sections).flat_map(|g| g.fields) {
                        let Some((key, default)) = field.initial() else {
                            continue;
                        };
                        let value = crate::client::setting(&config, key)
                            .unwrap_or_else(|| default.to_owned());
                        values.insert(key, value);
                    }
                    values.insert(
                        general::EXTRA_INSTANCE_DIRS,
                        crate::client::setting(&config, general::EXTRA_INSTANCE_DIRS)
                            .unwrap_or_else(|| "[]".into()),
                    );
                    launcher::normalize_preferences(&mut values);
                    values.extend(pane_appearance::Preferences::from_config(&config).values());
                    let animation = pane_animation::Style::from_value(&values[pane_animation::KEY]);
                    values.insert(pane_animation::KEY, animation.value().into());
                    let tab_icons = tab_icons::Preferences::from_config(&config);
                    values.insert(tab_icons::COUNT.key, tab_icons.count.to_string());
                    values.insert(tab_icons::COLOR_KEY, tab_icons.color.value().into());
                    let toolbar = toolbar::Preferences::from_config(&config);
                    values.insert(toolbar::LAYOUT_KEY, toolbar.layout.value().into());
                    values.insert(toolbar::BEHAVIOR_KEY, toolbar.behavior.value().into());
                    let dock_icon_scroll = ScrollHandle::new();
                    if let Some(index) = platform::dock_icon::ARTWORK
                        .iter()
                        .position(|icon| icon.id == values["DockIcon"])
                    {
                        dock_icon_scroll.scroll_to_item(index + shell::PICKER_FIRST_ITEM + 1);
                    }
                    let inputs: BTreeMap<_, _> = pages()
                        .flat_map(|page| page.sections)
                        .flat_map(|group| group.fields)
                        .filter_map(|field| match *field {
                            Field::Secret(key, label, ..) => Some((
                                key,
                                cx.new(|cx| {
                                    let field =
                                        TextInput::new("", services::input_placeholder(key), cx)
                                            .secret()
                                            .inset()
                                            .accessible_label(label);
                                    if matches!(key, services::MODRINTH_TOKEN_KEY | "ProxyPass") {
                                        field.accessible_id(key)
                                    } else {
                                        field
                                    }
                                }),
                            )),
                            Field::Text(key @ ("JProfilerPath" | "JVisualVMPath"), label, ..) => {
                                Some((
                                    key,
                                    cx.new(|cx| {
                                        TextInput::new(values[key].as_str(), services::input_placeholder(key), cx)
                                            .inset()
                                            .accessible_label(label)
                                            .accessible_id(if key == "JProfilerPath" {
                                                "jprofiler-path"
                                            } else {
                                                "visualvm-path"
                                            })
                                    }),
                                ))
                            }
                            Field::Text(key, label, ..) | Field::Number(key, label, ..) => {
                                Some((key, input(&values[key], key, label, cx)))
                            }
                            _ => None,
                        })
                        .collect();
                    values.insert(
                        "Language",
                        crate::client::setting(&config, "Language")
                            .filter(|v| !v.is_empty())
                            .unwrap_or_else(|| "en".into()),
                    );
                    let search = cx.new(|cx| {
                        TextInput::search(cx)
                            .inline()
                            .accessible_label("Search launcher settings")
                            .accessible_id("launcher-settings-search")
                    });
                    cx.observe(&search, |_, _, cx| cx.notify()).detach();
                    for (&key, field) in &inputs {
                        cx.observe(field, move |prefs: &mut Preferences, field, cx| {
                            let field = field.read(cx);
                            if field.is_composing() || prefs.values[key] == field.value() {
                                return;
                            }
                            prefs.profiler_checks.remove(key);
                            prefs.values.insert(key, field.value().to_owned());
                            prefs.pending_save = Some(cx.spawn(async move |view, cx| {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(350))
                                    .await;
                                let _ = view.update(cx, |prefs, cx| prefs.autosave(cx));
                            }));
                            cx.notify();
                        })
                        .detach();
                    }
                    cx.observe_window_activation(window, |prefs, window, cx| {
                        if window.is_window_active() {
                            platform::dock_icon::invalidate_system_preview();
                            if prefs.page.label == launcher::APPEARANCE_PAGE {
                                prefs.invalidate_theme_gallery();
                            }
                            cx.notify();
                        } else if prefs.pending_save.is_some() {
                            prefs.autosave(cx);
                        }
                    })
                    .detach();
                    cx.on_app_quit(|prefs, cx| {
                        prefs.finish_pending_settings(cx);
                        prefs.finish_java_pin_edit(cx);
                        prefs.autosave(cx);
                        prefs.finish_pending_settings(cx);
                        std::future::ready(())
                    })
                    .detach();
                    let weak = cx.weak_entity();
                    window.on_window_should_close(cx, move |window, app| {
                        weak.update(app, |prefs, cx| prefs.try_close(window, cx))
                            .unwrap_or(true)
                    });
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    cx.activate(true);
                    window.activate_window();
                    let settings_window = window.window_handle();
                    let preferences = cx.weak_entity();
                    let shortcut_interceptor =
                        cx.intercept_keystrokes(move |event, window, app| {
                            if window.window_handle() != settings_window {
                                return;
                            }
                            if let Some(preferences) = preferences.upgrade()
                                && preferences.read(app).recording_shortcut(window)
                            {
                                preferences.update(app, |prefs, cx| {
                                    prefs.record_shortcut(&event.keystroke, window, cx);
                                });
                            }
                        });
                    let mut prefs = Preferences {
                        global: Default::default(),
                        profiler_checks: BTreeMap::new(),
                        world_tools: services::WorldTools::new(&values["WorldTools"], cx),
                        runtime: runtime::RuntimePreferences::new(cx),
                        java_downloader: false,
                        system_memory_mib: 0,
                        sheep,
                        java_runtimes: None,
                        java_busy: false,
                        clearing_metadata: false,
                        launcher,
                        owner,
                        launcher_logs: None,
                        environments: None,
                        focus,
                        popup_menu: None,
                        search,
                        scroll: editor::SectionScroll::default(),
                        navigation: ScrollHandle::new(),
                        page: target.unwrap_or(&launcher::LAUNCHER_PAGE),
                        back: Vec::new(),
                        forward: Vec::new(),
                        initial: values.clone(),
                        values,
                        inputs,
                        pending_save: None,
                        save_error: None,
                        operation_error: None,
                        dismissed_status: Vec::new(),
                        dismissals: Default::default(),
                        background: None,
                        color_themes: Default::default(),
                        icon_gallery: launcher::IconGallery::new(cx),
                        dock_icon_scroll,
                        appearance_slider_drag: None,
                        appearance_slides: HashMap::new(),
                        icon_menu_trigger: cx.focus_handle().tab_stop(true),
                        icon_menu_rows: std::array::from_fn(|_| cx.focus_handle()),
                        open_choice: None,
                        highlighted_choice: None,
                        console_fonts: Arc::default(),
                        font_choice_scroll: ScrollHandle::new(),
                        shortcut_recording: None,
                        instance_folder_add: None,
                        closing_shortcut_rows: Vec::new(),
                        _shortcut_interceptor: shortcut_interceptor,
                    };
                    prefs.load_global_settings(cx);
                    prefs.prepare_page(cx);
                    if let Some(target) = environment {
                        prefs.show_environment(target, window, cx);
                    }
                    prefs
                })
            },
        );
        cx.spawn(async move |workspace, cx| {
            let result = pending.await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.opening_preferences = false;
                match result {
                    Ok(handle) => {
                        workspace.preferences = Some(handle);
                        if let Some((previous, editor)) = draft {
                            workspace.track_environment_editor(previous, editor, cx);
                        }
                    }
                    Err(error) => workspace.report_error(error.to_string(), cx),
                }
            });
        })
        .detach();
    }
}

fn input(
    value: &str,
    key: &'static str,
    label: &'static str,
    cx: &mut Context<Preferences>,
) -> Entity<TextInput> {
    cx.new(|cx| {
        let field = TextInput::new(value, services::input_placeholder(key), cx)
            .inset()
            .accessible_label(label);
        if key == services::PASTE_BASE_KEY {
            field.verbatim_placeholder().accessible_id(key)
        } else if runtime::resource_fps_bounds(key).is_some()
            || services::SERVER_KEYS
                .iter()
                .any(|&(server_key, _)| key == server_key)
            || matches!(
                key,
                services::USER_AGENT_KEY
                    | "MSAClientIDOverride"
                    | "TechnicClientID"
                    | "JsonEditor"
                    | "JProfilerPort"
                    | "ProxyAddr"
                    | "ProxyPort"
                    | "ProxyUser"
                    | "NumberOfConcurrentTasks"
                    | "NumberOfConcurrentDownloads"
                    | "NetworkRetryLimit"
                    | "RequestTimeout"
                    | "ConsoleMaxLines"
                    | "ConsoleFontSize"
                    | "MinMemAlloc"
                    | "MaxMemAlloc"
                    | "JvmArgs"
                    | "MinecraftWinWidth"
                    | "MinecraftWinHeight"
                    | "CustomGLFWPath"
                    | "CustomOpenALPath"
                    | "CustomSDLPath"
                    | "PreLoadCommand"
                    | "PreLaunchCommand"
                    | "WrapperCommand"
                    | "PostExitCommand"
                    | pane_appearance::PADDING_X
                    | pane_appearance::PADDING_Y
            )
        {
            field.accessible_id(key)
        } else {
            field
        }
    })
}

fn numeric_bounds(key: &str) -> Option<(u32, u32)> {
    match key {
        "NumberOfConcurrentTasks" | "NumberOfConcurrentDownloads" => Some((1, 99)),
        "NetworkRetryLimit" | "RequestTimeout" => Some((0, 99)),
        "ConsoleMaxLines" => Some((10_000, 1_000_000)),
        "ConsoleFontSize" => Some((5, 16)),
        pane_appearance::PADDING_X | pane_appearance::PADDING_Y => {
            Some((0, pane_appearance::MAX_PADDING))
        }
        "MinecraftWinWidth" | "MinecraftWinHeight" => Some(shell::WINDOW_DIMENSION_BOUNDS),
        _ => runtime::resource_fps_bounds(key),
    }
}

type Edits = BTreeMap<&'static str, String>;

fn validated_edits(
    initial: &Edits,
    values: &Edits,
    validate: impl Fn(&Edits) -> Result<(), String>,
) -> (Edits, Option<String>) {
    let mut groups = BTreeMap::<_, Edits>::new();
    for (&key, value) in values {
        if initial.get(key) == Some(value) {
            continue;
        }
        let group = match key {
            "MinMemAlloc" | "MaxMemAlloc" => "MinMemAlloc",
            "ProxyType" | "ProxyPort" | "ProxyAddr" | "ProxyUser" | "ProxyPass" => "ProxyType",
            "AccentSource" | "AccentColor" => "AccentSource",
            _ => key,
        };
        groups.entry(group).or_default().insert(key, value.clone());
    }
    let mut changes = Edits::new();
    let mut error = None;
    for group in groups.into_values() {
        match validate(&group) {
            Ok(()) => changes.extend(group),
            Err(message) => {
                error.get_or_insert(message);
            }
        }
    }
    (changes, error)
}

impl Preferences {
    fn get(&self, key: &str, cx: &Context<Self>) -> String {
        self.inputs
            .get(key)
            .map(|field| field.read(cx).value().to_owned())
            .or_else(|| self.values.get(key).cloned())
            .unwrap_or_default()
    }

    fn update_value(&mut self, key: &'static str, value: &str, cx: &mut Context<Self>) {
        self.values.insert(key, value.to_owned());
        if let Some(field) = self.inputs.get(key)
            && field.read(cx).value() != value
        {
            field.update(cx, |field, cx| field.set_value(value.to_owned(), cx));
        }
    }

    fn set(&mut self, key: &'static str, value: &str, cx: &mut Context<Self>) {
        if key == "ResourceManagement" && value == "false" {
            self.restore_invalid_fps(cx);
        }
        if key == toolbar::BEHAVIOR_KEY && self.initial[key] == value {
            let _ = self.owner.update(cx, |workspace, cx| {
                workspace.side_toolbar_open = None;
                cx.notify();
            });
        }
        if key == "ProxyType" {
            self.prepare_proxy_type(value, cx);
        }
        if key == "Theme" {
            self.use_color_theme(value, cx);
            return;
        }
        if key == "Env" {
            self.dismissed_status
                .retain(|status| status.id != "launcher-env-saving");
        }
        self.update_value(key, value, cx);
        self.operation_error = None;
        self.autosave(cx);
    }

    fn autosave(&mut self, cx: &mut Context<Self>) {
        self.pending_save = None;
        self.save_error = self.save(cx).err();
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let (mut changes, error) = validated_edits(&self.initial, &self.values, |group| {
            launcher::validate(group)?;
            runtime::validate(group, &self.values)?;
            services::validate(group, &self.values)?;
            self.validate_apply(group, cx)
        });
        let error = error.or_else(|| self.world_tools.error().map(str::to_owned));
        services::normalize(&mut changes);
        for (&key, value) in &changes {
            if self.values[key] != *value {
                self.update_value(key, value, cx);
            }
        }
        let remote = changes
            .extract_if(.., |key, _| !global::local_only(key))
            .collect::<Edits>();
        let remote_error = self.save_global_settings(remote, cx).err();
        if ["Theme", "ColorScheme", "LightTheme", "DarkTheme"]
            .iter()
            .any(|k| changes.contains_key(k))
        {
            for key in ["Theme", "ColorScheme", "LightTheme", "DarkTheme"] {
                changes.insert(key, self.values[key].clone());
            }
        }
        if !changes.is_empty() {
            crate::client::save_global_preferences(&self.launcher, &changes)
                .map_err(|e| e.to_string())?;
            for (&key, value) in &changes {
                if self.values[key] != *value {
                    self.update_value(key, value, cx);
                }
                self.initial.insert(key, value.clone());
            }
            if changes.keys().any(|key| {
                matches!(
                    *key,
                    "Theme"
                        | "InterfaceStyle"
                        | "TintWithTheme"
                        | "IconTheme"
                        | "Language"
                        | "ConsoleFont"
                        | "ConsoleFontSize"
                        | "AccentSource"
                        | "AccentColor"
                )
            }) {
                launcher::apply_appearance(&self.launcher, cx);
            }
            if changes.contains_key("ConsoleWrapLines") || changes.contains_key("ConsoleColors") {
                if let Ok(config) = self.launcher.read_preferences() {
                    crate::launch::console::configure_display(&config);
                }
                cx.refresh_windows();
            }
            if changes.keys().any(|key| theme::glass::is_key(key)) {
                theme::set_glass(
                    (self.initial["InterfaceStyle"] == "glass")
                        .then(|| theme::glass::Glass::from_preferences(&self.initial)),
                );
                cx.refresh_windows();
            }
            if let Some(icon) = changes.get("DockIcon") {
                #[cfg(windows)]
                cx.refresh_windows();
                platform::dock_icon::select(
                    icon,
                    &self.initial["ColorScheme"],
                    theme::light_mode(),
                );
            }
            let reload_library = changes.keys().any(|key| {
                *key != "DockIcon"
                    && *key != super::background::PAUSE_KEY
                    && *key != pane_animation::KEY
                    && *key != super::restoration::KEY
                    && *key != super::instance_cards::KEY
                    && !theme::glass::is_key(key)
                    && !toolbar::is_key(key)
                    && !pane_appearance::is_key(key)
                    && !tab_icons::is_key(key)
            });
            let toolbar = changes.keys().any(|key| toolbar::is_key(key)).then(|| {
                toolbar::Preferences::from_values(
                    &self.initial[toolbar::LAYOUT_KEY],
                    &self.initial[toolbar::BEHAVIOR_KEY],
                )
            });
            let pane_appearance = changes
                .keys()
                .any(|key| pane_appearance::is_key(key))
                .then(|| pane_appearance::Preferences::from_values(&self.initial));
            let _ = self.owner.update(cx, |workspace, cx| {
                if let Some(value) = changes.get(super::instance_cards::KEY) {
                    workspace.instance_card_size = super::instance_cards::Size::from_value(value);
                }
                if let Some(value) = changes.get(super::restoration::KEY) {
                    workspace.restore_workspace = value == "true";
                }
                if changes.keys().any(|key| tab_icons::is_key(key)) {
                    workspace.tab_icon_preferences = tab_icons::Preferences::from_values(
                        &self.initial[tab_icons::COUNT.key],
                        &self.initial[tab_icons::COLOR_KEY],
                        &self.initial[tab_icons::USERNAME_KEY],
                    );
                }
                if let Some(value) = changes.get(super::background::PAUSE_KEY) {
                    workspace.pause_animated_backgrounds = value == "true";
                }
                if let Some(value) = changes.get(pane_animation::KEY) {
                    workspace
                        .pane_motion
                        .set_style(pane_animation::Style::from_value(value));
                }
                if let Some(prefs) = pane_appearance {
                    workspace.set_pane_appearance(prefs, cx);
                }
                if let Some(toolbar) = toolbar {
                    workspace.set_toolbar_preferences(toolbar, cx);
                }
                if reload_library {
                    workspace.load_library(cx);
                }
                cx.notify();
            });
        }
        error.or(remote_error).map_or(Ok(()), Err)
    }

    pub(super) fn try_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.runtime.installing_java() || !self.finish_environments(cx) {
            return false;
        }
        self.finish_java_pin_edit(cx);
        self.autosave(cx);
        if self.wait_for_settings(window, cx) {
            return false;
        }
        self.confirm_discard(window, cx)
    }

    fn confirm_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(error) = &self.save_error else {
            return true;
        };
        let prompt = window.prompt(
            gpui::PromptLevel::Warning,
            "Some settings couldn’t be saved.",
            Some(error),
            &["Keep Editing", "Discard Unsaved Changes"],
            cx,
        );
        cx.spawn_in(window, async move |_, cx| {
            if prompt.await == Ok(1) {
                let _ = cx.update(|window, _| window.remove_window());
            }
        })
        .detach();
        false
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.try_close(window, cx) {
            window.remove_window();
        }
    }

    fn finish_environments(&mut self, cx: &mut Context<Self>) -> bool {
        self.environments
            .as_ref()
            .is_none_or(|editor| editor.update(cx, |editor, cx| editor.try_close(cx)))
    }

    fn show_environment(
        &mut self,
        target: EditorTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(editor) = &self.environments {
            editor.update(cx, |editor, cx| editor.show(target, window, cx));
        }
    }

    fn select(&mut self, page: &'static PageSpec, section: Option<usize>, cx: &mut Context<Self>) {
        let page_changed = self.page.label != page.label;
        if page.label == LAUNCHER_LOGS_PAGE.label {
            self.launcher_logs = None;
        }
        if page_changed && !self.finish_environments(cx) {
            return;
        }
        self.shortcut_recording = None;
        self.instance_folder_add = None;
        self.closing_shortcut_rows.clear();
        self.open_choice = None;
        self.highlighted_choice = None;
        if page_changed {
            self.finish_java_pin_edit(cx);
            self.back.push(self.page);
            self.forward.clear();
        }
        self.page = page;
        if self.page.label == launcher::APPEARANCE_PAGE {
            self.invalidate_theme_gallery();
        }
        if page_changed || section.is_none() {
            self.prepare_page(cx);
        } else {
            self.popup_menu = None;
        }
        self.scroll = editor::SectionScroll::default();
        if let Some(index) = section {
            self.scroll.jump_to(index);
        }
        cx.notify();
    }

    fn prepare_page(&mut self, cx: &mut Context<Self>) {
        self.popup_menu = None;
        if self.page.label == launcher::LAUNCHER_PAGE.label {
            self.console_fonts = cx
                .text_system()
                .all_font_names()
                .into_iter()
                .map(SharedString::from)
                .map(|font| (font.clone(), font))
                .collect();
        }
        if self.page.label != LAUNCHER_LOGS_PAGE.label {
            self.launcher_logs = None;
        }
        if self.page.label != ENVIRONMENTS_PAGE.label {
            self.environments = None;
        } else if self.environments.is_none() {
            let editor = cx.new(|cx| {
                let mut editor = EnvironmentWindow::new(self.owner.clone(), self.focus.clone(), cx);
                editor.reload(cx);
                editor
            });
            cx.observe(&editor, |_, _, cx| cx.notify()).detach();
            self.environments = Some(editor);
        }
        if self.page.label == runtime::JAVA_PAGE.label {
            if self.java_runtimes.is_none() {
                self.load_sheep_java(cx);
            }
            self.load_managed_java_if_needed(cx);
        }
    }

    fn navigate_history(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(logs) = &self.launcher_logs
            && logs.read(cx).logs_history(forward)
        {
            logs.update(cx, |logs, cx| logs.logs_navigate(forward, window, cx));
            return;
        }
        if let Some(editor) = &self.environments
            && editor.read(cx).editing()
        {
            editor.update(cx, |editor, cx| editor.history(forward, window, cx));
            return;
        }
        if !self.finish_environments(cx) {
            return;
        }
        self.finish_java_pin_edit(cx);
        let (from, to) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        if let Some(page) = from.pop() {
            self.shortcut_recording = None;
            self.instance_folder_add = None;
            self.closing_shortcut_rows.clear();
            to.push(self.page);
            self.page = page;
            self.prepare_page(cx);
            if self.page.label == launcher::APPEARANCE_PAGE {
                self.invalidate_theme_gallery();
            }
            self.scroll = editor::SectionScroll::default();
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn sidebar(&self, cx: &Context<Self>) -> Div {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let matches = |label: &str| {
            label.to_lowercase().contains(&query)
                || translate(label).to_lowercase().contains(&query)
        };
        let mut navigation = shell::navigation("preferences-navigation", &self.navigation);
        let mut count = 0;
        let mut previous_group = None;
        let active_section = editor::active_section_index(&self.scroll);
        let grouped_pages = PAGE_GROUPS
            .iter()
            .enumerate()
            .flat_map(|(group, pages)| pages.iter().map(move |&page| (group, page)));
        for (group, page) in grouped_pages {
            let page_match = matches(page.label)
                || (page.label == launcher::APPEARANCE_PAGE && matches("Themes"))
                || (page.label == shortcuts::SHORTCUTS_PAGE.label && matches("Keyboard Shortcuts"));
            let matches_section = |group: &Group| {
                group.fields.iter().any(|&field| {
                    self.runtime_field_visible(field, cx)
                        && (matches(group.label)
                            || matches(field.label())
                            || matches!(field, Field::Folder("InstanceDir", ..))
                                && matches("Additional Instance Folders")
                            || matches!(field, Field::Custom(command_variables::TITLE))
                                && command_variables::matches(matches))
                })
            };
            let mut sections = Vec::new();
            if !query.is_empty() {
                let mut collect = |target: &'static PageSpec| {
                    sections.extend(
                        target
                            .sections
                            .iter()
                            .enumerate()
                            .filter(|(_, section)| matches_section(section))
                            .map(|(index, _)| (target, index)),
                    );
                };
                collect(page);
                if page.label == launcher::INTERFACE_SETTINGS.label {
                    collect(&launcher::CUSTOMIZE_PANES);
                }
            }
            if !page_match && sections.is_empty() {
                continue;
            }
            let (destination, matching_section) = if page_match {
                (page, None)
            } else {
                let (target, index) = sections[0];
                (target, Some(index))
            };
            let active = self.page.label == page.label
                || (self.page.label == launcher::CUSTOMIZE_PANES.label
                    && page.label == launcher::INTERFACE_SETTINGS.label)
                || (self.page.label == runtime::JAVA_DOWNLOAD_PAGE.label
                    && page.label == runtime::JAVA_PAGE.label);
            let selected_section = sections.iter().any(|(target, index)| {
                self.page.label == target.label
                    && *index == active_section
                    && !target.sections[*index].label.is_empty()
                    && target.sections[*index].label != page.label
            });
            let label = translate(page.label);
            let index = count;
            count += 1;
            let starts_group = previous_group.is_some_and(|previous| previous != group);
            previous_group = Some(group);
            let row = shell::action(
                shell::preferences_row(page.label, label, page.icon, active && !selected_section)
                    .when(page.label == ENVIRONMENTS_PAGE.label, |row| {
                        row.focusable()
                            .tab_stop(true)
                            .focus_visible(|row| row.border_color(color("controls.focus")))
                    })
                    .when(starts_group, |row| row.mt_4())
                    .when(active && page.label == launcher::ICON_THEMES_PAGE, |row| {
                        row.aria_description(translate("Current page"))
                    }),
                format!("preferences-navigation/{}", page.label),
                true,
                cx,
                move |this, _, cx| {
                    if destination.label == ENVIRONMENTS_PAGE.label
                        && this
                            .owner
                            .update(cx, |workspace, cx| workspace.focus_environment_editor(cx))
                            .unwrap_or(false)
                    {
                        return;
                    }
                    this.select(destination, matching_section, cx);
                    this.navigation.scroll_to_item(index);
                },
            );
            navigation = navigation.child(row);
            for (target, section) in sections {
                let name = target.sections[section].label;
                if name.is_empty() || name == page.label {
                    continue;
                }
                let id = format!("preferences-section/{}/{name}", target.label);
                let selected = self.page.label == target.label && active_section == section;
                let row = shell::preferences_section_row(id.clone(), translate(name), selected)
                    .aria_description(translate(target.label));
                let index = count;
                count += 1;
                navigation =
                    navigation.child(shell::action(row, id, true, cx, move |this, _, cx| {
                        this.select(target, Some(section), cx);
                        this.navigation.scroll_to_item(index);
                    }));
            }
        }
        if count == 0 {
            navigation = navigation.child(div().p_2().child("No matching settings"));
        }
        shell::preferences_sidebar(self.search.clone(), &self.navigation, navigation)
    }

    fn choice_options(
        &self,
        key: &'static str,
        options: &[(&'static str, &'static str)],
    ) -> Arc<[(SharedString, SharedString)]> {
        if key == "ConsoleFont" {
            self.console_fonts.clone()
        } else {
            options
                .iter()
                .map(|&(value, label)| (value.into(), translate(label)))
                .collect()
        }
    }

    fn number_stepper(
        &self,
        key: &'static str,
        label: &'static str,
        minimum: u32,
        maximum: u32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let value = self.get(key, cx);
        let editable = self.resource_control_enabled(key, cx);
        let field = if editable {
            self.inputs[key].clone().into_any_element()
        } else {
            super::view::disabled_control(
                shell::environment_cell(value.clone())
                    .id(key)
                    .accessibility_id(key)
                    .role(Role::TextInput)
                    .aria_label(translate(label))
                    .aria_value(value.clone()),
            )
            .into_any_element()
        };
        shell::NumberStepper {
            id: key,
            label,
            value: &value,
            fallback: self.initial.get(key).map_or("", String::as_str),
            bounds: (minimum, maximum),
            step: if key == "ConsoleMaxLines" { 10_000 } else { 1 },
            editable,
        }
        .render(field, cx, move |this, value, cx| {
            this.set(key, &value.to_string(), cx);
        })
        .into_any_element()
    }

    fn control(&mut self, field: Field, window: &mut Window, cx: &Context<Self>) -> AnyElement {
        let label = field.label();
        if let Some(row) = self
            .services_control(label, window, cx)
            .or_else(|| self.runtime_control(label, window, cx))
        {
            return row;
        }
        let control = match field {
            Field::NotificationPosition => {
                return self.notification_position_row(cx).into_any_element();
            }
            Field::Subpage(page) => {
                let label = translate(page.label);
                let id = "preferences-customize-panes";
                return shell::action(
                    shell::setting_row()
                        .id(id)
                        .role(gpui::Role::Button)
                        .aria_label(label.clone())
                        .mx(gpui::rems(-0.75))
                        .px_3()
                        .focusable()
                        .tab_stop(true)
                        .cursor_pointer()
                        .active(|row| row.opacity(0.55))
                        .focus_visible(|row| row.underline())
                        .child(label)
                        .child(crate::icons::inherited_glyph("chevron-right").size(px(16.))),
                    id,
                    true,
                    cx,
                    move |this, window, cx| {
                        this.select(page, None, cx);
                        window.focus(&this.focus, cx);
                    },
                )
                .into_any_element();
            }
            Field::Folder("InstanceDir", ..) => return self.instance_folders(window, cx),
            Field::Folder(key, label, _) => return self.launcher_folder(key, label, cx),
            Field::Custom("language-selector") => return self.language_selector(cx),
            Field::ThemeGallery(light) => return self.theme_gallery(light, cx),
            Field::Appearance => return self.appearance_card(window, cx),
            Field::AppearanceSlider(control) => {
                return self.appearance_slider(control, cx).into_any_element();
            }
            Field::ToolbarLayout => return self.toolbar_layout(window, cx).into_any_element(),
            Field::PaneAnimation => return self.pane_animation(window, cx).into_any_element(),
            Field::PaneStyle => return self.pane_style(window, cx).into_any_element(),
            Field::DockIcon => return self.dock_icon_card(window, cx),
            Field::ThemeTools => return self.theme_tools(cx),
            Field::IconThemes => return self.icon_themes(window, cx).into_any_element(),
            Field::Custom("Highlight color") => {
                return self.highlight_colors(cx).into_any_element();
            }
            Field::Custom("tab-icon-preview") => {
                let prefs = tab_icons::Preferences::from_values(
                    &self.get(tab_icons::COUNT.key, cx),
                    &self.get(tab_icons::COLOR_KEY, cx),
                    &self.get(tab_icons::USERNAME_KEY, cx),
                );
                let layout = toolbar::Layout::parse(&self.get(toolbar::LAYOUT_KEY, cx));
                return super::view::tab_icon_preview(prefs, layout).into_any_element();
            }
            Field::Custom("Customize background") => {
                let id = "preferences-customize-background";
                return shell::action(
                    shell::setting_row()
                        .id(id)
                        .role(Role::Button)
                        .aria_label(translate(label))
                        .focusable()
                        .tab_stop(true)
                        .cursor_pointer()
                        .rounded_md()
                        .hover(|row| row.bg(color("controls.rowHover")))
                        .active(|row| row.opacity(0.55))
                        .focus_visible(|row| row.underline())
                        .child(translate(label))
                        .child(crate::icons::inherited_glyph("chevron-right").size(px(16.))),
                    id,
                    true,
                    cx,
                    |prefs, _, cx| {
                        let result = prefs.owner.update(cx, |workspace, cx| {
                            workspace.show_background_from_settings(cx)
                        });
                        prefs.operation_error = result
                            .map_err(|err| err.to_string())
                            .and_then(|result| result.map_err(|err| err.to_string()))
                            .err();
                        cx.notify();
                    },
                )
                .into_any_element();
            }
            Field::Custom("console-preview") => return self.console_preview(cx),
            Field::Custom("sheep-java") => return self.sheep_java_control(cx).into_any_element(),
            Field::Custom(_) | Field::SectionNotice(..) => return div().into_any_element(),
            Field::Action("clear-metadata", label) => return self.metadata_cache_row(label, cx),
            Field::Action("open-workspace", label) => return self.workspace_folder_row(label, cx),
            Field::Action(id, _) => {
                return editor::button(id, translate(label), true)
                    .on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.launcher_action(id, window, cx)
                        }),
                    )
                    .into_any_element();
            }
            Field::Toggle(key, _, _) => {
                let value = self.get(key, cx);
                let stored_on = value.eq_ignore_ascii_case("true") || value == "1";
                let on = stored_on ^ (key == "DownloadGameFilesDuringInstanceCreation");
                let toggle = move |this: &mut Self, cx: &mut Context<Self>| {
                    this.set(key, if stored_on { "false" } else { "true" }, cx);
                };
                if matches!(
                    key,
                    "EditInstanceOnDoubleClick"
                        | "DownloadsDirWatchRecursive"
                        | "MoveModsFromDownloadsDir"
                        | "ModMetadataDisabled"
                        | "ModDependenciesDisabled"
                        | "ShowModIncompat"
                        | "SkipModpackUpdatePrompt"
                        | "DownloadGameFilesDuringInstanceCreation"
                        | crate::workspace::console_pane::KEY
                        | "ConsoleOverflowStop"
                        | "ConsoleWrapLines"
                        | "ConsoleColors"
                        | "LowMemWarning"
                        | "LaunchMaximized"
                        | "QuitAfterGameStop"
                        | "ShowConsole"
                        | "ShowConsoleOnError"
                        | "LogPrePostOutput"
                        | "AutoCloseConsole"
                        | "OnlineFixes"
                        | "UseNativeGLFW"
                        | "UseNativeOpenAL"
                        | "UseNativeSDL"
                        | "ResourceManagement"
                        | "MuteBackgroundInstances"
                        | tab_icons::USERNAME_KEY
                        | pane_appearance::ACTIVE_EDGES
                        | super::background::PAUSE_KEY
                        | super::restoration::KEY
                ) {
                    let resource_enabled = self.resource_control_enabled(key, cx);
                    let enabled = !matches!(
                        key,
                        "DownloadsDirWatchRecursive" | "MoveModsFromDownloadsDir"
                    ) && resource_enabled;
                    let control = shell::launcher_toggle(key, translate(label), on, enabled);
                    return shell::setting_row()
                        .child(
                            div()
                                .min_w_0()
                                .when(!resource_enabled, |label| {
                                    label.opacity(theme::DISABLED_OPACITY)
                                })
                                .child(translate(label)),
                        )
                        .child(shell::action(
                            control,
                            format!("preferences-toggle/{key}"),
                            enabled,
                            cx,
                            move |this, _, cx| toggle(this, cx),
                        ))
                        .into_any_element();
                }
                let control = shell::toggle(key, translate(label), on)
                    .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)));
                if key == "CloseAfterLaunch" {
                    let preferences = cx.weak_entity();
                    control
                        .accessibility_id("preferences-hide-launcher")
                        .on_a11y_action(gpui::AccessibleAction::Click, move |_, _, cx| {
                            let _ = preferences.update(cx, toggle);
                        })
                        .into_any_element()
                } else {
                    control.into_any_element()
                }
            }
            Field::Number(pane_appearance::PADDING_X, ..) => {
                let stepper = |axis, key, label| {
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().text_color(color("controls.secondary")).child(axis))
                        .child(self.number_stepper(key, label, 0, pane_appearance::MAX_PADDING, cx))
                };
                return shell::setting_row()
                    .child(translate("Minimum size"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(stepper(
                                "X",
                                pane_appearance::PADDING_X,
                                "Minimum horizontal padding",
                            ))
                            .child(stepper(
                                "Y",
                                pane_appearance::PADDING_Y,
                                "Minimum vertical padding",
                            )),
                    )
                    .into_any_element();
            }
            Field::Number(key @ "JProfilerPort", _, _) => div()
                .w(gpui::px(60.))
                .flex_none()
                .child(self.inputs[key].clone())
                .into_any_element(),
            Field::Number(key, _, _) if let Some((minimum, maximum)) = numeric_bounds(key) => {
                self.number_stepper(key, label, minimum, maximum, cx)
            }
            Field::Secret(key, _, _) | Field::Text(key, _, _) | Field::Number(key, _, _) => div()
                .w(gpui::relative(0.60))
                .min_w_0()
                .child(self.inputs[key].clone())
                .into_any_element(),
            Field::Choice(key, _, _, options) => {
                let id = if key == "InstSortMode" {
                    "preferences-instance-sort"
                } else {
                    key
                };
                let value = self.get(key, cx);
                let choices = self.choice_options(key, options);
                let title = choices
                    .iter()
                    .find(|(option, _)| option.as_str() == value)
                    .map(|(_, label)| label.clone())
                    .unwrap_or_else(|| {
                        if key == "ConsoleFont" {
                            value.clone().into()
                        } else {
                            translate(&value)
                        }
                    });
                let open = self.open_choice == Some(key);
                let trigger = super::view::add::dropdown_trigger(
                    id,
                    format!("{} · {title}", translate(label)).into(),
                    title,
                    open,
                )
                .w(px(shell::DROPDOWN_WIDTH));
                let toggle = move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                    if this.open_choice == Some(key) {
                        this.open_choice = None;
                        this.highlighted_choice = None;
                    } else {
                        let current = this.get(key, cx);
                        this.open_choice = Some(key);
                        this.highlighted_choice = this
                            .choice_options(key, options)
                            .iter()
                            .position(|(value, _)| value.as_str() == current);
                        if key == "ConsoleFont" {
                            this.font_choice_scroll
                                .scroll_to_item(this.highlighted_choice.unwrap_or(0));
                        }
                    }
                    cx.notify();
                };
                let trigger = if key != "ConsoleFont" {
                    shell::dropdown_action(trigger, id, !choices.is_empty(), open, cx, toggle)
                } else if choices.is_empty() {
                    super::view::disabled_control(trigger)
                } else {
                    let owner = cx.weak_entity();
                    trigger
                        .focusable()
                        .tab_stop(true)
                        .cursor_pointer()
                        .focus_visible(|control| control.bg(color("controls.controlHover")))
                        .on_click(
                            cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                                if matches!(event, gpui::ClickEvent::Keyboard(_))
                                    && this.open_choice == Some(key)
                                    && let Some(index) = this.highlighted_choice
                                    && let Some((value, _)) =
                                        this.choice_options(key, options).get(index)
                                {
                                    this.open_choice = None;
                                    this.highlighted_choice = None;
                                    this.set(key, value, cx);
                                } else {
                                    toggle(this, window, cx);
                                }
                            }),
                        )
                        .on_a11y_action(gpui::AccessibleAction::Click, move |_, window, cx| {
                            let _ = owner.update(cx, |this, cx| toggle(this, window, cx));
                        })
                };
                let menu = open.then(|| {
                    div().child(
                        div()
                            .id(format!("{id}-options"))
                            .accessibility_id(format!("{id}-options"))
                            .role(gpui::Role::RadioGroup)
                            .aria_label(translate(label))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .when(key == "ConsoleFont", |menu| {
                                menu.max_h(px(220.))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.font_choice_scroll)
                            })
                            .children(choices.iter().cloned().enumerate().map(
                                |(idx, (option_value, option_label))| {
                                    let selected = option_value.as_str() == value;
                                    let highlighted = self.highlighted_choice == Some(idx);
                                    let row_id = format!("{id}/{option_value}");
                                    let row = super::view::add::menu_choice(
                                        row_id.clone(),
                                        option_label,
                                        selected,
                                    )
                                    .h(px(30.))
                                    .py_0()
                                    .when(highlighted && !selected, |s| {
                                        s.bg(color("window.hover"))
                                    });
                                    shell::action(row, row_id, true, cx, move |this, _, cx| {
                                        this.open_choice = None;
                                        this.highlighted_choice = None;
                                        this.set(key, &option_value, cx);
                                    })
                                },
                            )),
                    )
                });
                super::view::add::dropdown_menu(
                    trigger,
                    menu,
                    shell::DROPDOWN_WIDTH,
                    cx,
                    |this, cx| {
                        this.open_choice = None;
                        this.highlighted_choice = None;
                        cx.notify();
                    },
                )
                .into_any_element()
            }
        };
        let enabled =
            !matches!(field, Field::Number(key, ..) if !self.resource_control_enabled(key, cx));
        let title = div()
            .min_w_0()
            .when(!enabled, |label| label.opacity(theme::DISABLED_OPACITY))
            .child(translate(label));
        shell::setting_row()
            .child(
                if matches!(field, Field::Number(runtime::ACTIVE_INSTANCE_FPS, ..)) {
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(title)
                        .child(section_notice(
                            "active-instance-fps",
                            "Active FPS to 0 uses Minecraft's own limit",
                        ))
                } else {
                    title
                },
            )
            .child(control)
            .into_any_element()
    }
}

impl Preferences {
    fn settings_root(&self, search: Entity<TextInput>, cx: &Context<Self>) -> Div {
        shell::shortcuts(
            shell::settings_root(&self.focus)
                .relative()
                .bg(theme::preset_color(
                    "settings.background",
                    "window.settingsBackground",
                )),
            cx,
            search,
            Self::navigate_history,
        )
        .on_action(cx.listener(|this, _: &super::CloseTab, w, cx| this.close(w, cx)))
        .on_action(cx.listener(|this, _: &CloseAuxiliaryWindow, w, cx| this.close(w, cx)))
    }

    fn settings_status(&mut self, cx: &Context<Self>) -> Vec<Notification> {
        let preferences_status = self
            .save_error
            .as_ref()
            .or(self.operation_error.as_ref())
            .map(|error| Notification::new("preferences-status", error.clone()));
        let pin_status = self.java_pin_feedback(cx);
        let runtime_statuses = self.runtime_notifications(cx);
        self.dismissed_status.retain(|status| {
            preferences_status.as_ref() == Some(status)
                || pin_status.as_ref() == Some(status)
                || runtime_statuses
                    .iter()
                    .flatten()
                    .any(|current| current == status)
        });
        preferences_status
            .into_iter()
            .chain(pin_status.filter(|_| self.page.label == runtime::JAVA_PAGE.label))
            .chain(runtime_statuses.into_iter().flatten().filter(|message| {
                message.id != "java-catalog-operation-result"
                    || self.page.label == runtime::JAVA_DOWNLOAD_PAGE.label
            }))
            .filter(|status| !self.dismissed_status.contains(status))
            .collect()
    }

    fn status_popup(&self, statuses: Vec<Notification>, cx: &Context<Self>) -> Div {
        let dismissed = statuses.clone();
        let label = if statuses.iter().any(|status| status.error) {
            translate("Settings error")
        } else {
            translate("Settings notification")
        };
        let id = "preferences-status-dialog";
        let duration =
            pane_animation::Style::from_value(&self.get(pane_animation::KEY, cx)).duration();
        let close = self
            .dismissals
            .close(id, &statuses, duration, move |this: &mut Self, cx| {
                if dismissed.iter().any(|status| {
                    status.id == "preferences-status"
                        && this.operation_error.as_deref() == Some(status.text.as_ref())
                }) {
                    this.operation_error = None;
                }
                this.dismissed_status.extend(dismissed.iter().cloned());
                cx.notify();
            });
        self.dismissals.popup(
            id,
            label,
            self.notification_position(cx),
            statuses,
            shell::dropdown_action(
                editor::button("preferences-status-close", "Close", true)
                    .aria_label(translate("Dismiss status")),
                "preferences-status-close",
                true,
                false,
                cx,
                move |this, _, cx| close(this, cx),
            ),
        )
    }
}

fn section_notice(id: &'static str, text: &'static str) -> gpui::Stateful<Div> {
    let id: SharedString = format!("settings-section-info/{id}").into();
    let text = translate(text);
    hint_below(
        div()
            .id(id.clone())
            .accessibility_id(id)
            .role(Role::Image)
            .aria_label(translate("Information"))
            .aria_description(text.clone())
            .flex()
            .items_center()
            .justify_center()
            .size(px(22.))
            .text_color(color("controls.secondary"))
            .hover(|icon| icon.text_color(color("controls.text")))
            .child(crate::icons::inherited_glyph("info").size(px(14.))),
        text,
    )
}

impl Render for Preferences {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::sync_background(window, &mut self.background);
        if self.page.label == launcher::APPEARANCE_PAGE {
            self.load_theme_gallery();
        }
        let status = self.settings_status(cx);
        let download = self.java_download_view(cx);
        let background =
            super::theme::preset_color("settings.background", "window.settingsBackground");
        if let Some(editor) = &self.environments {
            let editing = editor.read(cx).editing();
            let search = if editing {
                editor.read(cx).search()
            } else {
                self.search.clone()
            };
            let history = editor::history_buttons(
                !self.back.is_empty(),
                !self.forward.is_empty(),
                cx,
                Self::navigate_history,
            );
            let root = self.settings_root(search, cx);
            let (root, page) = editor.update(cx, |editor, cx| {
                (
                    EnvironmentWindow::bind_escape(root, cx),
                    editor.page(window, history, cx),
                )
            });
            return root
                .when(!editing, |root| {
                    root.child(theme::dim_inactive_chrome(
                        self.sidebar(cx),
                        window,
                        theme::preset_color("settings.sidebar", "sidebar.background"),
                        theme::number("sidebar.borderRadius"),
                    ))
                })
                .child(page.flex_1().min_w_0())
                .when(!status.is_empty(), |root| {
                    root.child(self.status_popup(status, cx))
                })
                .into_any_element();
        }
        if self.page.label == LAUNCHER_LOGS_PAGE.label
            && self.launcher_logs.is_none()
            && let Some(owner) = self.owner.upgrade()
        {
            let logs =
                cx.new(|cx| editor::Editor::launcher_logs(&owner, self.focus.clone(), window, cx));
            cx.observe(&logs, |_, _, cx| cx.notify()).detach();
            self.launcher_logs = Some(logs);
        }
        let mut upload_dialog = None;
        let mut log_notification = None;
        let body = if let Some(logs) = &self.launcher_logs {
            let (body, dialog, notification) =
                logs.update(cx, |logs, cx| logs.logs_view(window, cx));
            upload_dialog = dialog;
            log_notification = notification;
            body.into_any_element()
        } else if let Some(download) = download {
            download.into_any_element()
        } else {
            let sections = self.page.sections;
            let body = editor::section_scroll("launcher-preference-sections", &self.scroll)
                .text_size(px(12.))
                .when(self.page.label == launcher::APPEARANCE_PAGE, |page| {
                    page.restrict_scroll_to_axis()
                })
                .when(self.page.label == shortcuts::SHORTCUTS_PAGE.label, |body| {
                    body.child(self.shortcuts_page(window, cx))
                })
                .children(sections.iter().enumerate().map(|(i, group)| {
                    let section = div()
                        .id(("preference-group", i))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .when(
                            !group.label.is_empty()
                                && !matches!(group.fields, [Field::ThemeGallery(_)]),
                            |section| {
                                let title = editor::section_title(translate(group.label))
                                    .accessibility_id(format!(
                                        "preferences-heading/{}/{}",
                                        self.page.label, group.label
                                    ));
                                let notice = group.fields.iter().find_map(|field| match field {
                                    Field::SectionNotice(id, text) => {
                                        Some(section_notice(id, text))
                                    }
                                    _ => None,
                                });
                                match notice {
                                    Some(notice) => section.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(title)
                                            .child(notice),
                                    ),
                                    None => section.child(title),
                                }
                            },
                        );
                    if let [
                        field @ (Field::ThemeGallery(_)
                        | Field::Appearance
                        | Field::DockIcon
                        | Field::ThemeTools
                        | Field::IconThemes),
                    ] = group.fields
                    {
                        return section.child(self.control(*field, window, cx));
                    }
                    let visible: Vec<_> = group
                        .fields
                        .iter()
                        .copied()
                        .filter(|field| {
                            !matches!(
                                field,
                                Field::SectionNotice(..)
                                    | Field::Number(pane_appearance::PADDING_Y, ..)
                            ) && self.runtime_field_visible(*field, cx)
                        })
                        .collect();
                    if visible.is_empty() {
                        return div().id(("preference-group", i)).invisible().h(px(0.));
                    }
                    section.child(shell::preferences_card().children(
                        visible.iter().enumerate().map(|(idx, &field)| {
                            let divided = idx > 0
                                && !matches!(visible[idx - 1], Field::Custom("tab-icon-preview"));
                            shell::card_row(divided)
                                .id(("preference-control", idx))
                                .child(self.control(field, window, cx))
                        }),
                    ))
                }));
            super::scrollbar::with_scrollbar(
                "launcher-preferences-scrollbar",
                &self.scroll.handle,
                body,
            )
            .into_any_element()
        };
        let reader = self
            .launcher_logs
            .as_ref()
            .and_then(|logs| logs.read(cx).reader_search());
        let title = if reader.is_some() {
            "Log Details"
        } else {
            self.page.label
        };
        self.settings_root(reader.unwrap_or_else(|| self.search.clone()), cx)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if crate::workspace::input::shortcut_with_shift(key.modifiers)
                    && key.key == "g"
                    && let Some(logs) = &this.launcher_logs
                    && logs.read(cx).reader_search().is_some()
                {
                    logs.update(cx, |logs, cx| logs.reader_find(key.modifiers.shift, cx));
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if this.open_choice == Some("icon-theme-more") {
                    this.icon_menu_key(event, window, cx);
                    return;
                }
                if event.keystroke.key == "escape" && this.dismiss_instance_folder_add(cx) {
                    cx.stop_propagation();
                    return;
                }
                let Some(key) = this.open_choice else {
                    return;
                };
                let Some(options) = this.page.sections.iter().find_map(|group| {
                    group.fields.iter().find_map(|field| match field {
                        Field::Choice(field_key, _, _, options) if *field_key == key => {
                            Some(*options)
                        }
                        _ => None,
                    })
                }) else {
                    return;
                };
                let options = this.choice_options(key, options);
                if options.is_empty() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "escape" => {
                        this.open_choice = None;
                        this.highlighted_choice = None;
                        cx.notify();
                        cx.stop_propagation();
                    }
                    "up" => {
                        let next = match this.highlighted_choice {
                            Some(0) | None => options.len() - 1,
                            Some(i) => i - 1,
                        };
                        this.highlighted_choice = Some(next);
                        cx.notify();
                        cx.stop_propagation();
                    }
                    "down" => {
                        let next = match this.highlighted_choice {
                            Some(i) if i + 1 < options.len() => i + 1,
                            _ => 0,
                        };
                        this.highlighted_choice = Some(next);
                        cx.notify();
                        cx.stop_propagation();
                    }
                    "enter" | "return" | "space" if key != "ConsoleFont" => {
                        if let Some((value, _)) =
                            this.highlighted_choice.and_then(|i| options.get(i))
                        {
                            this.open_choice = None;
                            this.highlighted_choice = None;
                            this.set(key, value, cx);
                        } else {
                            this.open_choice = None;
                            this.highlighted_choice = None;
                            cx.notify();
                        }
                        cx.stop_propagation();
                    }
                    typed
                        if !event.keystroke.modifiers.platform
                            && !event.keystroke.modifiers.control =>
                    {
                        if let Some(ch) = typed.chars().next()
                            && typed.chars().count() == 1
                            && let Some(idx) = options.iter().position(|(_, label)| {
                                label
                                    .chars()
                                    .next()
                                    .is_some_and(|c| c.eq_ignore_ascii_case(&ch))
                            })
                        {
                            this.highlighted_choice = Some(idx);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }
                    _ => {}
                }
                if key == "ConsoleFont"
                    && let Some(index) = this.highlighted_choice
                {
                    this.font_choice_scroll.scroll_to_item(index);
                }
            }))
            .when(self.page.label == launcher::APPEARANCE_PAGE, |view| {
                view.on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                    this.drop_theme(paths.paths(), cx)
                }))
            })
            .child(theme::dim_inactive_chrome(
                self.sidebar(cx),
                window,
                theme::preset_color("settings.sidebar", "sidebar.background"),
                theme::number("sidebar.borderRadius"),
            ))
            .child(shell::page_with_background(
                theme::dim_inactive_chrome(
                    shell::window_controls(
                        shell::header(
                            translate(title),
                            editor::history_buttons(
                                !self.back.is_empty()
                                    || self
                                        .launcher_logs
                                        .as_ref()
                                        .is_some_and(|logs| logs.read(cx).logs_history(false)),
                                !self.forward.is_empty()
                                    || self
                                        .launcher_logs
                                        .as_ref()
                                        .is_some_and(|logs| logs.read(cx).logs_history(true)),
                                cx,
                                Self::navigate_history,
                            ),
                        )
                        .when(self.page.label == launcher::ICON_THEMES_PAGE, |header| {
                            header.child(self.icon_theme_menu(cx).occlude())
                        }),
                        !self.runtime.installing_java(),
                    )
                    .id("launcher-settings-page")
                    .accessibility_id("launcher-settings-page")
                    .role(gpui::Role::Group)
                    .aria_label(translate(title)),
                    window,
                    background,
                    0.,
                ),
                body,
                background,
            ))
            .children(upload_dialog.map(gpui::deferred))
            .children(log_notification.map(|popup| gpui::deferred(popup).with_priority(3)))
            .children(
                self.popup_menu
                    .as_ref()
                    .map(|menu| menu.render(window, cx, |view| &mut view.popup_menu)),
            )
            .when(!status.is_empty(), |root| {
                root.child(self.status_popup(status, cx))
            })
            .into_any_element()
    }
}

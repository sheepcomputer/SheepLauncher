use super::navigation::muted;
use super::shell::{card_row, setting_row};
use super::*;
use crate::backend::Backend;
use crate::workspace::{preferences::shell as preferences_shell, scrollbar::Axis};
use gpui::{AccessibleAction, AnyElement, Toggled, relative};
use serde_json::{Value, json};
use sheep_engine::{
    InstanceSettings as Snapshot, ProfileChoice as SavedProfile, SettingsValues as Object,
};
use std::collections::HashMap;

mod java_detection;
use java_detection::JavaDetection;
mod java_download;

type Key = &'static str;

struct SaveCandidate {
    changes: Result<Object, String>,
    attempted: bool,
}

fn setting_input_id(key: Key) -> Option<Key> {
    match key {
        "MinMemAlloc" => Some("instance-memory-minimum"),
        "MaxMemAlloc" => Some("instance-memory-maximum"),
        "MinecraftWinWidth" => Some("instance-window-width"),
        "MinecraftWinHeight" => Some("instance-window-height"),
        "JavaPath" => Some("instance-java-executable"),
        "JvmArgs" => Some("instance-jvm-arguments"),
        "JoinServerOnLaunchAddress" => Some("instance-quick-play-server-address"),
        "GlobalDataPacksPath" => Some("instance-global-data-packs-path"),
        "CustomGLFWPath" => Some("instance-glfw-path"),
        "CustomOpenALPath" => Some("instance-openal-path"),
        "CustomSDLPath" => Some("instance-sdl-path"),
        "PreLoadCommand" => Some("instance-pre-load-command"),
        "PreLaunchCommand" => Some("instance-pre-launch-command"),
        "WrapperCommand" => Some("instance-wrapper-command"),
        "PostExitCommand" => Some("instance-post-exit-command"),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::workspace) enum Tab {
    #[default]
    Minecraft,
    Java,
}
use Tab::*;

impl Tab {
    pub(super) fn title(self) -> &'static str {
        match self {
            Minecraft => "Minecraft",
            Java => "Java",
        }
    }

    pub(super) fn matches(self, query: &str) -> bool {
        matches_label(self.title(), query)
            || GROUPS
                .iter()
                .any(|group| group.tab == self && group.matches(query))
    }
}

fn matches_label(label: &str, query: &str) -> bool {
    label.to_lowercase().contains(query) || translate(label).to_lowercase().contains(query)
}

struct Group {
    tab: Tab,
    key: Key,
    name: Key,
    hint: Key,
    fields: &'static [(Key, Key)],
}

impl Group {
    fn toggle_label(&self) -> Key {
        match self.key {
            "UseAccountForInstance" => "Use launcher account",
            "JoinServerOnLaunch" => "Enable Quick Play",
            "UseLatestMinecraftVersion" => "Update Minecraft on launch",
            "GlobalDataPacksEnabled" => "Enable global data packs",
            _ => "Override launcher settings",
        }
    }

    fn matches(&self, query: &str) -> bool {
        if matches!(query, "launch" | "advanced") {
            return matches!(
                (query, self.key),
                ("launch", "OverrideCommands") | ("advanced", "OverrideNativeWorkarounds")
            );
        }
        let aliases = match self.key {
            "OverrideJavaLocation" => "detect browse test java java test java runtime",
            "OverrideMemory" => "ram mib low memory warning java memory",
            "OverrideJavaArgs" => "jvm arguments additional arguments",
            "OverrideGameTime" => "play time",
            "JoinServerOnLaunch" => "destination multiplayer singleplayer",
            "UseLatestMinecraftVersion" => "releases include snapshots",
            "OverrideConsole" => "logging",
            "OverrideCommands" => "before loading before launch after exit command variables",
            "GlobalDataPacksEnabled" => "datapacks",
            _ => "",
        };
        aliases.contains(query)
            || matches_label(self.name, query)
            || matches_label(self.toggle_label(), query)
            || self
                .fields
                .iter()
                .any(|&(_, label)| matches_label(label, query))
    }
}

const GROUPS: &[Group] = &[
    Group {
        tab: Minecraft,
        key: "OverrideWindow",
        name: "Game Window",
        hint: "Window dimensions apply when launching into a single, unsplit tab and fit the available screen.",
        fields: &[
            ("LaunchMaximized", "Start Minecraft maximized"),
            ("MinecraftWinWidth", "Window width (pixels)"),
            ("MinecraftWinHeight", "Window height (pixels)"),
            ("CloseAfterLaunch", "Hide the launcher when the game opens"),
            (
                "QuitAfterGameStop",
                "Quit the launcher when the game closes",
            ),
        ],
    },
    Group {
        tab: Minecraft,
        key: "UseAccountForInstance",
        name: "Minecraft Account",
        hint: "",
        fields: &[("InstanceAccountId", "Set instance account")],
    },
    Group {
        tab: Minecraft,
        key: "OverrideConsole",
        name: "Console Window",
        hint: "",
        fields: &[
            ("ShowConsole", "Show the console when the game launches"),
            (
                "ShowConsoleOnError",
                "Show the console when the game crashes",
            ),
            ("AutoCloseConsole", "Hide the console when the game quits"),
            ("LogPrePostOutput", "Log command output in the console"),
        ],
    },
    Group {
        tab: Minecraft,
        key: "OverrideGameTime",
        name: "Game Time",
        hint: "",
        fields: &[
            ("ShowGameTime", "Show time spent playing instances"),
            ("RecordGameTime", "Record time spent playing instances"),
            ("CountGameTime", "Include in total play time"),
        ],
    },
    Group {
        tab: Minecraft,
        key: "JoinServerOnLaunch",
        name: "Quick Play",
        hint: "Open a world or connect to a server when the game starts.",
        fields: &[
            ("JoinServerOnLaunchAddress", "Server address"),
            ("JoinWorldOnLaunch", "World folder"),
        ],
    },
    Group {
        tab: Minecraft,
        key: "UseLatestMinecraftVersion",
        name: "Minecraft Updates",
        hint: "Updates can make existing worlds and mods incompatible.",
        fields: &[("UseLatestMinecraftVersionType", "Channel")],
    },
    Group {
        tab: Minecraft,
        key: "OverrideModDownloadLoaders",
        name: "Mod Download Filters",
        hint: "Choose which loaders to include when filtering mods.",
        fields: &[("ModDownloadLoaders", "Loaders")],
    },
    Group {
        tab: Minecraft,
        key: "GlobalDataPacksEnabled",
        name: "Global Data Packs",
        hint: "Use a folder inside this instance’s game directory. Leave empty for datapacks.",
        fields: &[("GlobalDataPacksPath", "Data pack directory")],
    },
    Group {
        tab: Minecraft,
        key: "OverrideLegacySettings",
        name: "Legacy Versions",
        hint: "",
        fields: &[("OnlineFixes", "Enable online fixes (experimental)")],
    },
    Group {
        tab: Minecraft,
        key: "OverrideNativeWorkarounds",
        name: "Native Libraries",
        hint: "Leave the path empty to use the system library.",
        fields: &[
            ("UseNativeGLFW", "Use system GLFW"),
            ("CustomGLFWPath", "GLFW path"),
            ("UseNativeOpenAL", "Use system OpenAL"),
            ("CustomOpenALPath", "OpenAL path"),
            ("UseNativeSDL", "Use system SDL"),
            ("CustomSDLPath", "SDL path"),
        ],
    },
    Group {
        tab: Minecraft,
        key: "OverridePerformance",
        name: "Performance",
        hint: "",
        fields: &[
            ("EnableFeralGamemode", "Feral GameMode"),
            ("EnableMangoHud", "MangoHud"),
            ("UseDiscreteGpu", "Use discrete GPU"),
            ("UseZink", "Use Zink"),
        ],
    },
    Group {
        tab: Minecraft,
        key: "OverrideCommands",
        name: "Custom Commands",
        hint: "Only use commands you trust. They run with your permissions.",
        fields: &[
            ("PreLoadCommand", "Pre-load command"),
            ("PreLaunchCommand", "Pre-launch command"),
            ("WrapperCommand", "Wrapper command"),
            ("PostExitCommand", "Post-exit command"),
        ],
    },
    Group {
        tab: Minecraft,
        key: "OverrideEnv",
        name: "Environment Variables",
        hint: "These values are stored in the instance configuration.",
        fields: &[("Env", "Variables")],
    },
    Group {
        tab: Java,
        key: "OverrideJavaLocation",
        name: "Java Installation",
        hint: "Choose a Java executable for this instance.",
        fields: &[
            ("JavaPath", "Java executable"),
            ("IgnoreJavaCompatibility", "Skip Java compatibility checks"),
        ],
    },
    Group {
        tab: Java,
        key: "OverrideMemory",
        name: "Memory",
        hint: "Allocate memory for this instance in MiB.",
        fields: &[
            ("MinMemAlloc", "Minimum memory usage (MiB)"),
            ("MaxMemAlloc", "Maximum memory usage (MiB)"),
            ("LowMemWarning", "Warn when there is not enough free memory"),
        ],
    },
    Group {
        tab: Java,
        key: "OverrideJavaArgs",
        name: "Java Arguments",
        hint: "Memory limits are configured separately above.",
        fields: &[("JvmArgs", "JVM arguments")],
    },
];

fn command_variables() -> Stateful<Div> {
    let title = translate("Command variables");
    let variables = [
        ("instance-command-var-name", "$INST_NAME", "Instance name"),
        (
            "instance-command-var-id",
            "$INST_ID",
            "Instance ID (its folder name)",
        ),
        (
            "instance-command-var-dir",
            "$INST_DIR",
            "Absolute path to the instance folder",
        ),
        (
            "instance-command-var-mc-dir",
            "$INST_MC_DIR",
            "Absolute path to the Minecraft game folder",
        ),
        (
            "instance-command-var-java",
            "$INST_JAVA",
            "Java executable used for launch",
        ),
        (
            "instance-command-var-java-args",
            "$INST_JAVA_ARGS",
            "Space-separated Java arguments. Arguments that contain spaces may split incorrectly.",
        ),
    ];
    div()
        .id("instance-command-variables")
        .accessibility_id("instance-command-variables")
        .role(Role::Group)
        .aria_label(title.clone())
        .flex()
        .flex_col()
        .gap_1()
        .child(title)
        .children(variables.into_iter().map(|(id, variable, description)| {
            let label = SharedString::from(format!("{variable} — {}", translate(description)));
            muted(label.clone())
                .id(id)
                .accessibility_id(id)
                .role(Role::Label)
                .aria_label(label)
        }))
}

fn input(
    label: Key,
    text: &str,
    placeholder: &str,
    id: Option<Key>,
    cx: &mut Context<Editor>,
) -> Entity<TextInput> {
    let input = cx.new(|cx| {
        let input = TextInput::new(text, placeholder, cx)
            .inset()
            .accessible_label(label);
        if let Some(id) = id {
            let input = input.accessible_id(id).accessible_label(translate(label));
            if id == "instance-env-value" {
                input.hide_accessible_value()
            } else {
                input
            }
        } else {
            input
        }
    });
    cx.observe(&input, |_, _, cx| cx.notify()).detach();
    input
}

#[derive(Default)]
pub(super) struct Settings {
    dismissed_memory: Option<crate::workspace::notification::Notification>,
    data: Snapshot,
    draft: Object,
    inputs: HashMap<Key, Entity<TextInput>>,
    env: Vec<(Entity<TextInput>, Entity<TextInput>)>,
    env_editing: Option<usize>,
    world: bool,
    java_detection: JavaDetection,
    java_download: java_download::InstanceJavaDownload,
    destinations: Vec<(String, String)>,
    destination_scroll: ScrollHandle,
    loading_destinations: Option<Task<()>>,
    destination_status: Option<String>,
    loading: bool,
    pub(super) saving: Option<async_channel::Receiver<sheep_engine::Reply<Snapshot>>>,
    pub(super) close_after_save: Option<gpui::WindowHandle<Editor>>,
    testing: bool,
    notice: Option<String>,
    error: bool,
    scroll: SectionScroll,
    pending_reveal: Option<(Tab, String)>,
    open_choice: Option<usize>,
    account_choice: Option<usize>,
    save_candidates: [Option<SaveCandidate>; 2],
}

impl Settings {
    pub(super) fn new(_: &mut Context<Editor>) -> Self {
        Self::default()
    }

    fn install(&mut self, data: Snapshot, cx: &mut Context<Editor>) {
        self.dismissed_memory = None;
        self.open_choice = None;
        self.account_choice = None;
        self.save_candidates = Default::default();
        self.draft = data.values.clone();
        self.world = data.capabilities.quick_play_singleplayer
            && data.values["JoinServerOnLaunchAddress"].as_str() == Some("")
            && data.values["JoinWorldOnLaunch"]
                .as_str()
                .is_some_and(|world| !world.is_empty());
        self.inputs.clear();
        self.close_destinations();
        for g in GROUPS {
            for &(key, label) in g.fields {
                if let Some(value) = self.draft.get(key)
                    && (value.is_number() || value.is_string())
                    && !matches!(
                        key,
                        "UseLatestMinecraftVersionType" | "InstanceAccountId" | "JoinWorldOnLaunch"
                    )
                {
                    let text = value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string());
                    self.inputs
                        .insert(key, input(label, &text, "", setting_input_id(key), cx));
                }
            }
        }
        self.reset_environment(cx);
        self.data = data;
        self.java_detection = JavaDetection::default();
        self.java_download = java_download::InstanceJavaDownload::default();
        if let Some((tab, query)) = self.pending_reveal.take() {
            self.reveal(tab, &query);
        }
    }

    fn reset_environment(&mut self, cx: &mut Context<Editor>) {
        self.env.clear();
        self.env_editing = None;
        if let Some(env) = self.draft.get("Env").and_then(Value::as_object) {
            for (key, value) in env {
                self.env.push((
                    input("Name", key, "Name", Some("instance-env-name"), cx),
                    input(
                        "Value",
                        value.as_str().unwrap_or(""),
                        "Value",
                        Some("instance-env-value"),
                        cx,
                    ),
                ));
            }
        }
    }

    fn world_supported(&self) -> bool {
        self.data.capabilities.quick_play_singleplayer
    }

    fn close_destinations(&mut self) {
        self.destinations.clear();
        self.destination_scroll = ScrollHandle::new();
        self.loading_destinations = None;
        self.destination_status = None;
    }

    fn visible_groups(&self, tab: Tab) -> impl Iterator<Item = &'static Group> {
        GROUPS.iter().filter(move |g| {
            g.tab == tab
                && (g.key != "OverridePerformance" || self.data.capabilities.performance)
                && (g.key != "UseAccountForInstance" || self.data.capabilities.account_selection)
        })
    }

    fn reveal(&mut self, tab: Tab, query: &str) {
        let section = self
            .visible_groups(tab)
            .position(|group| group.matches(query));
        if let Some(index) = section {
            self.scroll
                .jump_to(index + usize::from(tab == Tab::Minecraft));
        }
    }

    fn enabled(&self, key: Key) -> bool {
        self.draft.get(key).and_then(Value::as_bool) == Some(true)
    }

    fn value(&self, key: Key, label: Key, cx: &Context<Editor>) -> Result<Value, String> {
        if key == "Env" {
            let mut map = Object::new();
            for (name, value) in &self.env {
                let k = name.read(cx).value().trim();
                let v = value.read(cx).value();
                if k.is_empty() && v.is_empty() {
                    continue;
                }
                if k.is_empty() || k.contains('=') || map.insert(k.into(), json!(v)).is_some() {
                    return Err("Each environment variable needs a unique name without '='.".into());
                }
            }
            return Ok(Value::Object(map));
        }
        if (key == "JoinWorldOnLaunch" && !self.world)
            || (key == "JoinServerOnLaunchAddress" && self.world)
        {
            return Ok(json!(""));
        }
        if let Some(field) = self.inputs.get(key) {
            let text = field.read(cx).value();
            if self.data.values[key].is_number() {
                return text
                    .trim()
                    .parse::<u32>()
                    .map(|n| json!(n))
                    .map_err(|_| format!("{label} must be a whole number."));
            }
            return Ok(json!(text));
        }
        Ok(self.draft[key].clone())
    }

    fn changes(&self, tab: Option<Tab>, cx: &Context<Editor>) -> Result<Object, String> {
        let mut delta = Object::new();
        for g in GROUPS.iter().filter(|g| tab.is_none_or(|tab| g.tab == tab)) {
            let Some(flag) = self.draft.get(g.key) else {
                continue;
            };
            if g.key == "JoinServerOnLaunch" && self.enabled(g.key) {
                let destination = if self.world {
                    self.draft["JoinWorldOnLaunch"].as_str().unwrap_or_default()
                } else {
                    self.inputs["JoinServerOnLaunchAddress"].read(cx).value()
                };
                if destination.trim().is_empty() {
                    continue;
                }
            }
            let toggled = flag != &self.data.values[g.key];
            if toggled {
                delta.insert(g.key.into(), flag.clone());
            }
            if !self.enabled(g.key) {
                continue;
            }
            for &(key, label) in g.fields {
                if !self.data.values.contains_key(key)
                    || (key == "JoinWorldOnLaunch" && !self.world_supported())
                {
                    continue;
                }
                let value = self.value(key, label, cx)?;
                if toggled || value != self.data.values[key] {
                    delta.insert(key.into(), value);
                }
            }
        }
        Ok(delta)
    }

    pub(super) fn dirty(&self, cx: &Context<Editor>) -> bool {
        !self
            .changes(None, cx)
            .is_ok_and(|changes| changes.is_empty())
    }

    fn message(&mut self, msg: impl Into<String>, error: bool) {
        self.notice = Some(msg.into());
        self.error = error;
    }

    fn memory_notice(
        &self,
        cx: &Context<Editor>,
    ) -> Option<crate::workspace::notification::Notification> {
        let read = |key| {
            self.inputs
                .get(key)?
                .read(cx)
                .value()
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|value| (8..=1_048_576).contains(value))
        };
        let maximum = read("MaxMemAlloc")?;
        let total = self.data.system_memory_mib;
        let (id, label) = if total > 0 && maximum >= total {
            (
                "instance-memory-at-capacity",
                "Maximum memory allocation meets or exceeds your system memory capacity.",
            )
        } else if total > 0 && maximum * 10 > total.saturating_mul(9) {
            (
                "instance-memory-near-capacity",
                "Maximum memory allocation is close to your system memory capacity.",
            )
        } else if maximum < read("MinMemAlloc")? {
            (
                "instance-memory-reversed",
                "Maximum memory is below minimum memory.",
            )
        } else {
            return None;
        };
        Some(crate::workspace::notification::Notification::status(
            id,
            translate(label),
        ))
    }
}

impl Editor {
    pub(super) fn reset_settings_scroll(&mut self) {
        self.settings.open_choice = None;
        self.settings.account_choice = None;
        self.settings.scroll = SectionScroll::default();
        self.settings.pending_reveal = None;
    }

    pub(super) fn reveal_setting(&mut self, tab: Tab, query: &str) {
        self.reset_settings_scroll();
        if matches_label(tab.title(), query) {
            return;
        }
        if self.settings.loading || self.settings.data.values.is_empty() {
            self.settings.pending_reveal = Some((tab, query.to_owned()));
        }
        if !self.settings.data.values.is_empty() {
            self.settings.reveal(tab, query);
        }
    }

    pub(super) fn load_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings.loading
            || self.settings.saving.is_some()
            || self.settings.java_download.installing()
            || self.settings.dirty(cx)
        {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        self.settings.loading = true;
        self.settings.notice = None;
        cx.spawn(async move |view, cx| {
            let result = backend.run(Backend::instances_settings, ()).await;
            let _ = view.update(cx, |e, cx| {
                e.settings.loading = false;
                if e.backend.as_ref().is_some_and(|b| Arc::ptr_eq(b, &backend)) {
                    match result {
                        Ok(data) => {
                            e.settings.install(data, cx);
                            if e.page == Page::JavaDownload {
                                e.open_instance_java_catalog(cx);
                            }
                        }
                        Err(error) => e.settings.message(error, true),
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn tab_edit_in_progress(&self, tab: Tab, cx: &Context<Self>) -> bool {
        (tab == Minecraft && self.settings.env_editing.is_some())
            || GROUPS
                .iter()
                .filter(|group| group.tab == tab)
                .flat_map(|group| group.fields)
                .any(|(key, _)| {
                    self.settings
                        .inputs
                        .get(key)
                        .is_some_and(|input| input.read(cx).is_composing())
                })
    }

    pub(super) fn finish_instance_edits(&mut self, cx: &mut Context<Self>) {
        if let Some(reply) = self.details.saving.take() {
            let _ = reply.recv_blocking();
        }
        if let Some(reply) = self.settings.saving.take()
            && let Ok(Ok(data)) = reply.recv_blocking()
        {
            self.settings.data = data;
        }
        if self.content.launcher_logs || self.settings_locked() {
            return;
        }
        let Some(backend) = self.backend.as_ref() else {
            return;
        };
        for tab in [Minecraft, Java] {
            if self.tab_edit_in_progress(tab, cx) {
                continue;
            }
            if let Ok(changes) = self.settings.changes(Some(tab), cx)
                && !changes.is_empty()
            {
                let _ = backend.instances_settings_update(changes);
            }
        }
    }

    pub(super) fn autosave_instance_settings(
        &mut self,
        flush: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.settings_locked() {
            return false;
        }
        for (index, tab) in [Minecraft, Java].into_iter().enumerate() {
            if self.tab_edit_in_progress(tab, cx) {
                continue;
            }
            let changes = self.settings.changes(Some(tab), cx);
            let candidate = &mut self.settings.save_candidates[index];
            if changes.as_ref().is_ok_and(Object::is_empty) {
                *candidate = None;
                continue;
            }
            if let Some(previous) = candidate
                && previous.changes == changes
            {
                if previous.attempted {
                    continue;
                }
            } else if !flush {
                *candidate = Some(SaveCandidate {
                    changes,
                    attempted: false,
                });
                continue;
            }
            *candidate = Some(SaveCandidate {
                changes: changes.clone(),
                attempted: true,
            });
            self.apply_settings_changes(false, changes, cx);
            if self.settings.saving.is_some() {
                return true;
            }
        }
        false
    }

    fn test_instance_java(&mut self, cx: &mut Context<Self>) {
        self.apply_settings_changes(true, self.settings.changes(Some(Java), cx), cx);
    }

    fn apply_settings_changes(
        &mut self,
        test: bool,
        changes: Result<Object, String>,
        cx: &mut Context<Self>,
    ) {
        if self.settings_locked() {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let changes = match changes {
            Ok(changes) => changes,
            Err(error) => {
                self.settings.message(error, true);
                cx.notify();
                return;
            }
        };
        if !test && changes.is_empty() {
            return;
        }
        self.settings.notice = None;
        if test {
            self.settings.testing = true;
            cx.spawn(async move |view, cx| {
                let result = backend.run(Backend::java_test, changes).await;
                let _ = view.update(cx, |e, cx| {
                    e.settings.testing = false;
                    match result {
                        Ok(data) => {
                            let text =
                                [data.vendor, data.version, data.architecture, data.warnings]
                                    .into_iter()
                                    .filter(|s| !s.is_empty())
                                    .collect::<Vec<_>>()
                                    .join(" · ");
                            e.settings
                                .message(format!("Java test passed · {text}"), false);
                        }
                        Err(error) => e.settings.message(error, true),
                    }
                    cx.notify();
                });
            })
            .detach();
            cx.notify();
            return;
        }
        let reply = match backend.queue(Backend::instances_settings_update, changes.clone()) {
            Ok(reply) => reply,
            Err(error) => {
                self.settings.message(error, true);
                cx.notify();
                return;
            }
        };
        self.settings.saving = Some(reply.clone());
        cx.spawn(async move |view, cx| {
            let result = reply.recv().await.unwrap_or_else(|_| {
                Err("The launcher stopped before returning instance settings.".into())
            });
            let _ = view.update(cx, |e, cx| {
                e.settings.saving = None;
                let mut saved = false;
                match result {
                    Ok(data) => {
                        let was_enabled = e.instance.global_data_packs_enabled;
                        e.instance.global_data_packs_enabled =
                            data.values["GlobalDataPacksEnabled"] == true;
                        for (key, label) in GROUPS.iter().flat_map(|group| {
                            std::iter::once((group.key, group.name))
                                .chain(group.fields.iter().copied())
                        }) {
                            let Some(expected) =
                                changes.get(key).or_else(|| e.settings.data.values.get(key))
                            else {
                                continue;
                            };
                            let Some(value) = data.values.get(key) else {
                                continue;
                            };
                            let inherited = GROUPS.iter().any(|group| {
                                group.tab == Minecraft
                                    && changes.get(group.key) == Some(&Value::Bool(false))
                                    && group.fields.iter().any(|&(field, _)| field == key)
                            });
                            if !inherited
                                && !e
                                    .settings
                                    .value(key, label, cx)
                                    .is_ok_and(|current| current == *expected)
                            {
                                continue;
                            }
                            e.settings.draft.insert(key.into(), value.clone());
                            if inherited && key == "Env" {
                                e.settings.reset_environment(cx);
                            }
                            if let Some(input) = e.settings.inputs.get(key) {
                                let text = value
                                    .as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| value.to_string());
                                if input.read(cx).value() != text {
                                    input.update(cx, |input, cx| input.set_value(text, cx));
                                }
                            }
                        }
                        e.settings.data = data;
                        saved = true;
                        if was_enabled && !e.instance.global_data_packs_enabled {
                            e.hide_global_data_packs(cx);
                        }
                        e.rediscover(cx);
                    }
                    Err(error) => e.settings.message(error, true),
                }
                if let Some(window) = e.settings.close_after_save.take()
                    && saved
                {
                    cx.defer(move |cx| {
                        let _ = window.update(cx, |editor, window, cx| {
                            if editor.try_close(window, cx) {
                                window.remove_window();
                            }
                        });
                    });
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn pick_setting_path(&self, key: Key, cx: &mut Context<Self>) {
        let folder = key == "GlobalDataPacksPath";
        let request = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |e, cx| {
            let result = request.await;
            let _ = e.update(cx, |e, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first()
                            && let Some(input) = e.settings.inputs.get(key)
                        {
                            let path=if folder {
                                match path.strip_prefix(&e.instance.game_root) {
                                    Ok(relative) if relative.components().next().is_some()=>relative,
                                    _=>{
                                        e.settings.message("Choose a folder inside this instance’s game directory.",true);
                                        cx.notify();
                                        return;
                                    }
                                }
                            }else{path.as_path()};
                            input.update(cx, |i, cx| i.set_value(path.display().to_string(), cx));
                        }
                    }
                    Ok(Err(error)) => e.settings.message(error.to_string(), true),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn pick_destination(&mut self, cx: &mut Context<Self>) {
        if !self.setting_enabled("JoinServerOnLaunchAddress")
            || self.settings.loading_destinations.is_some()
        {
            return;
        }
        if !self.settings.destinations.is_empty() {
            self.settings.close_destinations();
            cx.notify();
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let world = self.settings.world;
        self.settings.destination_status = None;
        self.settings.notice = None;
        self.settings.loading_destinations = Some(cx.spawn(async move |view, cx| {
            let result = if world {
                backend
                    .run(
                        Backend::list_content,
                        sheep_engine::content::ContentFolder::Worlds,
                    )
                    .await
                    .map(|data| {
                        data.items
                            .into_iter()
                            .map(|entry| (entry.name, entry.id))
                            .collect::<Vec<_>>()
                    })
            } else {
                backend.run(Backend::list_servers, ()).await.map(|list| {
                    list.items
                        .into_iter()
                        .map(|entry| (entry.name, entry.address))
                        .collect()
                })
            };
            let _ = view.update(cx, |editor, cx| {
                let settings = &mut editor.settings;
                settings.loading_destinations = None;
                match result {
                    Ok(data) => {
                        settings.destinations = data;
                        if settings.destinations.is_empty() {
                            let message = if world {
                                "No saved worlds in this instance."
                            } else {
                                "No saved servers in this instance."
                            };
                            settings.message(translate(message).to_string(), false);
                        }
                    }
                    Err(error) => settings.destination_status = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn choose_destination(&mut self, key: Key, value: &str, cx: &mut Context<Self>) {
        if self.settings_locked()
            || !self.settings.enabled("JoinServerOnLaunch")
            || self.settings.world != (key == "JoinWorldOnLaunch")
        {
            return;
        }
        if key == "JoinWorldOnLaunch" {
            self.settings.draft.insert(key.into(), json!(value));
        } else {
            self.settings.inputs[key].update(cx, |input, cx| input.set_value(value.to_owned(), cx));
        }
        self.settings.close_destinations();
        self.settings.save_candidates[0] = None;
        self.settings.notice = None;
        cx.notify();
    }

    fn quick_play_picker(&self, key: Key, cx: &Context<Self>) -> Div {
        let s = &self.settings;
        let world = key == "JoinWorldOnLaunch";
        let loading = s.loading_destinations.is_some();
        let enabled = self.setting_enabled(key) && !loading;
        let id = if world {
            "instance-quick-play-choose-world"
        } else {
            "instance-quick-play-choose-server"
        };
        let label = if world {
            "Choose World"
        } else {
            "Choose Server"
        };
        let editor = cx.weak_entity();
        let selected = if world {
            s.draft[key].as_str().unwrap_or("")
        } else {
            s.inputs[key].read(cx).value()
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .w(relative(0.60))
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(if world {
                        div()
                            .id("instance-quick-play-selected-world")
                            .accessibility_id("instance-quick-play-selected-world")
                            .role(Role::Label)
                            .aria_label(translate("World folder"))
                            .aria_value(selected.to_owned())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(!enabled, |label| label.opacity(theme::DISABLED_OPACITY))
                            .child(if selected.is_empty() {
                                translate("No world selected")
                            } else {
                                SharedString::from(selected.to_owned())
                            })
                            .into_any_element()
                    } else {
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.settings_text_input(
                                key,
                                "Server address",
                                &s.inputs[key],
                                cx,
                            ))
                            .into_any_element()
                    })
                    .child(
                        button(id, label, enabled)
                            .accessibility_id(id)
                            .aria_expanded(!s.destinations.is_empty())
                            .when(!enabled, crate::workspace::view::disabled_control)
                            .when(enabled, |button| {
                                button
                                    .on_click(cx.listener(|e, _, _, cx| e.pick_destination(cx)))
                                    .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                                        let _ = editor.update(cx, Editor::pick_destination);
                                    })
                            }),
                    ),
            )
            .children(
                if loading {
                    Some(translate("Loading saved destinations…").to_string())
                } else {
                    s.destination_status.clone()
                }
                .map(|status| {
                    div()
                        .id("instance-quick-play-destination-status")
                        .accessibility_id("instance-quick-play-destination-status")
                        .role(Role::Status)
                        .aria_label(status.clone())
                        .child(status)
                }),
            )
            .when(!s.destinations.is_empty(), |picker| {
                picker.child(
                    Axis::Vertical
                        .region(
                            "instance-quick-play-destination-list",
                            &s.destination_scroll,
                        )
                        .accessibility_id("instance-quick-play-destination-list")
                        .role(Role::ListBox)
                        .aria_label(translate(if world {
                            "Saved worlds"
                        } else {
                            "Saved servers"
                        }))
                        .max_h(px(168.))
                        .on_scroll(Axis::Vertical.contain_scroll(&s.destination_scroll))
                        .children(s.destinations.iter().enumerate().map(
                            |(index, (name, value))| {
                                let id = SharedString::from(format!(
                                    "instance-quick-play-destination-{index}"
                                ));
                                let label = if world || name == value {
                                    value.clone()
                                } else {
                                    format!("{name} · {value}")
                                };
                                let selected = selected == value;
                                let value = value.clone();
                                let action = move |e: &mut Self, cx: &mut Context<Self>| {
                                    e.choose_destination(key, &value, cx);
                                };
                                let click = action.clone();
                                let editor = cx.weak_entity();
                                button(id.clone(), label.clone(), enabled)
                                    .accessibility_id(id)
                                    .aria_label(label)
                                    .role(Role::ListBoxOption)
                                    .aria_selected(selected)
                                    .when(selected, |choice| {
                                        choice
                                            .bg(color("window.selection"))
                                            .border_color(color("window.accent"))
                                    })
                                    .when(!enabled, crate::workspace::view::disabled_control)
                                    .when(enabled, |choice| {
                                        choice
                                            .on_click(cx.listener(move |e, _, _, cx| click(e, cx)))
                                            .on_a11y_action(
                                                AccessibleAction::Click,
                                                move |_, _, cx| {
                                                    let _ =
                                                        editor.update(cx, |e, cx| action(e, cx));
                                                },
                                            )
                                    })
                            },
                        )),
                )
            })
    }

    pub(super) fn installing_instance_java(&self) -> bool {
        self.settings.java_download.installing()
    }

    fn settings_locked(&self) -> bool {
        !self.editable()
            || self.settings.loading
            || self.settings.saving.is_some()
            || self.settings.testing
            || self.settings.java_download.installing()
    }

    fn setting_enabled(&self, key: Key) -> bool {
        let s = &self.settings;
        if self.settings_locked()
            || GROUPS.iter().any(|group| {
                !s.enabled(group.key) && group.fields.iter().any(|&(field, _)| field == key)
            })
        {
            return false;
        }
        match key {
            "CustomGLFWPath" => s.enabled("UseNativeGLFW"),
            "CustomOpenALPath" => s.enabled("UseNativeOpenAL"),
            "CustomSDLPath" => s.enabled("UseNativeSDL"),
            _ => true,
        }
    }

    fn setting_switch(&self, key: Key, label: Key, cx: &Context<Self>) -> Stateful<Div> {
        let on = self.settings.enabled(key);
        let (id, accessible_label) = match key {
            "OverrideMemory" => (Some("instance-memory-override"), label),
            "JoinServerOnLaunch" => (Some("instance-quick-play-enable"), label),
            "LowMemWarning" => (Some("instance-memory-low-warning"), label),
            "LaunchMaximized" => (Some("instance-window-maximized"), label),
            "OverrideJavaLocation" => (
                Some("instance-java-override"),
                "Override launcher Java installation",
            ),
            "OverrideWindow" => (
                Some("instance-window-override"),
                "Override launcher game window settings",
            ),
            "CloseAfterLaunch" => (Some("instance-hide-launcher"), label),
            "GlobalDataPacksEnabled" => (Some("instance-global-data-packs"), label),
            _ => (None, label),
        };
        let enabled = self.setting_enabled(key);
        let control = shell::launcher_toggle(key, translate(accessible_label), on, enabled);
        let toggle = move |editor: &mut Self, cx: &mut Context<Self>| {
            if !editor.setting_enabled(key) {
                return;
            }
            let on = editor.settings.enabled(key);
            editor.settings.draft.insert(key.into(), json!(!on));
            if key == "OverrideJavaLocation" {
                editor.settings.java_detection = JavaDetection::default();
                editor.settings.java_download = java_download::InstanceJavaDownload::default();
            }
            if key == "JoinServerOnLaunch" {
                editor.settings.close_destinations();
            }
            if key == "UseLatestMinecraftVersion" {
                editor.settings.open_choice = None;
            }
            if key == "OverrideEnv" && on {
                editor.settings.env_editing = None;
            }
            editor.settings.notice = None;
            cx.notify();
        };
        let control = control.accessibility_id(id.unwrap_or(key));
        if !enabled {
            return crate::workspace::view::disabled_control(control.tab_stop(false));
        }
        let editor = cx.weak_entity();
        control
            .on_click(cx.listener(move |editor, _, _, cx| toggle(editor, cx)))
            .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                let _ = editor.update(cx, toggle);
            })
    }

    fn setting_choice(
        &self,
        id: Key,
        label: Key,
        current: Key,
        options: &'static [(Key, Key)],
        select: fn(&mut Self, Key),
        cx: &Context<Self>,
    ) -> Div {
        use crate::workspace::view::add::{dropdown_menu, dropdown_trigger, menu_choice};

        let selected = options.iter().position(|&(value, _)| value == current);
        let value = selected.map_or(current, |index| options[index].1);
        let enabled = self.setting_enabled(id);
        let highlighted = self.settings.open_choice.filter(|_| enabled);
        let open = highlighted.is_some();
        let trigger = shell::dropdown_action(
            dropdown_trigger(id, translate(label), translate(value), open)
                .w(px(225.))
                .when(!enabled, |trigger| trigger.opacity(theme::DISABLED_OPACITY)),
            id,
            enabled,
            open,
            cx,
            move |editor, _, cx| {
                editor.settings.open_choice = if editor.settings.open_choice.is_some() {
                    None
                } else {
                    Some(selected.unwrap_or(0))
                };
                cx.notify();
            },
        )
        .on_key_down(
            cx.listener(move |editor, event: &gpui::KeyDownEvent, _, cx| {
                let Some(index) = highlighted else { return };
                editor.settings.open_choice = match event.keystroke.key.as_str() {
                    "escape" => None,
                    "up" => Some((index + options.len() - 1) % options.len()),
                    "down" => Some((index + 1) % options.len()),
                    "enter" | "return" | "space" => {
                        select(editor, options[index].0);
                        None
                    }
                    _ => return,
                };
                cx.stop_propagation();
                cx.notify();
            }),
        );
        let menu = highlighted.map(|highlighted| {
            div().child(
                div()
                    .id(format!("{id}-options"))
                    .accessibility_id(format!("{id}-options"))
                    .role(Role::RadioGroup)
                    .aria_label(translate(label))
                    .flex()
                    .flex_col()
                    .children(options.iter().enumerate().map(|(index, &(value, name))| {
                        let row_id = format!("{id}/{value}");
                        let row =
                            menu_choice(row_id.clone(), translate(name), Some(index) == selected)
                                .when(index == highlighted && Some(index) != selected, |row| {
                                    row.bg(color("window.hover"))
                                });
                        shell::dropdown_action(
                            row,
                            row_id,
                            true,
                            false,
                            cx,
                            move |editor, _, cx| {
                                editor.settings.open_choice = None;
                                select(editor, value);
                                cx.notify();
                            },
                        )
                    })),
            )
        });
        dropdown_menu(trigger, menu, 225., cx, |editor, cx| {
            editor.settings.open_choice = None;
            cx.notify();
        })
    }

    fn clear_environment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_locked()
            || self.settings.env.is_empty()
            || self.settings.draft["OverrideEnv"] != true
        {
            return;
        }
        window.focus(&self.focus, cx);
        self.settings.env.clear();
        self.settings.env_editing = None;
        self.settings.notice = None;
        cx.notify();
    }

    fn finish_environment_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.env_editing = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn env_rows(&self, cx: &Context<Self>) -> Div {
        let enabled = self.setting_enabled("Env");
        let can_clear = enabled && !self.settings.env.is_empty();
        let rows = self
            .settings
            .env
            .iter()
            .enumerate()
            .map(|(i, (name, value))| {
                use preferences_shell::EnvironmentAction::{Edit, Remove, Save};
                let active = enabled && self.settings.env_editing == Some(i);
                let edit_id = SharedString::from(if active {
                    format!("instance-env-save/{i}")
                } else {
                    format!("instance-env-edit/{i}")
                });
                let remove_id = SharedString::from(format!("instance-env-remove/{i}"));
                let focus = name.clone();
                let actions = div()
                    .flex()
                    .gap_1()
                    .child(preferences_shell::action(
                        preferences_shell::environment_icon(
                            edit_id.clone(),
                            if active { Save } else { Edit },
                            enabled,
                        ),
                        edit_id,
                        enabled,
                        cx,
                        move |editor, window, cx| {
                            if active {
                                editor.finish_environment_edit(window, cx);
                            } else {
                                editor.settings.env_editing = Some(i);
                                window.focus(&focus.read(cx).focus_handle(), cx);
                                cx.notify();
                            }
                        },
                    ))
                    .child(preferences_shell::action(
                        preferences_shell::environment_icon(remove_id.clone(), Remove, enabled),
                        remove_id,
                        enabled,
                        cx,
                        move |editor, window, cx| {
                            if editor.settings.env_editing == Some(i) {
                                window.focus(&editor.focus, cx);
                            }
                            editor.settings.env.remove(i);
                            editor.settings.env_editing =
                                editor.settings.env_editing.and_then(|index| {
                                    (index != i).then(|| index - usize::from(index > i))
                                });
                            cx.notify();
                        },
                    ));
                if active {
                    return preferences_shell::environment_row(
                        name.clone(),
                        value.clone(),
                        actions,
                    )
                    .on_key_down(cx.listener(
                        |editor, event: &gpui::KeyDownEvent, window, cx| {
                            if matches!(event.keystroke.key.as_str(), "enter" | "return") {
                                editor.finish_environment_edit(window, cx);
                                cx.stop_propagation();
                            }
                        },
                    ));
                }
                preferences_shell::environment_row(
                    preferences_shell::environment_cell(name.read(cx).value().to_owned()),
                    preferences_shell::environment_cell(preferences_shell::environment_value(
                        format!("instance-env-row-value/{i}"),
                        value.read(cx).value().to_owned(),
                    )),
                    actions,
                )
            });
        let actions = div()
            .flex()
            .justify_end()
            .gap_2()
            .child(preferences_shell::action(
                button("env-add", "Add Variable", enabled),
                "instance-environment-add",
                enabled,
                cx,
                Self::add_environment_variable,
            ))
            .child(preferences_shell::action(
                button("env-clear", "Clear All", can_clear),
                "instance-environment-clear",
                can_clear,
                cx,
                Self::clear_environment,
            ));
        let empty = self.settings.env.is_empty().then(|| {
            preferences_shell::empty_environment_row(
                "instance-env-edit-empty",
                enabled,
                cx,
                Self::add_environment_variable,
            )
        });
        preferences_shell::environment_table(
            "instance-env",
            cx,
            "Value",
            actions,
            None,
            rows.chain(empty),
        )
        .w_full()
    }

    fn add_environment_variable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = input("Name", "", "Name", Some("instance-env-name"), cx);
        let value = input("Value", "", "Value", Some("instance-env-value"), cx);
        window.focus(&name.read(cx).focus_handle(), cx);
        self.settings.env_editing = Some(self.settings.env.len());
        self.settings.env.push((name, value));
        cx.notify();
    }

    fn settings_text_input(
        &self,
        key: Key,
        label: Key,
        field: &Entity<TextInput>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(id) = setting_input_id(key).filter(|_| !self.setting_enabled(key)) else {
            return field.clone().into_any_element();
        };
        let value = field.read(cx).value().to_owned();
        crate::workspace::view::disabled_control(
            preferences_shell::environment_cell(value.clone())
                .opacity(theme::DISABLED_OPACITY)
                .id(id)
                .accessibility_id(id)
                .role(Role::TextInput)
                .aria_label(translate(label))
                .aria_value(value),
        )
        .into_any_element()
    }

    fn setting_field(&self, key: Key, label: Key, cx: &Context<Self>) -> Div {
        let s = &self.settings;
        let enabled = self.setting_enabled(key);
        let row = setting_row().child(
            div()
                .min_w_0()
                .when(!enabled, |label| label.opacity(theme::DISABLED_OPACITY))
                .child(translate(label)),
        );
        match key {
            "Env" => self.env_rows(cx),
            "JoinWorldOnLaunch" | "JoinServerOnLaunchAddress" => {
                row.child(self.quick_play_picker(key, cx))
            }
            "ModDownloadLoaders" => div().flex().flex_wrap().gap_2().children(
                s.data
                    .mod_loaders
                    .iter()
                    .enumerate()
                    .map(|(index, &(id, label))| {
                        let selected = s.draft[key]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|v| v == id));
                        let control_id = format!("instance-loader-filter/{index}");
                        preferences_shell::action(
                            button(control_id.clone(), label, enabled)
                                .role(Role::CheckBox)
                                .aria_toggled(if selected {
                                    Toggled::True
                                } else {
                                    Toggled::False
                                })
                                .when(selected, |b| {
                                    b.bg(color("window.selection"))
                                        .border_color(color("window.accent"))
                                }),
                            control_id,
                            enabled,
                            cx,
                            move |e, _, cx| {
                                if e.setting_enabled(key)
                                    && let Some(choices) =
                                        e.settings.draft.get_mut(key).and_then(Value::as_array_mut)
                                {
                                    if selected {
                                        choices.retain(|v| v != id)
                                    } else {
                                        choices.push(json!(id))
                                    }
                                }
                                cx.notify();
                            },
                        )
                    }),
            ),
            "UseLatestMinecraftVersionType" => row.child(self.setting_choice(
                key,
                label,
                if s.draft[key] == "release" {
                    "release"
                } else {
                    "any"
                },
                &[("release", "Releases"), ("any", "Include snapshots")],
                |editor, value| {
                    editor
                        .settings
                        .draft
                        .insert("UseLatestMinecraftVersionType".into(), json!(value));
                },
                cx,
            )),
            "MinecraftWinWidth" | "MinecraftWinHeight" => {
                let Some(field) = s.inputs.get(key) else {
                    return div();
                };
                let fallback = s.draft[key].to_string();
                row.child(
                    crate::workspace::preferences::shell::NumberStepper {
                        id: setting_input_id(key).expect("window dimension input ID"),
                        label,
                        value: field.read(cx).value(),
                        fallback: s.draft[key].as_str().unwrap_or(&fallback),
                        bounds: crate::workspace::preferences::shell::WINDOW_DIMENSION_BOUNDS,
                        step: 1,
                        editable: enabled,
                    }
                    .render(
                        self.settings_text_input(key, label, field, cx),
                        cx,
                        move |editor, value, cx| {
                            if editor.setting_enabled(key) {
                                editor.settings.inputs[key]
                                    .update(cx, |input, cx| input.set_value(value.to_string(), cx));
                            }
                        },
                    ),
                )
            }
            _ if s.draft[key].is_boolean() => row.child(self.setting_switch(key, label, cx)),
            _ => {
                let Some(field) = s.inputs.get(key) else {
                    return div();
                };
                let field = self.settings_text_input(key, label, field, cx);
                let browse = key.ends_with("Path");
                let runtime = key == "JavaPath";
                let control = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w(relative(0.60))
                    .min_w_0()
                    .child(div().min_w_0().flex_1().child(field))
                    .when(runtime, |r| {
                        r.child(self.detect_java_button(cx))
                            .child(Self::java_action(
                                "instance-java-browse",
                                "Browse…",
                                !self.settings_locked(),
                                |editor, cx| editor.pick_setting_path("JavaPath", cx),
                                cx,
                            ))
                    })
                    .when(browse && !runtime, |r| {
                        let id = SharedString::from(format!("pick-{key}"));
                        r.child(preferences_shell::action(
                            button(id.clone(), "Browse…", enabled),
                            id,
                            enabled,
                            cx,
                            move |e, _, cx| e.pick_setting_path(key, cx),
                        ))
                    });
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(row.child(control))
                    .when(runtime, |d| d.child(self.java_detection_panel(cx)))
                    .when(runtime && s.data.capabilities.java_downloader, |d| {
                        d.child(self.java_download_row(cx))
                    })
            }
        }
    }

    fn account_settings(&self, cx: &Context<Self>) -> Div {
        use crate::workspace::view::add::{
            dropdown_menu, dropdown_trigger_content, menu_choice_content,
        };

        let settings = &self.settings;
        let enabled = !self.settings_locked();
        let pinned = settings
            .enabled("UseAccountForInstance")
            .then(|| settings.draft["InstanceAccountId"].as_str().unwrap_or(""));
        let selected = match pinned {
            None => Some(0),
            Some(id) => settings
                .data
                .accounts
                .iter()
                .position(|account| account.id == id)
                .map(|index| index + 1),
        };
        let unavailable = selected.is_none();
        let home = self.home.read(cx).ok();
        let active = home.and_then(|workspace| workspace.active_account());
        let profiles = home.map_or(&[][..], |workspace| workspace.profiles());
        let default_label = translate("Use launcher account");
        let default_name = active.map(crate::backend::Account::display_name);
        let default_value: SharedString = default_name.as_ref().map_or_else(
            || default_label.clone(),
            |name| format!("{default_label} ({name})").into(),
        );
        let avatar = |account: Option<&crate::backend::Account>| {
            account
                .and_then(|account| account.face())
                .map_or_else(
                    || crate::icons::inherited_glyph("noaccount"),
                    |face| div().child(gpui::img(face).size_full()),
                )
                .size(px(16.))
                .rounded(px(3.))
                .overflow_hidden()
                .flex_none()
        };
        let account_value = |account: &SavedProfile| {
            let profile = profiles.iter().find(|profile| profile.id == account.id);
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(avatar(profile))
                .child(div().min_w_0().truncate().child(account.name.clone()))
        };
        let default_content = || {
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_1()
                .child(default_label.clone())
                .when_some(default_name.clone(), |row, name| {
                    row.child("(")
                        .child(avatar(active))
                        .child(div().min_w_0().truncate().child(format!("{name})")))
                })
        };
        let (value, contents) = match selected {
            Some(0) => (default_value.clone(), default_content()),
            Some(index) => {
                let account = &settings.data.accounts[index - 1];
                (account.name.clone().into(), account_value(account))
            }
            None => (
                translate("Unavailable account"),
                div().child(translate("Unavailable account")),
            ),
        };
        let count = settings.data.accounts.len() + 1;
        let highlighted = settings
            .account_choice
            .filter(|_| enabled)
            .map(|index| index.min(count - 1));
        let open = highlighted.is_some();
        let id = "instance-account-selection";
        let title = translate("Set instance account");
        let trigger = shell::dropdown_action(
            dropdown_trigger_content(id, title.clone(), value, open, contents)
                .w(px(330.))
                .max_w_full()
                .when(!enabled, |row| row.opacity(theme::DISABLED_OPACITY)),
            id,
            enabled,
            open,
            cx,
            move |editor, _, cx| {
                editor.settings.account_choice = if open {
                    None
                } else {
                    Some(selected.unwrap_or(0))
                };
                cx.notify();
            },
        )
        .on_key_down(
            cx.listener(move |editor, event: &gpui::KeyDownEvent, window, cx| {
                let Some(index) = highlighted else { return };
                editor.settings.account_choice = match event.keystroke.key.as_str() {
                    "escape" => None,
                    "up" => Some((index + count - 1) % count),
                    "down" => Some((index + 1) % count),
                    "enter" | "return" | "space" => {
                        let account = index
                            .checked_sub(1)
                            .and_then(|index| editor.settings.data.accounts.get(index))
                            .map(|account| account.id.clone());
                        editor.select_instance_account(account, cx);
                        None
                    }
                    _ => return,
                };
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }),
        );
        let menu =
            highlighted.map(|highlighted| {
                let option = |index, id: String, label, contents, account: Option<String>| {
                    let checked = selected == Some(index);
                    let row = menu_choice_content(id.clone(), label, checked, contents)
                        .when(!checked && highlighted == index, |row| {
                            row.bg(color("window.hover"))
                        });
                    shell::dropdown_action(row, id, true, false, cx, move |editor, _, cx| {
                        editor.select_instance_account(account.clone(), cx);
                    })
                };
                div().child(
                    div()
                        .id("instance-account-options")
                        .accessibility_id("instance-account-options")
                        .role(Role::RadioGroup)
                        .aria_label(title)
                        .flex()
                        .flex_col()
                        .child(option(
                            0,
                            "instance-account-default".into(),
                            default_value.clone(),
                            default_content(),
                            None,
                        ))
                        .children(settings.data.accounts.iter().enumerate().map(
                            |(index, account)| {
                                option(
                                    index + 1,
                                    format!("instance-account-profile/{index}"),
                                    account.name.clone().into(),
                                    account_value(account),
                                    Some(account.id.clone()),
                                )
                            },
                        )),
                )
            });
        let unavailable_label = translate(
            "The saved account is unavailable. Choose another account or use the launcher account.",
        );
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_3()
            .child(section_title("Minecraft Account"))
            .when(unavailable, |section| {
                section.child(
                    muted(unavailable_label.clone())
                        .id("instance-account-unavailable")
                        .accessibility_id("instance-account-unavailable")
                        .role(Role::Alert)
                        .aria_label(unavailable_label)
                        .a11y_synthetic_children(|tree| {
                            tree.parent_node().set_live(accesskit::Live::Assertive)
                        }),
                )
            })
            .child(
                shell::card().child(
                    card_row(false).child(
                        setting_row()
                            .child(translate("Set instance account"))
                            .child(dropdown_menu(trigger, menu, 330., cx, |editor, cx| {
                                editor.settings.account_choice = None;
                                cx.notify();
                            })),
                    ),
                ),
            )
    }

    fn select_instance_account(&mut self, account: Option<String>, cx: &mut Context<Self>) {
        if self.settings_locked() {
            return;
        }
        let settings = &mut self.settings;
        settings.account_choice = None;
        settings
            .draft
            .insert("UseAccountForInstance".into(), json!(account.is_some()));
        settings.draft.insert(
            "InstanceAccountId".into(),
            json!(account.as_deref().unwrap_or("")),
        );
        settings.notice = None;
        cx.notify();
    }

    fn quick_play_kind(&self, world: bool, cx: &Context<Self>) -> Stateful<Div> {
        let (id, label) = if world {
            ("instance-quick-play-world", "World")
        } else {
            ("instance-quick-play-server", "Server")
        };
        let selected = self.settings.world == world;
        let enabled = self.setting_enabled("JoinServerOnLaunchAddress");
        let editor = cx.weak_entity();
        let select = move |e: &mut Self, cx: &mut Context<Self>| {
            if e.setting_enabled("JoinServerOnLaunchAddress") && e.settings.world != world {
                e.settings.world = world;
                e.settings.close_destinations();
                e.settings.notice = None;
                cx.notify();
            }
        };
        button(id, label, enabled)
            .accessibility_id(id)
            .role(Role::RadioButton)
            .aria_toggled(if selected {
                Toggled::True
            } else {
                Toggled::False
            })
            .when(selected, |choice| {
                choice
                    .bg(color("window.selection"))
                    .border_color(color("window.accent"))
            })
            .when(!enabled, crate::workspace::view::disabled_control)
            .when(enabled, |choice| {
                choice
                    .on_click(cx.listener(move |e, _, _, cx| select(e, cx)))
                    .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                        let _ = editor.update(cx, select);
                    })
            })
    }

    fn settings_group(&self, g: &'static Group, cx: &Context<Self>) -> Div {
        if g.key == "UseAccountForInstance" {
            return self.account_settings(cx);
        }
        let s = &self.settings;
        let on = s.enabled(g.key);
        let toggle = s.data.values.contains_key(g.key);
        let def = |k: &str| s.data.defaults.get(k);
        let summary = match g.key {
            "OverrideMemory" => format!(
                "{}–{} MiB",
                s.data.defaults["MinMemAlloc"], s.data.defaults["MaxMemAlloc"]
            ),
            "OverrideJavaLocation" => def("JavaPath")
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
                .unwrap_or("Automatic selection")
                .to_owned(),
            _ => String::new(),
        };
        let info = if !on && g.key.starts_with("Override") {
            if summary.is_empty() {
                "Using launcher defaults".into()
            } else {
                format!("Launcher default · {summary}")
            }
        } else {
            g.hint.to_owned()
        };
        let label = g.toggle_label();
        let rows = shell::card()
            .child(
                card_row(false).child(
                    setting_row()
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(translate(label))
                                .when(!info.is_empty(), |d| d.child(muted(info))),
                        )
                        .when(toggle, |row| {
                            row.child(self.setting_switch(g.key, label, cx))
                        }),
                ),
            )
            .when(on || g.tab == Tab::Minecraft, |card| {
                card.when(g.key == "JoinServerOnLaunch" && s.world_supported(), |card| {
                    card.child(card_row(true).child(
                        setting_row().child(
                            div().when(!on, |label| label.opacity(theme::DISABLED_OPACITY)).child(translate("Destination"))
                        ).child(
                            div()
                                .flex()
                                .gap_2()
                                .children([
                                    self.quick_play_kind(false, cx),
                                    self.quick_play_kind(true, cx),
                                ]),
                        ),
                    ))
                })
                .children(g.fields.iter().filter_map(|&(key, label)| {
                    let cap = &s.data.capabilities;
                    let visible = match key {
                        "JoinWorldOnLaunch" => s.world_supported() && s.world,
                        "JoinServerOnLaunchAddress" => !s.world,
                        "EnableFeralGamemode" => cap.game_mode,
                        "EnableMangoHud" => cap.mango_hud,
                        _ => true,
                    };
                    let show_maximized_warning = on && key == "LaunchMaximized"
                        && s.enabled("LaunchMaximized")
                        && !s.data.capabilities.legacy_window_maximize;
                    (visible && s.draft.contains_key(key)).then(|| {
                        card_row(true)
                            .child(self.setting_field(key, label, cx))
                            .when(show_maximized_warning, |row| {
                                let warning = translate("This Minecraft version approximates maximized mode using the available screen size.");
                                row.child(
                                    muted(warning.clone())
                                        .id("instance-window-maximized-warning")
                                        .accessibility_id("instance-window-maximized-warning")
                                        .role(Role::Status)
                                        .aria_label(warning)
                                        .a11y_synthetic_children(|tree| {
                                            tree.parent_node().set_live(accesskit::Live::Polite);
                                        }),
                                )
                            })
                    })
                }))
            })
            .when(g.key == "OverrideCommands" && s.enabled(g.key), |card| {
                card.child(card_row(true).child(command_variables()))
            });
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_3()
            .child(section_title(g.name))
            .child(rows)
    }

    fn global_settings_link(&self, tab: Tab, cx: &Context<Self>) -> Stateful<Div> {
        let home = self.home;
        let open = move |cx: &mut gpui::App| {
            cx.defer(move |cx| {
                let _ = home.update(cx, |workspace, _, cx| {
                    workspace.open_preferences_at(Some(tab), cx);
                });
            });
        };
        button("global-settings", "Open Global Settings", true)
            .accessibility_id("instance-open-global-settings")
            .on_click(cx.listener(move |_, _, _, cx| open(cx)))
            .on_a11y_action(AccessibleAction::Click, move |_, _, cx| open(cx))
    }

    pub(super) fn settings_panel(&self, tab: Tab, cx: &Context<Self>) -> Div {
        let s = &self.settings;
        let busy = s.loading || s.saving.is_some() || s.testing || s.java_download.installing();
        let loaded = !s.data.values.is_empty();
        let can_apply = loaded && self.editable() && !busy;
        let content = section_scroll("instance-settings-sections", &s.scroll)
            .text_size(px(12.))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(section_title("Global Settings"))
                    .child(
                        shell::card().child(
                            card_row(false).child(
                                setting_row()
                                    .child(translate(match tab {
                                        Minecraft => "Launcher-wide Minecraft settings",
                                        Java => "Launcher-wide Java settings",
                                    }))
                                    .child(self.global_settings_link(tab, cx)),
                            ),
                        ),
                    ),
            )
            .when(!loaded && s.loading, |d| {
                d.child(
                    crate::workspace::view::loading::centered_loading(
                        "instance-settings-state",
                        translate("Loading instance settings…"),
                        cx,
                    )
                    .min_h(px(180.)),
                )
            })
            .when(!loaded && !s.loading, |d| {
                let label = "Settings unavailable";
                d.child(
                    muted(label)
                        .id("instance-settings-state")
                        .accessibility_id("instance-settings-state")
                        .role(Role::Status)
                        .aria_label(label),
                )
            })
            .when(loaded, |d| {
                d.children(
                    s.visible_groups(tab)
                        .map(|group| self.settings_group(group, cx)),
                )
            })
            .when(tab == Java && loaded, |content| {
                content.child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(section_title("Java Test"))
                        .child(shell::card().child(card_row(false).child(
                            setting_row().child(translate("Test Java settings")).child(
                                preferences_shell::action(
                                    button(
                                        "test-java",
                                        if s.testing { "Testing…" } else { "Test" },
                                        can_apply,
                                    ),
                                    "test-java",
                                    can_apply,
                                    cx,
                                    |editor, _, cx| editor.test_instance_java(cx),
                                ),
                            ),
                        ))),
                )
            })
            .when(s.loading, |d| {
                d.opacity(crate::workspace::theme::DISABLED_OPACITY)
                    .capture_any_mouse_down(|_, _, cx| cx.stop_propagation())
            });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(with_scrollbar(
                "instance-settings-scrollbar",
                &s.scroll.handle,
                content,
            ))
    }
    pub(super) fn settings_notification(&mut self, cx: &Context<Self>) -> Option<Div> {
        use crate::workspace::notification::Notification;

        if !matches!(self.page, Page::Settings(_) | Page::JavaDownload) {
            return None;
        }
        let mut messages = Vec::new();
        if let Some(message) = &self.settings.notice {
            messages.push(if self.settings.error {
                Notification::new("settings-feedback", message.clone())
            } else {
                Notification::status("settings-feedback", message.clone())
            });
        }
        if self.page == Page::JAVA && self.settings.enabled("OverrideMemory") {
            let warning = self.settings.memory_notice(cx);
            if self.settings.dismissed_memory != warning {
                self.settings.dismissed_memory = None;
                messages.extend(warning);
            }
        } else if self.page == Page::JAVA {
            self.settings.dismissed_memory = None;
        }
        if self.page == Page::JavaDownload {
            messages.extend(self.settings.java_download.install_notification());
        }
        if messages.is_empty() {
            return None;
        }
        let id = "instance-settings-notification";
        let dismissed = messages.clone();
        let close = self.dismissals.close(
            id,
            &messages,
            self.notification_duration(cx),
            move |editor: &mut Self, cx| {
                for message in &dismissed {
                    match message.id.as_ref() {
                        "settings-feedback" => editor.settings.notice = None,
                        "java-catalog-operation-result" => {
                            editor.settings.java_download.clear_install_notice()
                        }
                        _ => editor.settings.dismissed_memory = Some(message.clone()),
                    }
                }
                cx.notify();
            },
        );
        Some(self.dismissals.popup(
            id,
            translate("Settings notification"),
            self.notification_position(cx),
            messages,
            preferences_shell::action(
                button("instance-settings-dismiss", "Close", true),
                "instance-settings-dismiss",
                true,
                cx,
                move |editor, _, cx| close(editor, cx),
            ),
        ))
    }
}

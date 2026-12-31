use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};

use gpui::{
    AnyElement, App, Context, FontWeight, SharedString, Window, WindowAppearance, div, prelude::*,
    px,
};

#[path = "appearance.rs"]
pub(in crate::workspace) mod appearance;
#[path = "schemes.rs"]
pub(in crate::workspace) mod schemes;
pub(super) use schemes::theme_preferences;
#[path = "custom_theme.rs"]
mod custom_theme;
#[path = "general.rs"]
pub(super) mod general;
pub(super) use general::{LAUNCHER_PAGE, normalize_preferences};
#[path = "language.rs"]
mod language;
#[path = "theme_editor.rs"]
mod theme_editor;
#[path = "theme_v2.rs"]
mod theme_v2;
#[path = "themes.rs"]
mod themes;
pub(in crate::workspace) use themes::ColorThemeCache;

use super::{Field, Group, PageSpec, Preferences};
use crate::{
    backend::LogLevel,
    client::{WorkspaceStore, setting},
    macos,
};

const CONSOLE_SETTINGS: Group = Group {
    label: "Console",
    fields: &[
        Field::Toggle(
            crate::workspace::console_pane::KEY,
            "Show the console in a launcher pane",
            false,
        ),
        Field::Number("ConsoleMaxLines", "Console line limit", "100000"),
        Field::Toggle(
            "ConsoleOverflowStop",
            "Stop capturing when the console is full",
            true,
        ),
        Field::Choice("ConsoleFont", "Font style", "Menlo", &[]),
        Field::Number("ConsoleFontSize", "Font size", "12"),
        Field::Toggle("ConsoleWrapLines", "Wrap lines", true),
        Field::Toggle("ConsoleColors", "Colors", true),
        Field::Custom("console-preview"),
    ],
};

pub(super) static LANGUAGE_SETTINGS: PageSpec = PageSpec {
    label: "Language",
    icon: "language",
    sections: &[Group {
        label: "Interface Language",
        fields: &[
            Field::Custom("language-selector"),
            Field::Toggle("UseSystemLocale", "Use system regional standards", false),
        ],
    }],
};

use crate::workspace::{pane_appearance, tab_icons, theme::glass::Control};

pub(super) static APPEARANCE_SETTINGS: PageSpec = PageSpec {
    label: APPEARANCE_PAGE,
    icon: "appearance",
    sections: &[
        Group {
            label: APPEARANCE_PAGE,
            fields: &[Field::Appearance],
        },
        Group {
            label: "Background",
            fields: &[
                Field::Toggle(
                    crate::workspace::background::PAUSE_KEY,
                    "Pause unfocused animated background",
                    false,
                ),
                Field::Custom("Customize background"),
            ],
        },
        Group {
            label: "Dock Icon",
            fields: &[Field::DockIcon],
        },
        Group {
            label: "Light Mode",
            fields: &[Field::ThemeGallery(true)],
        },
        Group {
            label: "Dark Mode",
            fields: &[Field::ThemeGallery(false)],
        },
        Group {
            label: "Import Theme",
            fields: &[Field::ThemeTools],
        },
        Group {
            label: "Accent",
            fields: &[
                Field::Choice(
                    "AccentSource",
                    "Accent color",
                    "theme",
                    &[
                        ("theme", "Theme"),
                        ("system", "System"),
                        ("custom", "Custom"),
                    ],
                ),
                Field::Text("AccentColor", "Custom accent color", DEFAULT_ACCENT_COLOR),
            ],
        },
    ],
};

pub(super) static INTERFACE_SETTINGS: PageSpec = PageSpec {
    label: "Interface",
    icon: "game-windows",
    sections: &[
        Group {
            label: "Tabs",
            fields: &[
                Field::Custom("tab-icon-preview"),
                Field::AppearanceSlider(tab_icons::COUNT),
                Field::Choice(
                    tab_icons::COLOR_KEY,
                    "Use color for tab icons",
                    "always",
                    tab_icons::Color::OPTIONS,
                ),
                Field::Toggle(
                    tab_icons::USERNAME_KEY,
                    "Use Minecraft username and skin for tabs",
                    false,
                ),
            ],
        },
        Group {
            label: "Toolbar",
            fields: &[
                Field::ToolbarLayout,
                Field::Choice(
                    crate::workspace::toolbar::BEHAVIOR_KEY,
                    "Toolbar behavior",
                    "always",
                    crate::workspace::toolbar::Behavior::OPTIONS,
                ),
            ],
        },
        Group {
            label: "Panes",
            fields: &[
                Field::PaneStyle,
                Field::Choice(
                    pane_appearance::HEADER_BEHAVIOR,
                    "Pane header behavior",
                    "always",
                    pane_appearance::HeaderBehavior::OPTIONS,
                ),
                Field::Choice(
                    pane_appearance::GAME_FILL,
                    "Fill pane with game",
                    "always",
                    pane_appearance::GameFill::OPTIONS,
                ),
                Field::Subpage(&CUSTOMIZE_PANES),
            ],
        },
        Group {
            label: "Animation",
            fields: &[Field::PaneAnimation],
        },
    ],
};

pub(super) static CUSTOMIZE_PANES: PageSpec = PageSpec {
    label: "Customize panes",
    icon: "game-windows",
    sections: &[
        Group {
            label: "Padding",
            fields: &[
                Field::Number(
                    pane_appearance::PADDING_X,
                    "Minimum horizontal padding",
                    "6",
                ),
                Field::Number(pane_appearance::PADDING_Y, "Minimum vertical padding", "6"),
            ],
        },
        Group {
            label: "Active Pane",
            fields: &[
                Field::Toggle(
                    pane_appearance::ACTIVE_EDGES,
                    "Highlight active pane edges",
                    false,
                ),
                Field::Custom("Highlight color"),
                Field::AppearanceSlider(Control::percent(
                    pane_appearance::HIGHLIGHT_OPACITY,
                    "Highlight opacity",
                    0,
                    100,
                )),
                Field::Choice(
                    pane_appearance::HIGHLIGHT_ANIMATION,
                    "Animate active pane highlight",
                    "fade",
                    pane_appearance::HighlightAnimation::OPTIONS,
                ),
            ],
        },
        Group {
            label: "Inactive Panes",
            fields: &[
                Field::AppearanceSlider(Control::percent(
                    pane_appearance::CONTENT_OPACITY,
                    "Content opacity",
                    pane_appearance::MIN_CONTENT_OPACITY as i32,
                    pane_appearance::DEFAULT_INACTIVE_OPACITY as i32,
                )),
                Field::AppearanceSlider(Control::percent(
                    pane_appearance::SURFACE_OPACITY,
                    "Surface opacity",
                    0,
                    pane_appearance::DEFAULT_INACTIVE_OPACITY as i32,
                )),
            ],
        },
    ],
};

pub(super) static ICON_THEME_SETTINGS: PageSpec = PageSpec {
    label: ICON_THEMES_PAGE,
    icon: "icon-themes",
    sections: &[Group {
        label: "",
        fields: &[Field::IconThemes],
    }],
};

#[path = "icon_themes.rs"]
mod icon_themes;
pub(super) use icon_themes::IconGallery;
const ICON_PACKS: &[(&str, &str)] = &[
    ("workspace", "Sheep Launcher"),
    (crate::icons::KUBAI_LINE, "Kubai Line"),
    (crate::icons::KUBAI_TWO_TONE, "Kubai Two-tone"),
    (crate::icons::KUBAI_LINE_SOLID, "Kubai Line Solid"),
];

pub(super) const APPEARANCE_PAGE: &str = "Appearance";
pub(super) const ICON_THEMES_PAGE: &str = "Icon Themes";
pub(super) const DEFAULT_THEME: &str = "dark";
use crate::workspace::theme::DEFAULT_ACCENT_COLOR;

pub(super) fn validate(values: &BTreeMap<&'static str, String>) -> Result<(), String> {
    general::validate(values)?;
    for (key, label) in [
        ("ConsoleMaxLines", "Console line limit"),
        ("ConsoleFontSize", "Console font size"),
    ] {
        let (minimum, maximum) = super::numeric_bounds(key).expect("Console numeric bounds");
        if let Some(value) = values.get(key)
            && !value
                .trim()
                .parse::<u32>()
                .is_ok_and(|value| (minimum..=maximum).contains(&value))
        {
            return Err(format!("{label} must be between {minimum} and {maximum}."));
        }
    }
    for key in [pane_appearance::PADDING_X, pane_appearance::PADDING_Y] {
        if let Some(value) = values.get(key)
            && !value
                .parse::<u32>()
                .is_ok_and(|value| value <= pane_appearance::MAX_PADDING)
        {
            return Err(format!(
                "Pane padding must be between 0 and {}.",
                pane_appearance::MAX_PADDING
            ));
        }
    }
    Ok(())
}

impl Preferences {
    pub(super) fn console_preview(&self, cx: &Context<Self>) -> AnyElement {
        let family = self.get("ConsoleFont", cx);
        let size = self
            .get("ConsoleFontSize", cx)
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|size| (5. ..=16.).contains(size))
            .unwrap_or(12.);
        let font = self
            .console_fonts
            .iter()
            .find(|(name, _)| name.as_str() == family.trim())
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| "Menlo".into());
        let lines = [
            (
                "launcher",
                LogLevel::Launcher,
                "[Launcher] Starting Minecraft 1.21.1",
            ),
            (
                "info",
                LogLevel::Info,
                "[12:41:02] [Render thread/INFO]: Loading mods",
            ),
            (
                "debug",
                LogLevel::Debug,
                "[12:41:03] [Render thread/DEBUG]: Atlas 512 × 512",
            ),
            (
                "warning",
                LogLevel::Warning,
                "[12:41:03] [Render thread/WARN]: Audio unavailable",
            ),
            (
                "ready",
                LogLevel::Info,
                "[12:41:04] [Render thread/INFO]: ✓ World ready!",
            ),
        ];
        div()
            .id("console-preview")
            .accessibility_id("console-preview")
            .role(gpui::Role::Group)
            .aria_label("Console preview")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .rounded(px(6.))
            .overflow_hidden()
            .py_1()
            .bg(super::theme::color("controls.logBackground"))
            .font_family(font)
            .text_size(px(size))
            .line_height(px(size + 8.))
            .children(lines.map(|(id, level, text)| {
                let (foreground, background) = if self.get("ConsoleColors", cx) == "true" {
                    super::theme::live_log_colors(text, level)
                } else {
                    (None, None)
                };
                let id = format!("console-preview/{id}");
                div()
                    .id(id.clone())
                    .accessibility_id(id)
                    .role(gpui::Role::Label)
                    .aria_label(text)
                    .px_2()
                    .when_some(foreground, |row, color| row.text_color(color))
                    .when_some(background, |row, color| row.bg(color))
                    .child(text)
            }))
            .into_any_element()
    }

    pub(super) fn validate_apply(
        &self,
        changes: &BTreeMap<&'static str, String>,
        cx: &Context<Self>,
    ) -> Result<(), String> {
        if (changes.contains_key("AccentSource") || changes.contains_key("AccentColor"))
            && self.get("AccentSource", cx) == "custom"
            && custom_theme::hex_color(&self.get("AccentColor", cx)).is_none()
        {
            return Err("Enter a custom accent as a hex color such as #d74db4.".into());
        }
        if let Some(value) = changes.get("ConsoleFont")
            && !self
                .console_fonts
                .iter()
                .any(|(name, _)| name.as_str() == value.trim())
        {
            return Err("Enter the name of a font installed on this Mac.".into());
        }
        Ok(())
    }

    pub(super) fn language_selector(&self, cx: &Context<Self>) -> AnyElement {
        let locale = self.get("Language", cx);
        let name = macos::language_name(&locale);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(div().font_weight(FontWeight::MEDIUM).child(name))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(crate::workspace::view::context_menu::trigger(
                        super::editor::button(
                            "choose-language",
                            translate("Choose Language…"),
                            true,
                        ),
                        "choose-language",
                        true,
                        self.popup_menu.is_some(),
                        cx,
                        Self::choose_language,
                    ))
                    .child(
                        super::editor::button(
                            "open-translations",
                            translate("Open Translations Folder"),
                            true,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.launcher_action("open-translations", w, cx)
                        })),
                    ),
            )
            .into_any_element()
    }

    fn choose_language(
        &mut self,
        at: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = std::iter::once(("en".to_owned(), "English".to_owned()))
            .chain(
                language::catalogs(&self.launcher.data.join("translations"))
                    .into_keys()
                    .map(|code| {
                        let name = macos::language_name(&code);
                        (code, name)
                    }),
            )
            .collect::<Vec<_>>();
        use crate::workspace::view::context_menu::{Item, Popup};
        let current = self.get("Language", cx);
        let items = options
            .iter()
            .map(|(code, name)| Item {
                checked: *code == current,
                ..Item::new(code.clone(), name.clone(), "language", true)
            })
            .collect();
        self.popup_menu = Popup::open(
            "language-menu",
            translate("Choose Language…"),
            at,
            items,
            window,
            cx,
            move |this, index, _, cx| {
                this.set("Language", &options[index].0, cx);
            },
        );
    }

    pub(super) fn launcher_action(
        &mut self,
        id: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if id == "open-translations" {
            self.operation_error = open_folder(self.launcher.data.join("translations"))
                .err()
                .map(|error| error.to_string());
            cx.notify();
            return;
        }
        if id == "open-workspace" {
            self.open_launcher_folder(Ok(self.launcher.root.clone()), "workspace", cx);
        }
    }

    fn open_launcher_folder(
        &mut self,
        folder: std::io::Result<PathBuf>,
        label: &'static str,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { folder.and_then(open_folder) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.operation_error = result
                    .err()
                    .map(|error| format!("Couldn’t open the {label} folder: {error}"));
                cx.notify();
            });
        })
        .detach();
    }
}

fn open_folder(path: PathBuf) -> std::io::Result<()> {
    fs::create_dir_all(&path)?;
    let status = Command::new("/usr/bin/open").arg(path).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("Finder couldn’t open this folder."))
    }
}

pub(in crate::workspace) fn translate(source: &str) -> SharedString {
    language::translate(source)
}

pub(super) fn apply_appearance(launcher: &WorkspaceStore, cx: &mut App) {
    let defaults = launcher.read_preferences().unwrap_or_default();
    crate::launch::console::configure_display(&defaults);
    let root = launcher.data.join("themes");
    let preferences = theme_preferences(&defaults, &root);
    let locale = setting(&defaults, "Language").unwrap_or_default();
    language::select(&launcher.data.join("translations"), &locale);
    crate::workspace::theme::set_console_font(
        setting(&defaults, "ConsoleFont"),
        setting(&defaults, "ConsoleFontSize").and_then(|size| size.parse().ok()),
    );
    apply_theme(&defaults, &root, &preferences, cx);
    macos::dock_icon::select(
        &setting(&defaults, "DockIcon").unwrap_or_default(),
        &preferences["ColorScheme"],
        crate::workspace::theme::light_mode(),
    );
    let icon_id = setting(&defaults, "IconTheme");
    let icon_sources = icon_id
        .as_deref()
        .and_then(|id| {
            custom_theme::icon_sources_with_fallbacks(&launcher.data.join("iconthemes"), id).ok()
        })
        .unwrap_or_default();
    crate::icons::set_icon_theme(icon_id.as_deref(), icon_sources);
    cx.refresh_windows();
}

pub(in crate::workspace) fn apply_theme(
    defaults: &str,
    root: &std::path::Path,
    preferences: &super::Edits,
    cx: &mut App,
) {
    let appearance = match preferences["ColorScheme"].as_str() {
        "auto" => None,
        "light" => Some(WindowAppearance::Light),
        _ => Some(WindowAppearance::Dark),
    };
    cx.set_window_appearance(appearance);
    let accent = match setting(defaults, "AccentSource").as_deref() {
        Some("system") => macos::system_accent(),
        Some("custom") => setting(defaults, "AccentColor")
            .as_deref()
            .and_then(custom_theme::hex_color),
        _ => None,
    };
    crate::workspace::theme::install(
        schemes::resolve_mode(preferences, root, false, accent),
        schemes::resolve_mode(preferences, root, true, accent),
        (preferences["InterfaceStyle"] == "glass")
            .then(|| crate::workspace::theme::glass::Glass::from_preferences(preferences)),
        preferences["TintWithTheme"] != "false",
    );
    crate::workspace::theme::sync_appearance(appearance.unwrap_or_else(|| cx.window_appearance()));
    cx.refresh_windows();
}

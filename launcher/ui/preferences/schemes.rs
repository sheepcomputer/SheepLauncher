use std::{collections::BTreeMap, path::Path};

use gpui::{Context, WindowAppearance};

use super::{
    super::Edits,
    Preferences,
    custom_theme::{self, Definition},
};
use crate::{client::setting, platform, workspace::theme};

use theme::BuiltinPalette;

pub(super) struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub light: bool,
    pub(super) palette: BuiltinPalette,
}

include!("schemes/presets.rs");

pub(super) fn preset(id: &str) -> Option<&'static Preset> {
    DEFAULT_PRESETS.iter().chain(PRESETS).find(|p| p.id == id)
}

impl Preset {
    pub(super) fn sample(&self) -> theme::Resolved {
        self.resolve(self.light, None)
    }

    fn resolve(&self, light: bool, accent: Option<u32>) -> theme::Resolved {
        theme::resolve_builtin(&self.palette, light, accent)
    }
}

pub(super) fn light_theme(id: &str, root: &Path) -> bool {
    match id {
        "bright" => true,
        "dark" => false,
        "system" => platform::system_light(),
        _ => preset(id)
            .map(|p| p.light)
            .unwrap_or_else(|| custom_theme::load(root, id).is_ok_and(|d| is_light(&d))),
    }
}

pub(super) fn is_light(d: &Definition) -> bool {
    theme::appearance(&d.palette(), &d.launcher) == WindowAppearance::Light
}

pub(in crate::workspace) fn mode_key(light: bool) -> &'static str {
    if light { "LightTheme" } else { "DarkTheme" }
}
pub(super) fn default_id(light: bool) -> &'static str {
    if light { "bright" } else { "dark" }
}

pub(in crate::workspace) fn theme_preferences(config: &str, root: &Path) -> Edits {
    let previous = setting(config, "Theme").unwrap_or_else(|| "dark".into());
    let light = light_theme(&previous, root);
    let scheme = match setting(config, "ColorScheme").as_deref() {
        Some("auto") => "auto",
        Some("light") => "light",
        Some("dark") => "dark",
        _ if previous == "system" => "auto",
        _ if light => "light",
        _ => "dark",
    };
    let mut values = BTreeMap::from([
        ("ColorScheme", scheme.to_owned()),
        (
            "InterfaceStyle",
            setting(config, "InterfaceStyle")
                .filter(|s| s == "glass")
                .unwrap_or_else(|| "classic".into()),
        ),
        (
            "TintWithTheme",
            setting(config, "TintWithTheme").unwrap_or_else(|| "true".into()),
        ),
    ]);
    values.extend(theme::glass::preferences(config));
    for mode in [false, true] {
        let key = mode_key(mode);
        let id = setting(config, key).unwrap_or_else(|| {
            if mode == light && previous != "system" {
                previous.clone()
            } else {
                default_id(mode).into()
            }
        });
        values.insert(key, id);
    }
    values.insert("Theme", previous);
    values
}

pub(super) fn resolve_mode(
    values: &Edits,
    root: &Path,
    light: bool,
    accent: Option<u32>,
) -> theme::Resolved {
    let id = &values[mode_key(light)];
    if let Some(preset) = preset(id) {
        return preset.resolve(light, accent);
    }
    resolve_definition(custom_theme::load(root, id).ok(), light, accent)
}

fn resolve_definition(
    definition: Option<Definition>,
    light: bool,
    accent: Option<u32>,
) -> theme::Resolved {
    let (palette, logs, launcher) = definition
        .map(|d| (d.palette(), d.log_palette(), d.launcher))
        .unwrap_or_default();
    theme::resolve_with_accent(&palette, &launcher, light, accent).with_log_palette(logs)
}

impl Preferences {
    pub(super) fn color_scheme(&self, cx: &Context<Self>) -> String {
        self.get("ColorScheme", cx)
    }

    pub(super) fn light_mode(&self, cx: &Context<Self>) -> bool {
        match self.color_scheme(cx).as_str() {
            "light" => true,
            "auto" => platform::system_light(),
            _ => false,
        }
    }

    pub(super) fn active_theme(&self, cx: &Context<Self>) -> String {
        self.get(mode_key(self.light_mode(cx)), cx)
    }

    pub(super) fn choose_scheme(&mut self, scheme: &str, cx: &mut Context<Self>) {
        self.update_value("ColorScheme", scheme, cx);
        let selected = if scheme == "auto" {
            "system".to_owned()
        } else {
            self.active_theme(cx)
        };
        self.update_value("Theme", &selected, cx);
        self.operation_error = None;
        self.autosave(cx);
    }

    pub(in crate::workspace::preferences) fn choose_theme(
        &mut self,
        light: bool,
        id: &str,
        cx: &mut Context<Self>,
    ) {
        if self.get(mode_key(!light), cx) == id {
            self.update_value(mode_key(!light), default_id(!light), cx);
        }
        self.update_value(mode_key(light), id, cx);
        let mode = if self.color_scheme(cx) == "auto" {
            "auto"
        } else if light {
            "light"
        } else {
            "dark"
        };
        self.choose_scheme(mode, cx);
    }

    pub(in crate::workspace::preferences) fn use_color_theme(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) {
        self.choose_theme(light_theme(id, &self.launcher.data.join("themes")), id, cx);
    }
}

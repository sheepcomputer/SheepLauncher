use crate::client::setting;

use super::theme::glass::Control;

pub(super) const COUNT: Control = Control::range("TabIconCount", "Show tab icons", 0, 3, 3);
pub(super) const COLOR_KEY: &str = "TabIconColor";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Color {
    #[default]
    Always,
    ActivePanes,
    ActiveTabs,
    Never,
}

impl Color {
    pub const OPTIONS: &[(&str, &str)] = &[
        ("always", "Always"),
        ("active-panes", "For active panes"),
        ("active-tabs", "For active tabs"),
        ("never", "Never"),
    ];

    pub fn value(self) -> &'static str {
        Self::OPTIONS[self as usize].0
    }

    pub fn grayscale(self, active_tab: bool, active_pane: bool) -> bool {
        match self {
            Self::Always => false,
            Self::ActivePanes => !active_pane,
            Self::ActiveTabs => !active_tab,
            Self::Never => true,
        }
    }
}

pub(super) struct Preferences {
    pub count: usize,
    pub color: Color,
}

impl Default for Preferences {
    fn default() -> Self {
        Self::from_values("", "")
    }
}

impl Preferences {
    pub fn from_config(config: &str) -> Self {
        Self::from_values(
            &setting(config, COUNT.key).unwrap_or_default(),
            &setting(config, COLOR_KEY).unwrap_or_default(),
        )
    }

    pub fn from_values(count: &str, color: &str) -> Self {
        let color = match color {
            "active-panes" => Color::ActivePanes,
            "active-tabs" => Color::ActiveTabs,
            "never" => Color::Never,
            _ => Color::Always,
        };
        Self {
            count: COUNT.value(count) as usize,
            color,
        }
    }
}

pub(super) fn is_key(key: &str) -> bool {
    key == COUNT.key || key == COLOR_KEY
}

const CUSTOM_PREFIX: &str = "custom/";

pub(super) const SIDE: u32 = 20;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Selection<'a> {
    Automatic,
    Grass,
    Custom(&'a str),
}

impl<'a> Selection<'a> {
    pub(super) fn from_saved(
        saved: Option<&'a str>,
        custom_exists: impl FnOnce(&str) -> bool,
    ) -> Self {
        match saved {
            Some("grass") => Self::Grass,
            Some(value) => value
                .strip_prefix(CUSTOM_PREFIX)
                .filter(|key| custom_exists(key))
                .map_or(Self::Automatic, Self::Custom),
            None => Self::Automatic,
        }
    }

    pub(super) fn saved_key(self) -> Option<String> {
        match self {
            Self::Automatic => None,
            Self::Grass => Some("grass".to_owned()),
            Self::Custom(key) => Some(format!("{CUSTOM_PREFIX}{key}")),
        }
    }

    pub(super) fn icon_key(self, instance_icon: &'a str) -> &'a str {
        match self {
            Self::Automatic => instance_icon,
            Self::Grass => "grass",
            Self::Custom(key) => key,
        }
    }
}

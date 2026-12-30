use crate::client::setting;

use super::theme::glass::Control;

pub(super) const COUNT: Control = Control::range("TabIconCount", "Show tab icons", 0, 3, 3);
pub(super) const USERNAME_KEY: &str = "TabUseMinecraftUsername";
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
    pub use_username: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self::from_values("", "", "")
    }
}

impl Preferences {
    pub fn from_config(config: &str) -> Self {
        Self::from_values(
            &setting(config, COUNT.key).unwrap_or_default(),
            &setting(config, COLOR_KEY).unwrap_or_default(),
            &setting(config, USERNAME_KEY).unwrap_or_default(),
        )
    }

    pub fn from_values(count: &str, color: &str, username: &str) -> Self {
        let color = match color {
            "active-panes" => Color::ActivePanes,
            "active-tabs" => Color::ActiveTabs,
            "never" => Color::Never,
            _ => Color::Always,
        };
        Self {
            count: COUNT.value(count) as usize,
            color,
            use_username: username.eq_ignore_ascii_case("true") || username == "1",
        }
    }
}

pub(super) fn is_key(key: &str) -> bool {
    key == COUNT.key || key == COLOR_KEY || key == USERNAME_KEY
}

pub(super) const SIDE: u32 = 18;

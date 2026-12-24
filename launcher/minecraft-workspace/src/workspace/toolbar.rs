use crate::client::setting;

pub(super) const LAYOUT_KEY: &str = "ToolbarLayout";
pub(super) const BEHAVIOR_KEY: &str = "ToolbarBehavior";

pub(super) const LEFT_WIDTH_KEY: &str = "LeftToolbarWidth";
pub(super) const RIGHT_WIDTH_KEY: &str = "RightToolbarWidth";
pub(super) const MIN_SIDE_WIDTH: f32 = 140.;
const MAX_SIDE_WIDTH: f32 = 360.;
const MIN_WORKSPACE_WIDTH: f32 = 240.;
const MIN_RIGHT_WORKSPACE_WIDTH: f32 = 312.;

pub(super) fn max_side_width(viewport_width: f32, layout: Layout) -> f32 {
    let min_workspace = if layout == Layout::Right {
        MIN_RIGHT_WORKSPACE_WIDTH
    } else {
        MIN_WORKSPACE_WIDTH
    };
    (viewport_width - min_workspace).clamp(MIN_SIDE_WIDTH, MAX_SIDE_WIDTH)
}

pub(super) fn width_from_config(config: &str, key: &str) -> f32 {
    setting(config, key)
        .and_then(|width| width.parse::<u32>().ok())
        .map_or(super::TAB_RAIL_WIDTH, |width| {
            (width as f32).clamp(MIN_SIDE_WIDTH, MAX_SIDE_WIDTH)
        })
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Layout {
    #[default]
    Above,
    Left,
    Right,
    Below,
}

impl Layout {
    pub(super) fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "left" => Self::Left,
            "right" => Self::Right,
            "below" => Self::Below,
            _ => Self::Above,
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            Self::Above => "above",
            Self::Left => "left",
            Self::Right => "right",
            Self::Below => "below",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Behavior {
    #[default]
    Always,
    Hover,
    Hidden,
}

impl Behavior {
    pub const OPTIONS: &[(&str, &str)] = &[
        ("always", "Always show"),
        ("hover", "Show on hover"),
        ("hidden", "Hidden"),
    ];

    pub fn parse(value: &str) -> Self {
        match value {
            "hover" => Self::Hover,
            "hidden" => Self::Hidden,
            _ => Self::Always,
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Hover => "hover",
            Self::Hidden => "hidden",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Preferences {
    pub layout: Layout,
    pub behavior: Behavior,
}

impl Preferences {
    pub fn from_config(config: &str) -> Self {
        Self::from_values(
            setting(config, LAYOUT_KEY).as_deref().unwrap_or_default(),
            setting(config, BEHAVIOR_KEY).as_deref().unwrap_or_default(),
        )
    }

    pub fn from_values(layout: &str, behavior: &str) -> Self {
        Self {
            layout: Layout::parse(layout),
            behavior: Behavior::parse(behavior),
        }
    }
}

pub(super) fn effective_behavior(prefs: Preferences, side_open: Option<bool>) -> Behavior {
    match (prefs.layout, side_open) {
        (Layout::Left | Layout::Right, Some(true)) => Behavior::Always,
        (Layout::Left | Layout::Right, Some(false)) => Behavior::Hidden,
        _ => prefs.behavior,
    }
}

pub(super) fn is_key(key: &str) -> bool {
    matches!(key, LAYOUT_KEY | BEHAVIOR_KEY)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Button {
    Navigation,
    Palette,
    NewTab,
    SplitRight,
    SplitDown,
    Move,
    Zoom,
    Close,
}

impl Button {
    pub const TAB: [Self; 3] = [Self::Navigation, Self::Palette, Self::NewTab];
    pub const PANE: [Self; 5] = [
        Self::SplitRight,
        Self::SplitDown,
        Self::Move,
        Self::Zoom,
        Self::Close,
    ];

    pub fn spec(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Navigation => ("ShowTabNavigation", "Navigation", "square-code"),
            Self::Palette => ("ShowCommandPalette", "Command Palette", "command-palette"),
            Self::NewTab => ("ShowNewTab", "New Tab", "new-tab"),
            Self::SplitRight => ("ShowPaneSplitRight", "Split Right", "pane-split-right"),
            Self::SplitDown => ("ShowPaneSplitDown", "Split Down", "pane-split-down"),
            Self::Move => ("ShowPaneMove", "Float Pane", "pane-move-to-new-tab"),
            Self::Zoom => ("ShowPaneZoom", "Zoom Pane", "pane-zoom"),
            Self::Close => ("ShowPaneClose", "Close Pane", "pane-close"),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Buttons {
    hidden: Vec<Button>,
}

impl Buttons {
    pub fn from_config(config: &str) -> Self {
        Self {
            hidden: Button::TAB
                .into_iter()
                .chain(Button::PANE)
                .filter(|button| setting(config, button.spec().0).as_deref() == Some("false"))
                .collect(),
        }
    }

    pub fn visible(&self, button: Button) -> bool {
        !self.hidden.contains(&button)
    }

    pub fn pane_visible(&self, button: Button, zoomed: bool) -> bool {
        if zoomed {
            return button == Button::Zoom || (button == Button::Close && self.visible(button));
        }
        self.visible(button)
    }

    pub fn pane_count(&self, zoomed: bool) -> usize {
        Button::PANE
            .into_iter()
            .filter(|button| self.pane_visible(*button, zoomed))
            .count()
    }
}

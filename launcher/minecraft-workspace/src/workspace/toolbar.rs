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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_collapse_only_overrides_vertical_layouts() {
        let left = Preferences {
            layout: Layout::Left,
            behavior: Behavior::Hover,
        };
        assert_eq!(effective_behavior(left, None), Behavior::Hover);
        assert_eq!(effective_behavior(left, Some(false)), Behavior::Hidden);
        assert_eq!(effective_behavior(left, Some(true)), Behavior::Always);
        let right = Preferences {
            layout: Layout::Right,
            ..left
        };
        assert_eq!(effective_behavior(right, Some(false)), Behavior::Hidden);
        assert_eq!(effective_behavior(right, Some(true)), Behavior::Always);
        let above = Preferences {
            layout: Layout::Above,
            ..left
        };
        assert_eq!(effective_behavior(above, Some(false)), Behavior::Hover);
    }

    #[test]
    fn toolbar_preferences_default_for_old_or_invalid_config() {
        assert_eq!(Preferences::from_config(""), Preferences::default());
        assert_eq!(
            Preferences::from_config("ToolbarLayout=diagonal\nToolbarBehavior=sometimes\n"),
            Preferences::default()
        );
    }

    #[test]
    fn left_toolbar_width_defaults_and_clamps_without_losing_saved_width() {
        assert_eq!(
            width_from_config("", LEFT_WIDTH_KEY),
            super::super::TAB_RAIL_WIDTH
        );
        assert_eq!(
            width_from_config("LeftToolbarWidth=invalid", LEFT_WIDTH_KEY),
            super::super::TAB_RAIL_WIDTH
        );
        assert_eq!(
            width_from_config("LeftToolbarWidth=120", LEFT_WIDTH_KEY),
            MIN_SIDE_WIDTH
        );
        assert_eq!(
            width_from_config("LeftToolbarWidth=400", LEFT_WIDTH_KEY),
            MAX_SIDE_WIDTH
        );
        let saved_width = width_from_config("LeftToolbarWidth=280", LEFT_WIDTH_KEY);
        assert_eq!(saved_width.min(max_side_width(460., Layout::Left)), 220.);
        assert_eq!(saved_width.min(max_side_width(700., Layout::Left)), 280.);
    }

    #[test]
    fn right_toolbar_resize_leaves_room_for_the_window_controls_and_pane_header() {
        assert_eq!(max_side_width(636., Layout::Right), 324.);
        assert_eq!(max_side_width(636., Layout::Left), 360.);
        assert_eq!(max_side_width(420., Layout::Right), MIN_SIDE_WIDTH);
    }

    #[test]
    fn side_toolbar_widths_are_independent() {
        let config = "LeftToolbarWidth=280\nRightToolbarWidth=210";
        assert_eq!(width_from_config(config, LEFT_WIDTH_KEY), 280.);
        assert_eq!(width_from_config(config, RIGHT_WIDTH_KEY), 210.);
        assert_eq!(
            width_from_config("LeftToolbarWidth=280", RIGHT_WIDTH_KEY),
            super::super::TAB_RAIL_WIDTH,
        );
    }

    #[test]
    fn all_toolbar_layout_and_behavior_combinations_round_trip() {
        for layout in [Layout::Above, Layout::Left, Layout::Right, Layout::Below] {
            for behavior in [Behavior::Always, Behavior::Hover, Behavior::Hidden] {
                let config = format!(
                    "{LAYOUT_KEY}={}\n{BEHAVIOR_KEY}={}\n",
                    layout.value(),
                    behavior.value()
                );
                assert_eq!(
                    Preferences::from_config(&config),
                    Preferences { layout, behavior },
                );
            }
        }
    }
}

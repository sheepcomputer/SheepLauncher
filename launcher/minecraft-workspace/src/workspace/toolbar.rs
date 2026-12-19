use crate::client::setting;

pub(super) const LAYOUT_KEY: &str = "ToolbarLayout";
pub(super) const BEHAVIOR_KEY: &str = "ToolbarBehavior";

pub(super) const LEFT_WIDTH_KEY: &str = "LeftToolbarWidth";
pub(super) const MIN_LEFT_WIDTH: f32 = 140.;
const MAX_LEFT_WIDTH: f32 = 360.;
const MIN_WORKSPACE_WIDTH: f32 = 240.;

pub(super) fn max_left_width(viewport_width: f32) -> f32 {
    (viewport_width - MIN_WORKSPACE_WIDTH).clamp(MIN_LEFT_WIDTH, MAX_LEFT_WIDTH)
}

pub(super) fn left_width_from_config(config: &str) -> f32 {
    setting(config, LEFT_WIDTH_KEY)
        .and_then(|width| width.parse::<u32>().ok())
        .map_or(super::TAB_RAIL_WIDTH, |width| {
            (width as f32).clamp(MIN_LEFT_WIDTH, MAX_LEFT_WIDTH)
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

pub(super) fn effective_behavior(prefs: Preferences, left_open: Option<bool>) -> Behavior {
    match (prefs.layout, left_open) {
        (Layout::Left, Some(true)) => Behavior::Always,
        (Layout::Left, Some(false)) => Behavior::Hidden,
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
    fn toolbar_collapse_only_overrides_the_left_layout() {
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
        assert_eq!(effective_behavior(right, Some(false)), Behavior::Hover);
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
        assert_eq!(left_width_from_config(""), super::super::TAB_RAIL_WIDTH);
        assert_eq!(
            left_width_from_config("LeftToolbarWidth=invalid"),
            super::super::TAB_RAIL_WIDTH
        );
        assert_eq!(
            left_width_from_config("LeftToolbarWidth=120"),
            MIN_LEFT_WIDTH
        );
        assert_eq!(
            left_width_from_config("LeftToolbarWidth=400"),
            MAX_LEFT_WIDTH
        );
        let saved_width = left_width_from_config("LeftToolbarWidth=280");
        assert_eq!(saved_width.min(max_left_width(460.)), 220.);
        assert_eq!(saved_width.min(max_left_width(700.)), 280.);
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

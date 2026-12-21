use std::collections::BTreeMap;

use crate::client::setting;

pub(super) const STYLE: &str = "PaneStyle";
pub(super) const HEADER_BEHAVIOR: &str = "PaneHeaderBehavior";
pub(super) const PADDING_X: &str = "PanePaddingX";
pub(super) const PADDING_Y: &str = "PanePaddingY";
pub(super) const GAME_FILL: &str = "PaneGameFill";
pub(super) const ACTIVE_EDGES: &str = "PaneActiveEdges";
pub(super) const HIGHLIGHT_COLOR: &str = "PaneHighlightColor";
pub(super) const HIGHLIGHT_OPACITY: &str = "PaneHighlightOpacity";
pub(super) const HIGHLIGHT_ANIMATION: &str = "PaneHighlightAnimation";
pub(super) const MIN_CONTENT_OPACITY: u32 = 10;
pub(super) const CONTENT_OPACITY: &str = "InactivePaneContentOpacity";
pub(super) const SURFACE_OPACITY: &str = "InactivePaneSurfaceOpacity";
pub(super) const MAX_PADDING: u32 = 64;
pub(super) const HOVER_HEADER_PILL_HEIGHT: f32 = 30.;

const KEYS: [&str; 11] = [
    STYLE,
    HEADER_BEHAVIOR,
    PADDING_X,
    PADDING_Y,
    GAME_FILL,
    ACTIVE_EDGES,
    HIGHLIGHT_COLOR,
    HIGHLIGHT_OPACITY,
    HIGHLIGHT_ANIMATION,
    CONTENT_OPACITY,
    SURFACE_OPACITY,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Style {
    #[default]
    Comfortable,
    Compact,
}

impl Style {
    pub const OPTIONS: &[(&str, &str, Option<&str>)] = &[
        ("comfortable", "Comfortable", None),
        ("compact", "Compact", None),
    ];

    fn value(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum HeaderBehavior {
    #[default]
    Always,
    Hover,
    Never,
}

impl HeaderBehavior {
    pub const OPTIONS: &[(&str, &str)] = &[
        ("always", "Always show"),
        ("hover", "Show on hover"),
        ("never", "Never"),
    ];

    fn value(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Hover => "hover",
            Self::Never => "never",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum GameFill {
    #[default]
    Always,
    Never,
}

impl GameFill {
    pub const OPTIONS: &[(&str, &str)] = &[("always", "Always"), ("never", "Never")];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HighlightColor {
    pub key: &'static str,
    pub label: &'static str,
    rgb: Option<u32>,
}

impl HighlightColor {
    const fn new(key: &'static str, label: &'static str, rgb: Option<u32>) -> Self {
        Self { key, label, rgb }
    }

    pub const OPTIONS: [Self; 8] = [
        Self::new("theme", "Theme accent", None),
        Self::new("red", "Red", Some(0xf26767)),
        Self::new("blue", "Blue", Some(0x549ae5)),
        Self::new("green", "Green", Some(0x86ba63)),
        Self::new("yellow", "Yellow", Some(0xe1b559)),
        Self::new("teal", "Teal", Some(0x32b7c8)),
        Self::new("purple", "Purple", Some(0xa38bd6)),
        Self::new("gray", "Gray", Some(0xbfcbd8)),
    ];

    pub fn resolve(self) -> gpui::Rgba {
        self.rgb
            .map_or_else(|| super::theme::color("panes.activeBorder"), gpui::rgb)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HighlightAnimation {
    Fade,
    Move,
    Off,
}

impl HighlightAnimation {
    pub const OPTIONS: &[(&str, &str)] = &[("fade", "Fade"), ("move", "Move"), ("off", "Off")];

    fn value(self) -> &'static str {
        match self {
            Self::Fade => "fade",
            Self::Move => "move",
            Self::Off => "off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Preferences {
    pub style: Style,
    pub header_behavior: HeaderBehavior,
    pub padding: [u32; 2],
    pub game_fill: GameFill,
    pub active_edges: bool,
    pub highlight_color: HighlightColor,
    pub highlight_opacity: u32,
    pub highlight_animation: HighlightAnimation,
    pub content_opacity: u32,
    pub surface_opacity: u32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self::from_values(&BTreeMap::new())
    }
}

impl Preferences {
    pub fn from_config(config: &str) -> Self {
        let mut values: BTreeMap<_, _> = KEYS
            .into_iter()
            .filter_map(|key| setting(config, key).map(|value| (key, value)))
            .collect();
        if !values.contains_key(GAME_FILL)
            && let Some(previous) = setting(config, "PaneProgramFill")
        {
            values.insert(GAME_FILL, previous);
        }
        Self::from_values(&values)
    }

    pub fn from_values(values: &BTreeMap<&'static str, String>) -> Self {
        let number = |key, default, max| {
            values
                .get(key)
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(default)
                .min(max)
        };
        let game_fill = match values.get(GAME_FILL).map(String::as_str) {
            Some("never") => GameFill::Never,
            _ => GameFill::Always,
        };
        Self {
            style: match values.get(STYLE).map(String::as_str) {
                Some("compact") => Style::Compact,
                _ => Style::Comfortable,
            },
            header_behavior: match values.get(HEADER_BEHAVIOR).map(String::as_str) {
                Some("hover") => HeaderBehavior::Hover,
                Some("never") => HeaderBehavior::Never,
                _ => HeaderBehavior::Always,
            },
            padding: [
                number(PADDING_X, 6, MAX_PADDING),
                number(PADDING_Y, 6, MAX_PADDING),
            ],
            game_fill,
            active_edges: values
                .get(ACTIVE_EDGES)
                .is_some_and(|value| value == "true"),
            highlight_color: HighlightColor::OPTIONS
                .into_iter()
                .find(|color| {
                    values
                        .get(HIGHLIGHT_COLOR)
                        .is_some_and(|key| key == color.key)
                })
                .unwrap_or(HighlightColor::OPTIONS[0]),
            highlight_opacity: number(HIGHLIGHT_OPACITY, 100, 100),
            highlight_animation: match values.get(HIGHLIGHT_ANIMATION).map(String::as_str) {
                Some("move") => HighlightAnimation::Move,
                Some("off") => HighlightAnimation::Off,
                _ => HighlightAnimation::Fade,
            },
            content_opacity: number(CONTENT_OPACITY, 100, 100).max(MIN_CONTENT_OPACITY),
            surface_opacity: number(SURFACE_OPACITY, 100, 100),
        }
    }

    pub fn values(self) -> [(&'static str, String); KEYS.len()] {
        [
            (STYLE, self.style.value().into()),
            (HEADER_BEHAVIOR, self.header_behavior.value().into()),
            (PADDING_X, self.padding[0].to_string()),
            (PADDING_Y, self.padding[1].to_string()),
            (
                GAME_FILL,
                match self.game_fill {
                    GameFill::Always => "always",
                    GameFill::Never => "never",
                }
                .into(),
            ),
            (ACTIVE_EDGES, self.active_edges.to_string()),
            (HIGHLIGHT_COLOR, self.highlight_color.key.into()),
            (HIGHLIGHT_OPACITY, self.highlight_opacity.to_string()),
            (HIGHLIGHT_ANIMATION, self.highlight_animation.value().into()),
            (CONTENT_OPACITY, self.content_opacity.to_string()),
            (SURFACE_OPACITY, self.surface_opacity.to_string()),
        ]
    }

    pub fn chrome_header_height(self) -> f32 {
        match self.style {
            Style::Comfortable => 34.,
            Style::Compact => 28.,
        }
    }

    pub fn header_height(self) -> f32 {
        if self.header_behavior == HeaderBehavior::Always {
            self.chrome_header_height()
        } else {
            0.
        }
    }

    pub fn hover_header_content_height(self) -> f32 {
        self.chrome_header_height()
            .max(HOVER_HEADER_PILL_HEIGHT + 4.)
    }

    pub fn content_padding(self) -> [u32; 2] {
        match self.style {
            Style::Comfortable => self.padding,
            Style::Compact => [0, 0],
        }
    }

    pub fn game_padding(self) -> [u32; 2] {
        let padding = match self.game_fill {
            GameFill::Always => [0, 0],
            GameFill::Never => self.content_padding(),
        };
        // Keep native game windows clear of the second border point even
        // before focus moves to them, so focusing never resizes a game.
        let extra = u32::from(self.active_edges && self.highlight_opacity > 0);
        padding.map(|pad| pad.max(extra))
    }

    pub fn content_alpha(self, active: bool) -> f32 {
        if active {
            1.
        } else {
            self.content_opacity as f32 / 100.
        }
    }

    pub fn surface_alpha(self, active: bool) -> f32 {
        if active {
            1.
        } else {
            self.surface_opacity as f32 / 100.
        }
    }
}

pub(super) fn is_key(key: &str) -> bool {
    KEYS.contains(&key)
}

pub(super) fn fit_padding([width, height]: [f32; 2], [horizontal, vertical]: [u32; 2]) -> [f32; 2] {
    [
        (horizontal as f32).min(((width - 1.) / 2.).floor().max(0.)),
        (vertical as f32).min(((height - 1.) / 2.).floor().max(0.)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_preferences_round_trip_and_fall_back() {
        let defaults = Preferences::default();
        assert!(!defaults.active_edges);
        assert_eq!(defaults.highlight_color.key, "theme");
        assert_eq!(defaults.highlight_animation, HighlightAnimation::Fade);
        assert_eq!(defaults.highlight_opacity, 100);
        assert_eq!(
            Preferences::from_config(
                "PaneHighlightColor=bad\nPaneHighlightOpacity=101\nPaneHighlightAnimation=illegal\n"
            ),
            defaults
        );
        for color in HighlightColor::OPTIONS {
            for mode in [
                HighlightAnimation::Fade,
                HighlightAnimation::Move,
                HighlightAnimation::Off,
            ] {
                for opacity in [0, 41, 100] {
                    let prefs = Preferences {
                        active_edges: true,
                        highlight_color: color,
                        highlight_animation: mode,
                        highlight_opacity: opacity,
                        ..defaults
                    };
                    let values = prefs.values().into_iter().collect();
                    assert_eq!(Preferences::from_values(&values), prefs);
                }
            }
        }
    }

    #[test]
    fn pane_appearance_clamps_config_and_preserves_independent_opacities() {
        let prefs = Preferences::from_config(
            "PanePaddingX=80\nPanePaddingY=0\nPaneGameFill=always\nPaneActiveEdges=true\nInactivePaneContentOpacity=70\nInactivePaneSurfaceOpacity=30\n",
        );
        assert_eq!(prefs.padding, [MAX_PADDING, 0]);
        assert_eq!(prefs.game_fill, GameFill::Always);
        assert!(prefs.active_edges);
        let legacy = Preferences::from_config(
            "InactivePaneContentOpacity=1\nInactivePaneSurfaceOpacity=0\n",
        );
        assert_eq!(legacy.content_alpha(false), 0.1);
        assert_eq!(legacy.surface_alpha(false), 0.);
        assert_eq!(prefs.content_alpha(false), 0.7);
        assert_eq!(prefs.surface_alpha(false), 0.3);
        assert_eq!(prefs.content_alpha(true), 1.);
        assert_eq!(prefs.surface_alpha(true), 1.);
        assert_eq!(
            Preferences::from_values(&prefs.values().into_iter().collect()),
            prefs
        );
    }

    #[test]
    fn pane_style_and_header_behavior_preserve_configured_content_padding() {
        let defaults = Preferences::default();
        assert_eq!(defaults.style, Style::Comfortable);
        assert_eq!(defaults.header_behavior, HeaderBehavior::Always);
        assert_eq!(defaults.header_height(), 34.);

        let compact = Preferences::from_config(
            "PaneStyle=compact\nPaneHeaderBehavior=hover\nPanePaddingX=12\nPanePaddingY=4\n",
        );
        assert_eq!(compact.header_behavior, HeaderBehavior::Hover);
        assert_eq!(compact.header_height(), 0.);
        assert_eq!(compact.chrome_header_height(), 28.);
        assert_eq!(compact.content_padding(), [0, 0]);
        assert_eq!(defaults.content_padding(), [6, 6]);
        assert_eq!(defaults.game_padding(), [0, 0]);
        assert_eq!(
            Preferences::from_config("PaneProgramFill=automatic").game_padding(),
            [0, 0]
        );
        assert_eq!(
            Preferences::from_config("PaneProgramFill=never").game_padding(),
            [6, 6]
        );
        assert_eq!(compact.padding, [12, 4]);
        assert_eq!(
            Preferences::from_values(&compact.values().into_iter().collect()),
            compact
        );

        let hidden = Preferences::from_config("PaneHeaderBehavior=never\n");
        assert_eq!(hidden.header_height(), 0.);
        assert_eq!(
            hidden.chrome_header_height(),
            defaults.chrome_header_height()
        );
    }

    #[test]
    fn pane_padding_leaves_room_for_content_in_small_panes() {
        assert_eq!(fit_padding([100., 200.], [6, 8]), [6., 8.]);
        assert_eq!(fit_padding([10., 4.], [64, 64]), [4., 1.]);
        assert_eq!(fit_padding([0., 1.], [6, 6]), [0., 0.]);
    }
}

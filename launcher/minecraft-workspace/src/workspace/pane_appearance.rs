use std::collections::BTreeMap;

use crate::client::setting;

pub(super) const PADDING_X: &str = "PanePaddingX";
pub(super) const PADDING_Y: &str = "PanePaddingY";
pub(super) const PROGRAM_FILL: &str = "PaneProgramFill";
pub(super) const ACTIVE_EDGES: &str = "PaneActiveEdges";
pub(super) const CONTENT_OPACITY: &str = "InactivePaneContentOpacity";
pub(super) const SURFACE_OPACITY: &str = "InactivePaneSurfaceOpacity";
pub(super) const MAX_PADDING: u32 = 64;

const KEYS: [&str; 6] = [
    PADDING_X,
    PADDING_Y,
    PROGRAM_FILL,
    ACTIVE_EDGES,
    CONTENT_OPACITY,
    SURFACE_OPACITY,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ProgramFill {
    #[default]
    Automatic,
    Always,
    Never,
}

impl ProgramFill {
    pub const OPTIONS: &[(&str, &str)] = &[
        ("automatic", "Automatic"),
        ("always", "Always"),
        ("never", "Never"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Preferences {
    pub padding: [u32; 2],
    pub fill: ProgramFill,
    pub active_edges: bool,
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
        Self::from_values(
            &KEYS
                .into_iter()
                .filter_map(|key| setting(config, key).map(|value| (key, value)))
                .collect(),
        )
    }

    pub fn from_values(values: &BTreeMap<&'static str, String>) -> Self {
        let number = |key, default, max| {
            values
                .get(key)
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(default)
                .min(max)
        };
        let fill = match values.get(PROGRAM_FILL).map(String::as_str) {
            Some("always") => ProgramFill::Always,
            Some("never") => ProgramFill::Never,
            _ => ProgramFill::Automatic,
        };
        Self {
            padding: [
                number(PADDING_X, 6, MAX_PADDING),
                number(PADDING_Y, 6, MAX_PADDING),
            ],
            fill,
            active_edges: values
                .get(ACTIVE_EDGES)
                .is_some_and(|value| value == "true"),
            content_opacity: number(CONTENT_OPACITY, 100, 100).max(1),
            surface_opacity: number(SURFACE_OPACITY, 100, 100),
        }
    }

    pub fn values(self) -> [(&'static str, String); 6] {
        [
            (PADDING_X, self.padding[0].to_string()),
            (PADDING_Y, self.padding[1].to_string()),
            (
                PROGRAM_FILL,
                match self.fill {
                    ProgramFill::Automatic => "automatic",
                    ProgramFill::Always => "always",
                    ProgramFill::Never => "never",
                }
                .into(),
            ),
            (ACTIVE_EDGES, self.active_edges.to_string()),
            (CONTENT_OPACITY, self.content_opacity.to_string()),
            (SURFACE_OPACITY, self.surface_opacity.to_string()),
        ]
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
    fn pane_appearance_clamps_config_and_preserves_independent_opacities() {
        let prefs = Preferences::from_config(
            "PanePaddingX=80\nPanePaddingY=0\nPaneProgramFill=always\nPaneActiveEdges=true\nInactivePaneContentOpacity=70\nInactivePaneSurfaceOpacity=30\n",
        );
        assert_eq!(prefs.padding, [MAX_PADDING, 0]);
        assert_eq!(prefs.fill, ProgramFill::Always);
        assert!(prefs.active_edges);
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
    fn pane_padding_leaves_room_for_content_in_small_panes() {
        assert_eq!(fit_padding([100., 200.], [6, 8]), [6., 8.]);
        assert_eq!(fit_padding([10., 4.], [64, 64]), [4., 1.]);
        assert_eq!(fit_padding([0., 1.], [6, 6]), [0., 0.]);
    }
}

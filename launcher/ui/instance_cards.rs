pub(super) const KEY: &str = "InstanceCardSize";
pub(super) const OPTIONS: &[(&str, &str)] = &[
    ("small", "Small"),
    ("medium", "Medium"),
    ("large", "Large"),
];

#[derive(Clone, Copy, Default)]
pub(super) enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    pub fn from_value(value: &str) -> Self {
        match value {
            "small" => Self::Small,
            "large" => Self::Large,
            _ => Self::Medium,
        }
    }

    pub fn artwork(self) -> f32 {
        match self {
            Self::Small => 88.,
            Self::Medium => 120.,
            Self::Large => 160.,
        }
    }
}

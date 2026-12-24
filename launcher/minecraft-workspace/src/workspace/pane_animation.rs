use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use super::{
    Tab,
    tabs::{Direction, PaneRect},
};

pub(super) const KEY: &str = "PaneAnimation";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Style {
    Snappy,
    #[default]
    Natural,
    Off,
}

impl Style {
    pub(super) fn from_value(value: &str) -> Self {
        match value {
            "snappy" => Self::Snappy,
            "off" => Self::Off,
            _ => Self::Natural,
        }
    }

    pub(super) fn value(self) -> &'static str {
        match self {
            Self::Snappy => "snappy",
            Self::Natural => "natural",
            Self::Off => "off",
        }
    }

    fn duration(self) -> Option<Duration> {
        match self {
            Self::Snappy => Some(Duration::from_millis(145)),
            Self::Natural => Some(Duration::from_millis(230)),
            Self::Off => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Motion {
    style: Style,
    transition: Option<Transition>,
}

struct Transition {
    tab_id: u64,
    start: Instant,
    previous: HashMap<Tab, PaneRect>,
    new_split: Option<Direction>,
}

impl Motion {
    pub(super) fn set_style(&mut self, style: Style) {
        if self.style != style {
            self.style = style;
            self.clear();
        }
    }

    pub(super) fn duration(&self) -> Option<Duration> {
        self.style.duration()
    }

    pub(super) fn enabled(&self, reduce_motion: bool) -> bool {
        !reduce_motion && self.style.duration().is_some()
    }

    pub(super) fn clear(&mut self) {
        self.transition = None;
    }

    pub(super) fn begin(
        &mut self,
        tab_id: u64,
        previous: HashMap<Tab, PaneRect>,
        new_split: Option<Direction>,
        now: Instant,
    ) {
        self.transition = Some(Transition {
            tab_id,
            start: now,
            previous,
            new_split,
        });
    }

    pub(super) fn progress(&self, tab_id: u64, now: Instant) -> Option<f32> {
        let transition = self
            .transition
            .as_ref()
            .filter(|motion| motion.tab_id == tab_id)?;
        let duration = self.style.duration()?;
        let elapsed = now.saturating_duration_since(transition.start);
        if elapsed >= duration {
            return None;
        }
        let t = elapsed.as_secs_f32() / duration.as_secs_f32();
        Some(1. - (1. - t).powi(3))
    }

    pub(super) fn rect(&self, pane: &Tab, target: PaneRect, progress: f32) -> PaneRect {
        let Some(motion) = &self.transition else {
            return target;
        };
        let start = motion.previous.get(pane).copied().unwrap_or_else(|| {
            let mut rect = target;
            match motion.new_split {
                Some(Direction::Left) => rect.width = 0.,
                Some(Direction::Right) => {
                    rect.x += rect.width;
                    rect.width = 0.;
                }
                Some(Direction::Up) => rect.height = 0.,
                Some(Direction::Down) => {
                    rect.y += rect.height;
                    rect.height = 0.;
                }
                None => {}
            }
            rect
        });
        let lerp = |a: f32, b: f32| a + (b - a) * progress;
        PaneRect {
            x: lerp(start.x, target.x),
            y: lerp(start.y, target.y),
            width: lerp(start.width, target.width),
            height: lerp(start.height, target.height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: PaneRect = PaneRect {
        x: 0.,
        y: 0.,
        width: 1.,
        height: 1.,
    };

    #[test]
    fn split_moves_both_pane_edges_and_close_expands_the_survivor() {
        let now = Instant::now();
        let mut motion = Motion::default();
        let first = Tab::Library(1);
        let second = Tab::Library(2);
        let left = PaneRect { width: 0.5, ..FULL };
        let right = PaneRect { x: 0.5, ..left };
        motion.begin(
            1,
            [(first.clone(), FULL)].into(),
            Some(Direction::Right),
            now,
        );

        assert_eq!(motion.rect(&first, left, 0.), FULL);
        assert_eq!(motion.rect(&second, right, 0.).width, 0.);
        assert_eq!(motion.rect(&first, left, 0.5).width, 0.75);
        assert_eq!(motion.rect(&second, right, 0.5).x, 0.75);
        assert_eq!(motion.rect(&second, right, 1.), right);

        motion.begin(1, [(first.clone(), left)].into(), None, now);
        assert_eq!(motion.rect(&first, FULL, 0.5).width, 0.75);
        assert_eq!(motion.rect(&first, FULL, 1.), FULL);
    }

    #[test]
    fn snappy_finishes_before_natural_and_off_and_reduce_motion_disable_motion() {
        let now = Instant::now();
        let mut motion = Motion::default();
        motion.begin(1, HashMap::new(), None, now);
        assert!(
            motion
                .progress(1, now + Duration::from_millis(145))
                .is_some()
        );
        assert_eq!(motion.progress(2, now), None);
        assert!(!motion.enabled(true));
        motion.set_style(Style::Snappy);
        motion.begin(1, HashMap::new(), None, now);
        assert_eq!(motion.progress(1, now + Duration::from_millis(145)), None);
        motion.set_style(Style::Off);
        assert!(!motion.enabled(false));
        assert_eq!(motion.progress(1, now), None);
    }

    #[test]
    fn animation_style_uses_natural_for_unknown_values() {
        assert_eq!(Style::from_value("invalid"), Style::Natural);
        for style in [Style::Snappy, Style::Natural, Style::Off] {
            assert_eq!(Style::from_value(style.value()), style);
        }
    }
}

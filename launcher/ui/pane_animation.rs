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

    pub(super) fn duration(self) -> Option<Duration> {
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
    sidebar: Option<SidebarTransition>,
}

struct SidebarTransition {
    tab_id: u64,
    start: Instant,
    from: f32,
    width: f32,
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
        self.progress_since(transition.start, now)
    }

    pub(super) fn progress_since(&self, start: Instant, now: Instant) -> Option<f32> {
        let duration = self.style.duration()?;
        let elapsed = now.saturating_duration_since(start);
        if elapsed >= duration {
            return None;
        }
        let t = elapsed.as_secs_f32() / duration.as_secs_f32();
        Some(1. - (1. - t).powi(3))
    }

    pub(super) fn begin_sidebar(&mut self, tab_id: u64, width: f32) {
        self.sidebar = Some(SidebarTransition {
            tab_id,
            start: Instant::now(),
            from: width,
            width,
        });
    }

    pub(super) fn sidebar_width(&self) -> Option<f32> {
        self.sidebar.as_ref().map(|sidebar| sidebar.width)
    }

    pub(super) fn advance_sidebar(&mut self, tab_id: Option<u64>, target: f32, reduced: bool) {
        let Some(mut sidebar) = self.sidebar.take() else {
            return;
        };
        if !reduced
            && Some(sidebar.tab_id) == tab_id
            && let Some(progress) = self.progress_since(sidebar.start, Instant::now())
        {
            sidebar.width = (sidebar.from + (target - sidebar.from) * progress).round();
            self.sidebar = Some(sidebar);
        }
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

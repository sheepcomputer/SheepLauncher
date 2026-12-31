use std::time::{Duration, Instant};

use gpui::{Div, div, prelude::*, relative, rems};

use super::{
    Tab,
    pane_appearance::{HighlightAnimation, Preferences, Style},
    tabs::{PaneLayout, PaneRect},
    theme,
};

const MOVE_DURATION: Duration = Duration::from_millis(240);
const FADE_DURATION: Duration = Duration::from_millis(160);

#[derive(Default)]
pub(super) struct Highlight {
    last: Option<(Tab, PaneRect)>,
    transition: Option<Transition>,
}

struct Transition {
    from: Layer,
    start: Instant,
}

#[derive(Clone, Copy)]
pub(super) struct Layer {
    pub rect: PaneRect,
    pub weight: f32,
    inner_left: f32,
    inner_top: f32,
}

impl Layer {
    pub fn new(rect: PaneRect) -> Self {
        Self {
            rect,
            weight: 1.,
            inner_left: f32::from(rect.x > 0.),
            inner_top: f32::from(rect.y > 0.),
        }
    }
}

impl Highlight {
    pub fn layers(
        &mut self,
        layout: &PaneLayout<'_>,
        focus: &Tab,
        target: PaneRect,
        mode: HighlightAnimation,
        now: Instant,
    ) -> (Layer, Option<Layer>) {
        let still = Layer::new(target);
        if mode == HighlightAnimation::Off {
            *self = Self::default();
            return (still, None);
        }
        if let Some((previous, rect)) = &self.last {
            if previous != focus {
                self.transition = if layout.rect(previous) == Some(*rect) {
                    let from = self
                        .transition
                        .as_ref()
                        .filter(|_| mode == HighlightAnimation::Move)
                        .map_or_else(
                            || Layer::new(*rect),
                            |motion| motion.position(Layer::new(*rect), now),
                        );
                    let start = self
                        .transition
                        .as_ref()
                        .filter(|motion| {
                            mode == HighlightAnimation::Fade && motion.from.rect == target
                        })
                        .map_or(now, |motion| {
                            now - FADE_DURATION
                                .saturating_sub(now.saturating_duration_since(motion.start))
                        });
                    Some(Transition { from, start })
                } else {
                    None
                };
            } else if *rect != target {
                self.transition = None;
            }
        }
        if self.last.as_ref().is_none_or(|(last, _)| last != focus) {
            self.last = Some((focus.clone(), target));
        } else if let Some((_, rect)) = &mut self.last {
            *rect = target;
        }
        let Some(motion) = &self.transition else {
            return (still, None);
        };
        let duration = if mode == HighlightAnimation::Move {
            MOVE_DURATION
        } else {
            FADE_DURATION
        };
        if now.saturating_duration_since(motion.start) >= duration {
            self.transition = None;
            return (still, None);
        }
        if mode == HighlightAnimation::Move {
            return (motion.position(still, now), None);
        }
        let t = motion.progress(now);
        (
            Layer { weight: t, ..still },
            Some(Layer {
                weight: 1. - t,
                ..motion.from
            }),
        )
    }

    pub fn animating(&self) -> bool {
        self.transition.is_some()
    }
}

impl Transition {
    fn progress(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.start).as_secs_f32()
            / FADE_DURATION.as_secs_f32())
        .min(1.);
        t * t * (3. - 2. * t)
    }

    fn position(&self, target: Layer, now: Instant) -> Layer {
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= MOVE_DURATION {
            return target;
        }
        let phase = elapsed.as_secs_f32() / 0.135;
        let (sin, cos) = (std::f32::consts::PI * phase).sin_cos();
        let t = 1. - (-4. * phase).exp() * (cos + 4. / std::f32::consts::PI * sin);
        let peak = 1. + (-4_f32).exp();
        let approach = if phase >= 1. { 1. } else { t / peak };
        let edge = |a: f32, b: f32| {
            let progress = if b <= f32::EPSILON || b >= 1. - f32::EPSILON {
                approach
            } else {
                t
            };
            (a + (b - a) * progress).clamp(0., 1.)
        };
        let axis = |a: f32, size_a: f32, b: f32, size_b: f32| {
            let min_size = size_a.min(size_b) * 0.9;
            let start = edge(a, b).min(1. - min_size);
            let end = edge(a + size_a, b + size_b);
            (start, (end - start).max(min_size).min(1. - start))
        };
        let from = self.from.rect;
        let to = target.rect;
        let (x, width) = axis(from.x, from.width, to.x, to.width);
        let (y, height) = axis(from.y, from.height, to.y, to.height);
        Layer {
            rect: PaneRect {
                x,
                y,
                width,
                height,
            },
            inner_left: edge(self.from.inner_left, target.inner_left),
            inner_top: edge(self.from.inner_top, target.inner_top),
            weight: 1.,
        }
    }
}

pub(super) fn outline(layer: Layer, prefs: Preferences, extension: f32, dimmed: bool) -> Div {
    let rect = layer.rect;
    let compact = prefs.style == Style::Compact;
    let alpha =
        prefs.highlight_opacity as f32 / 100. * layer.weight * if dimmed { 0.5 } else { 1. };
    div()
        .absolute()
        .left(relative(rect.x))
        .right(relative(1. - rect.x - rect.width))
        .top(relative(rect.y))
        .bottom(relative(1. - rect.y - rect.height))
        .when(compact, |frame| {
            frame.ml(rems(-layer.inner_left / 16.)).mt(rems(
                (-extension * (1. - layer.inner_top) - layer.inner_top) / 16.,
            ))
        })
        .when(!compact, |frame| {
            frame.rounded(rems(theme::number("sidebar.borderRadius") / 16.))
        })
        .border(rems(2. / 16.))
        .border_color(prefs.highlight_color.resolve().opacity(alpha))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tabs::{Direction, Tabs};

    #[test]
    fn focus_changes_fade_move_and_rebound_or_snap_without_animation() {
        let mut tabs = Tabs::new();
        let left = tabs.selected().clone();
        let right = tabs.split(Direction::Right);
        let layout = tabs.layout(1000., 600.);
        let start = Instant::now();
        let a = layout.rect(&left).unwrap();
        let b = layout.rect(&right).unwrap();
        let mut highlight = Highlight::default();
        let fade = HighlightAnimation::Fade;
        highlight.layers(&layout, &left, a, fade, start);
        highlight.layers(&layout, &right, b, fade, start);
        let (active, previous) =
            highlight.layers(&layout, &right, b, fade, start + FADE_DURATION / 2);
        assert_eq!((active.rect, active.weight), (b, 0.5));
        let previous = previous.unwrap();
        assert_eq!((previous.rect, previous.weight), (a, 0.5));
        let (still, previous) = highlight.layers(&layout, &right, b, fade, start + FADE_DURATION);
        assert_eq!(still.weight, 1.);
        assert!(previous.is_none());

        let moving = HighlightAnimation::Move;
        let start = start + FADE_DURATION;
        highlight.layers(&layout, &left, a, moving, start);
        let (between, previous) =
            highlight.layers(&layout, &left, a, moving, start + Duration::from_millis(30));
        assert!(previous.is_none());
        assert!(a.x < between.rect.x && between.rect.x < b.x);
        let (peak, _) = highlight.layers(
            &layout,
            &left,
            a,
            moving,
            start + Duration::from_millis(135),
        );
        assert_eq!(peak.rect.x, a.x);
        assert!(peak.rect.width < a.width);
        let (settled, _) = highlight.layers(&layout, &left, a, moving, start + MOVE_DURATION);
        assert_eq!(settled.rect, a);
        assert!(!highlight.animating());

        let (instant, previous) = highlight.layers(
            &layout,
            &right,
            b,
            HighlightAnimation::Off,
            start + MOVE_DURATION,
        );
        assert_eq!((instant.rect, instant.weight), (b, 1.));
        assert!(previous.is_none() && !highlight.animating());
    }
}

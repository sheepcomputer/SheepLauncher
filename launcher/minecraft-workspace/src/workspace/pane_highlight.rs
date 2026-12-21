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
                    // Smoothstep is symmetric. Reverse a fade at its current opacity.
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
        // Underdamped step response. The first peak is 1.8% past the
        // destination at 135 ms, then the outline settles in one pass.
        let phase = elapsed.as_secs_f32() / 0.135;
        let (sin, cos) = (std::f32::consts::PI * phase).sin_cos();
        let t = 1. - (-4. * phase).exp() * (cos + 4. / std::f32::consts::PI * sin);
        // The pane area already excludes the launcher padding. Let the inner
        // edge rebound, but ease the outer edge to rest at the spring peak.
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
    use std::time::Duration;

    #[test]
    fn changes_focus_without_affecting_layout() {
        let mut tabs = Tabs::new();
        let a = tabs.selected().clone();
        let b = tabs.split(Direction::Right);
        let layout = tabs.layout(801., 500.);
        let left = layout.rect(&a).unwrap();
        let right = layout.rect(&b).unwrap();
        let now = Instant::now();
        for mode in [
            HighlightAnimation::Fade,
            HighlightAnimation::Move,
            HighlightAnimation::Off,
        ] {
            let mut h = Highlight::default();
            h.layers(&layout, &a, left, mode, now);
            assert!(!h.animating());
            h.layers(&layout, &b, right, mode, now);
            let (active, old) = h.layers(&layout, &b, right, mode, now + Duration::from_millis(80));
            match mode {
                HighlightAnimation::Fade => {
                    let previous = old.unwrap();
                    assert_eq!(previous.rect, left);
                    assert_eq!(active.rect, right);
                    assert_eq!(active.weight, 0.5);
                    assert_eq!(previous.weight, 0.5);
                }
                HighlightAnimation::Move => {
                    assert!(old.is_none());
                    assert!((0.88..0.94).contains(&(active.rect.x / right.x)));
                }
                HighlightAnimation::Off => {
                    assert_eq!(active.rect, right);
                    assert!(!h.animating());
                }
            }
            if mode == HighlightAnimation::Move {
                let rebound = h
                    .layers(&layout, &b, right, mode, now + Duration::from_millis(135))
                    .0;
                assert!((1.017..1.021).contains(&(rebound.rect.x / right.x)));
                let settling = h
                    .layers(&layout, &b, right, mode, now + Duration::from_millis(200))
                    .0;
                assert!((1.0..1.005).contains(&(settling.rect.x / right.x)));
            }
            let (active, old) = h.layers(&layout, &b, right, mode, now + MOVE_DURATION);
            assert_eq!(active.rect, right);
            assert_eq!(active.weight, 1.);
            assert!(old.is_none() && !h.animating());
        }
    }

    #[test]
    fn move_keeps_all_four_edges_inside_the_padded_area() {
        let start = Instant::now();
        for (x, y) in [(0., 0.), (0., 0.5), (0.5, 0.), (0.5, 0.5)] {
            let from = Layer::new(PaneRect {
                x: 0.5 - x,
                y: 0.5 - y,
                width: 0.5,
                height: 0.5,
            });
            let target = Layer::new(PaneRect {
                x,
                y,
                width: 0.5,
                height: 0.5,
            });
            let motion = Transition { from, start };
            for ms in 0..=240 {
                let layer = motion.position(target, start + Duration::from_millis(ms));
                let r = layer.rect;
                assert!(r.x >= 0. && r.y >= 0.);
                assert!(r.x + r.width <= 1. && r.y + r.height <= 1.);
                assert!((0.0..=1.0).contains(&layer.inner_top));
                assert!((0.0..=1.0).contains(&layer.inner_left));
                if ms >= 135 {
                    assert_eq!(if x == 0. { r.x } else { r.x + r.width }, 2. * x);
                    assert_eq!(if y == 0. { r.y } else { r.y + r.height }, 2. * y);
                }
            }
        }
    }

    #[test]
    fn reversing_fade_preserves_both_opacities() {
        let mut tabs = Tabs::new();
        let a = tabs.selected().clone();
        let b = tabs.split(Direction::Down);
        let layout = tabs.layout(801., 500.);
        let top = layout.rect(&a).unwrap();
        let bottom = layout.rect(&b).unwrap();
        let start = Instant::now();
        let now = start + Duration::from_millis(40);
        let mut h = Highlight::default();
        let mode = HighlightAnimation::Fade;
        h.layers(&layout, &a, top, mode, start);
        h.layers(&layout, &b, bottom, mode, start);
        let (active, previous) = h.layers(&layout, &b, bottom, mode, now);
        let (reverse, fading) = h.layers(&layout, &a, top, mode, now);
        assert_eq!(reverse.weight, previous.unwrap().weight);
        assert_eq!(fading.unwrap().weight, active.weight);
    }

    #[test]
    fn redirect_move_from_current_frame_and_cancel_on_layout_change() {
        let mut tabs = Tabs::new();
        let a = tabs.selected().clone();
        let b = tabs.split(Direction::Down);
        let layout = tabs.layout(801., 500.);
        let top = layout.rect(&a).unwrap();
        let bottom = layout.rect(&b).unwrap();
        let start = Instant::now();
        let halfway = start + Duration::from_millis(80);
        let mut h = Highlight::default();
        let mode = HighlightAnimation::Move;
        h.layers(&layout, &a, top, mode, start);
        h.layers(&layout, &b, bottom, mode, start);
        let mid = h.layers(&layout, &b, bottom, mode, halfway).0;
        let reverse = h.layers(&layout, &a, top, mode, halfway).0;
        assert_eq!(mid.rect, reverse.rect);
        assert!((mid.inner_top - 0.896).abs() < 0.01);
        assert_eq!(mid.inner_top, reverse.inner_top);
        let resized = PaneRect {
            height: 0.25,
            ..top
        };
        assert_eq!(
            h.layers(&layout, &a, resized, mode, halfway).0.rect,
            resized
        );
        assert!(!h.animating());
    }
}

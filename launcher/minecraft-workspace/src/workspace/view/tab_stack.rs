use image::{Frame, Rgba, RgbaImage};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, Div, ImageId, ImageSource, IntoElement, RenderImage, SharedString, StyledImage, Window,
    div, img, prelude::*, px,
};

use super::Tab;
use crate::{icons::rounded_icon, workspace::tab_icons::SIDE};

const STEP: f32 = 7.;
const UPWARD_STEP: f32 = 3.;
const SHRINK: f32 = 2.;
const CORNER_RADIUS: f32 = 4.5;
const FADE: Duration = Duration::from_millis(150);
pub(in crate::workspace) const TITLE_GAP: f32 = 6.;

#[derive(Clone, IntoElement)]
pub(super) struct TabLabel {
    pub(super) title: SharedString,
    pub(super) pane: Tab,
    pub(super) front: Option<ImageSource>,
    pub(super) front_grayscale: bool,
    pub(super) rear_grayscale: bool,
    pub(super) behind: Vec<ImageSource>,
    pub(super) stack_upward: bool,
    pub(super) animate_appearance: bool,
    pub(super) ghost: bool,
}

pub(super) fn card(source: ImageSource, scale: f32) -> Div {
    render_card(source, scale, false)
}

fn render_card(source: ImageSource, scale: f32, grayscale: bool) -> Div {
    let side = SIDE as f32 * scale;
    div().relative().flex_none().size(px(side)).child(
        rounded_icon(source, px(CORNER_RADIUS * scale))
            .grayscale(grayscale)
            .absolute()
            .size_full(),
    )
}

fn rear_layer(source: ImageSource, depth: usize, top: f32, grayscale: bool) -> Div {
    let d = depth as f32;
    let side = SIDE as f32 - SHRINK * d;
    let scale = side / SIDE as f32;
    div()
        .absolute()
        .top(px(top))
        .size(px(side))
        .child(render_card(source, scale, grayscale))
}

fn entrance_easing(t: f32) -> f32 {
    t * (2. - t)
}

fn stack_front(source: &RenderImage, scale: u32, stack_upward: bool) -> Arc<RenderImage> {
    let size = source.size(0);
    let (width, height) = (usize::from(size.width), usize::from(size.height));
    let bytes = source.as_bytes(0).expect("decoded tab artwork");
    let (sin, cos) = if stack_upward {
        (0., 1.)
    } else {
        7_f32.to_radians().sin_cos()
    };
    let half = SIDE as f32 / 2.;
    let corner_center = half - CORNER_RADIUS;
    let side = SIDE * scale;
    const SAMPLES: u32 = 4;
    let coord = |p, i| (p as f32 + (i as f32 + 0.5) / SAMPLES as f32) / scale as f32 - half;
    let image = RgbaImage::from_fn(side, side, |x, y| {
        let mut sum = [0_u32; 4];
        for j in 0..SAMPLES {
            for i in 0..SAMPLES {
                let (x, y) = (coord(x, i), coord(y, j));
                let (u, v) = (cos * x - sin * y, sin * x + cos * y);
                let corner_x = (u.abs() - corner_center).max(0.);
                let corner_y = (v.abs() - corner_center).max(0.);
                if corner_x * corner_x + corner_y * corner_y >= CORNER_RADIUS * CORNER_RADIUS {
                    continue;
                }
                let col = (((u / half + 1.) * 0.5 * width as f32) as usize).min(width - 1);
                let row = (((v / half + 1.) * 0.5 * height as f32) as usize).min(height - 1);
                let offset = 4 * (row * width + col);
                let alpha = u32::from(bytes[offset + 3]);
                for c in 0..3 {
                    sum[c] += u32::from(bytes[offset + c]) * alpha;
                }
                sum[3] += alpha;
            }
        }
        let alpha = sum[3].max(1);
        let channel = |c: usize| ((sum[c] + alpha / 2) / alpha) as u8;
        Rgba([
            channel(0),
            channel(1),
            channel(2),
            (sum[3] / (SAMPLES * SAMPLES)) as u8,
        ])
    });
    Arc::new(RenderImage::new([Frame::new(image)]))
}

fn artwork(source: &ImageSource, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    match source {
        ImageSource::Image(image) => image.clone().use_render_image(window, cx),
        ImageSource::Render(image) => Some(image.clone()),
        ImageSource::Resource(resource) => window
            .use_asset::<gpui::ImgResourceLoader>(resource, cx)?
            .ok(),
        ImageSource::Custom(load) => load(window, cx)?.ok(),
    }
}

pub(super) const GHOST_OPACITY: f32 = 0.16;

fn dim_artwork(
    source: &ImageSource,
    index: usize,
    window: &mut Window,
    cx: &mut App,
) -> ImageSource {
    let Some(image) = artwork(source, window, cx) else {
        return source.clone();
    };
    let size = image.size(0);
    let (width, height) = (usize::from(size.width), usize::from(size.height));
    let Some(bytes) = image.as_bytes(0).filter(|_| width > 0 && height > 0) else {
        return source.clone();
    };
    let bg = crate::workspace::theme::launcher_color();
    let side = SIDE * window.scale_factor().ceil().clamp(1., 3.) as u32;
    let key = (image.id, u32::from(bg), side);
    window.with_global_id(("ghost-artwork", index).into(), |id, window| {
        window.with_element_state(
            id,
            |cached: Option<((ImageId, u32, u32), Arc<RenderImage>)>, _| {
                let (_, result) = cached
                    .filter(|(previous, _)| *previous == key)
                    .unwrap_or_else(|| {
                        let target = [bg.b, bg.g, bg.r];
                        let pixels = RgbaImage::from_fn(side, side, |x, y| {
                            let source_x = x as usize * width / side as usize;
                            let source_y = y as usize * height / side as usize;
                            let offset = (source_y * width + source_x) * 4;
                            let channel = |i: usize| {
                                (f32::from(bytes[offset + i]) * GHOST_OPACITY
                                    + target[i] * 255. * (1. - GHOST_OPACITY))
                                    .round() as u8
                            };
                            Rgba([channel(0), channel(1), channel(2), bytes[offset + 3]])
                        });
                        (key, Arc::new(RenderImage::new([Frame::new(pixels)])))
                    });
                (ImageSource::Render(result.clone()), (key, result))
            },
        )
    })
}

struct Front {
    pane: Tab,
    key: (ImageId, u32, bool),
    image: Arc<RenderImage>,
    outgoing: Option<(Arc<RenderImage>, Instant)>,
}

impl Front {
    fn update(
        &mut self,
        pane: &Tab,
        key: (ImageId, u32, bool),
        render: impl FnOnce() -> Arc<RenderImage>,
        now: Instant,
        animate: bool,
    ) -> Option<(Arc<RenderImage>, f32)> {
        if self.key == key && self.pane != *pane {
            self.outgoing = None;
        } else if self.key != key {
            let next = render();
            self.outgoing =
                (animate && self.pane != *pane && self.image.as_bytes(0) != next.as_bytes(0))
                    .then(|| (self.image.clone(), now));
            self.key = key;
            self.image = next;
        }
        if self.pane != *pane {
            self.pane = pane.clone();
        }
        let (previous, start) = self.outgoing.as_ref()?;
        let elapsed = now.duration_since(*start);
        if !animate || elapsed >= FADE {
            self.outgoing = None;
            return None;
        }
        let t = elapsed.as_secs_f32() / FADE.as_secs_f32();
        Some((previous.clone(), t * t * (3. - 2. * t)))
    }
}

impl TabLabel {
    fn front_top(&self) -> f32 {
        if self.stack_upward && !self.behind.is_empty() {
            UPWARD_STEP * self.behind.len() as f32
        } else {
            2.
        }
    }

    fn front_layer(
        &self,
        source: &ImageSource,
        top: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let layer = div().absolute().top(px(top)).size(px(SIDE as f32));
        if self.behind.is_empty() {
            return layer.child(render_card(source.clone(), 1., self.front_grayscale));
        }
        let Some(source) = artwork(source, window, cx)
            .filter(|s| s.frame_count() == 1 && s.size(0).width.0 > 0 && s.size(0).height.0 > 0)
        else {
            return layer.child(render_card(source.clone(), 1., self.front_grayscale));
        };
        let scale = window.scale_factor().ceil().clamp(1., 3.) as u32;
        let key = (source.id, scale, self.stack_upward);
        let render = || stack_front(&source, scale, self.stack_upward);
        let animate = self.animate_appearance && !self.ghost && !cx.reduce_motion();
        window.with_global_id("stack-front".into(), |id, window| {
            window.with_element_state(id, |state: Option<Front>, window| {
                let mut front = state.unwrap_or_else(|| Front {
                    pane: self.pane.clone(),
                    key,
                    image: render(),
                    outgoing: None,
                });
                let fade = front.update(&self.pane, key, render, Instant::now(), animate);
                let icon = |image: Arc<RenderImage>| {
                    div()
                        .absolute()
                        .size_full()
                        .child(img(image).grayscale(self.front_grayscale).size_full())
                };
                let current = icon(front.image.clone());
                let layer = if let Some((previous, opacity)) = fade {
                    window.request_animation_frame();
                    layer
                        .child(icon(previous).opacity(1. - opacity))
                        .child(current.opacity(opacity))
                } else {
                    layer.child(current)
                };
                (layer, front)
            })
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
struct StackLayout {
    width: f32,
    front_top: f32,
}

struct StackMotion {
    from: StackLayout,
    to: StackLayout,
    started: Instant,
    arrivals: Vec<Option<Instant>>,
}

fn entrance_progress(started: Instant, now: Instant) -> f32 {
    entrance_easing((now.duration_since(started).as_secs_f32() / FADE.as_secs_f32()).min(1.))
}

impl StackMotion {
    fn layout(&self, now: Instant) -> StackLayout {
        let t = entrance_progress(self.started, now);
        if t >= 1. {
            return self.to;
        }
        StackLayout {
            width: self.from.width + (self.to.width - self.from.width) * t,
            front_top: self.from.front_top + (self.to.front_top - self.from.front_top) * t,
        }
    }

    fn new(target: StackLayout, count: usize, now: Instant) -> Self {
        Self {
            from: target,
            to: target,
            started: now,
            arrivals: vec![None; count],
        }
    }

    fn update(
        &mut self,
        target: StackLayout,
        count: usize,
        animate: bool,
        now: Instant,
    ) -> (StackLayout, Vec<f32>) {
        if !animate {
            self.from = target;
            self.to = target;
            self.arrivals.clear();
            self.arrivals.resize(count, None);
        } else {
            if self.to != target {
                self.from = self.layout(now);
                self.to = target;
                self.started = now;
            }
            self.arrivals.resize(count, Some(now));
        }
        let progress = self
            .arrivals
            .iter_mut()
            .map(|arrival| {
                let progress = arrival.map_or(1., |started| entrance_progress(started, now));
                if progress >= 1. {
                    *arrival = None;
                }
                progress
            })
            .collect();
        (self.layout(now), progress)
    }
}

fn artwork_motion(
    target: StackLayout,
    count: usize,
    animate: bool,
    window: &mut Window,
) -> (StackLayout, Vec<f32>) {
    let now = Instant::now();
    window.with_global_id("tab-title-offset".into(), |id, window| {
        window.with_element_state(id, |state: Option<StackMotion>, window| {
            let mut motion = state.unwrap_or_else(|| StackMotion::new(target, count, now));
            let (layout, progress) = motion.update(target, count, animate, now);
            if layout != target || progress.iter().any(|&value| value < 1.) {
                window.request_animation_frame();
            }
            ((layout, progress), motion)
        })
    })
}

impl RenderOnce for TabLabel {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.ghost {
            if let Some(front) = &mut self.front {
                *front = dim_artwork(front, 0, window, cx);
            }
            for (index, rear) in self.behind.iter_mut().enumerate() {
                *rear = dim_artwork(rear, index + 1, window, cx);
            }
        }
        let animate = self.animate_appearance && !self.ghost && !cx.reduce_motion();
        let stack_upward = self.stack_upward;
        let front_top = self.front_top();
        let target = if self.front.is_some() {
            let spread = if stack_upward {
                0.
            } else {
                (STEP - SHRINK) * self.behind.len() as f32
            };
            SIDE as f32 + spread + TITLE_GAP
        } else {
            0.
        };
        let count = if self.front.is_some() {
            1 + self.behind.len()
        } else {
            0
        };
        let (StackLayout { width, front_top }, progress) = artwork_motion(
            StackLayout {
                width: target,
                front_top,
            },
            count,
            animate,
            window,
        );
        let height = SIDE as f32 + if stack_upward { front_top.max(4.) } else { 4. };
        let mut stack = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .overflow_hidden();
        if let Some(source) = self.front.as_ref() {
            let front = self
                .front_layer(source, front_top, window, cx)
                .left_0()
                .opacity(progress[0]);
            stack = stack
                .children(
                    self.behind
                        .into_iter()
                        .enumerate()
                        .rev()
                        .map(|(index, icon)| {
                            let depth = index + 1;
                            let offset = SHRINK * depth as f32 / 2.;
                            let (left, top) = if stack_upward {
                                (offset, front_top - UPWARD_STEP * depth as f32)
                            } else {
                                (STEP * depth as f32, front_top + offset)
                            };
                            let arrival = progress[depth];
                            rear_layer(icon, depth, top, self.rear_grayscale)
                                .left(px(left - 3. * (1. - arrival)))
                                .opacity(arrival)
                        }),
                )
                .child(front);
        }
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .child(stack)
            .child(div().flex_1().min_w_0().truncate().child(self.title))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_icons_preserves_existing_opacity_and_moves_title_smoothly() {
        let now = Instant::now();
        let original = StackLayout {
            width: 24.,
            front_top: 2.,
        };
        let expanded = StackLayout {
            width: 29.,
            front_top: 2.,
        };
        let mut motion = StackMotion::new(original, 1, now);
        assert!(motion.update(original, 1, true, now) == (original, vec![1.]));
        assert!(motion.update(expanded, 2, true, now) == (original, vec![1., 0.]));
        let (halfway, opacity) = motion.update(expanded, 2, true, now + FADE / 2);
        assert!(halfway.width > original.width && halfway.width < expanded.width);
        assert_eq!(opacity, vec![1., 0.75]);
        assert!(motion.update(expanded, 2, true, now + FADE) == (expanded, vec![1., 1.]));
    }

    #[test]
    fn adding_a_side_icon_animates_even_when_title_width_stays_constant() {
        let now = Instant::now();
        let original = StackLayout {
            width: 24.,
            front_top: 3.,
        };
        let expanded = StackLayout {
            width: 24.,
            front_top: 6.,
        };
        let mut motion = StackMotion::new(original, 2, now);
        let (layout, opacity) = motion.update(expanded, 3, true, now);
        assert!(layout == original);
        assert_eq!(opacity, vec![1., 1., 0.]);
        let (layout, opacity) = motion.update(expanded, 3, true, now + FADE / 2);
        assert_eq!(layout.width, original.width);
        assert!(layout.front_top > original.front_top && layout.front_top < expanded.front_top);
        assert_eq!(opacity, vec![1., 1., 0.75]);
    }

    #[test]
    fn drag_handoff_does_not_restart_existing_icon_animations() {
        let now = Instant::now();
        let layout = StackLayout {
            width: 29.,
            front_top: 2.,
        };
        let mut motion = StackMotion::new(layout, 2, now);
        assert!(motion.update(layout, 2, false, now) == (layout, vec![1., 1.]));
        assert!(motion.update(layout, 2, true, now + FADE / 2) == (layout, vec![1., 1.]));
        let mut remounted = StackMotion::new(layout, 2, now + FADE);
        assert!(remounted.update(layout, 2, true, now + FADE) == (layout, vec![1., 1.]));
    }
}

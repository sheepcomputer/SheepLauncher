use image::{Frame, Rgba, RgbaImage};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, ImageId, ImageSource, IntoElement, RenderImage,
    SharedString, StyledImage, Window, div, img, prelude::*, px,
};

use super::Tab;
use crate::{icons::rounded_icon, workspace::tab_icons::SIDE};

const STEP: f32 = 7.;
const UPWARD_STEP: f32 = 3.;
const SHRINK: f32 = 2.;
const CORNER_RADIUS: f32 = 4.5;
const FADE: Duration = Duration::from_millis(150);
pub(super) const TITLE_GAP: f32 = 6.;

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

fn place_icon(layer: Div, depth: usize, left: f32, animate: bool) -> AnyElement {
    if !animate {
        return layer.left(px(left)).into_any_element();
    }
    layer
        .with_animation(
            ("tab-icon-appearance", depth),
            Animation::new(FADE).with_easing(entrance_easing),
            move |layer, progress| {
                layer
                    .opacity(progress)
                    .left(px(left - 3. * (1. - progress)))
            },
        )
        .into_any_element()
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

    fn front_layer(&self, source: &ImageSource, window: &mut Window, cx: &mut App) -> Div {
        let layer = div()
            .absolute()
            .top(px(self.front_top()))
            .size(px(SIDE as f32));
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
        let animate = !self.ghost && !cx.reduce_motion();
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

struct TitleOffset {
    from: f32,
    to: f32,
    started: Instant,
}

impl TitleOffset {
    fn width(&self, now: Instant) -> f32 {
        let elapsed = now.duration_since(self.started);
        if elapsed >= FADE {
            return self.to;
        }
        let progress = elapsed.as_secs_f32() / FADE.as_secs_f32();
        self.from + (self.to - self.from) * entrance_easing(progress)
    }
}

fn artwork_slot_width(target: f32, animate: bool, window: &mut Window) -> f32 {
    let now = Instant::now();
    window.with_global_id("tab-title-offset".into(), |id, window| {
        window.with_element_state(id, |state: Option<TitleOffset>, window| {
            let mut offset = state.unwrap_or(TitleOffset {
                from: 0.,
                to: target,
                started: now,
            });
            if !animate {
                offset.from = target;
                offset.to = target;
            } else if offset.to != target {
                offset = TitleOffset {
                    from: offset.width(now),
                    to: target,
                    started: now,
                };
            }
            let width = offset.width(now);
            if width != target {
                window.request_animation_frame();
            }
            (width, offset)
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
        let width = artwork_slot_width(target, animate, window);
        let height = SIDE as f32 + if stack_upward { front_top.max(4.) } else { 4. };
        let mut stack = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .overflow_hidden();
        if let Some(source) = self.front.as_ref() {
            let front = place_icon(self.front_layer(source, window, cx), 0, 0., animate);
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
                            place_icon(
                                rear_layer(icon, depth, top, self.rear_grayscale),
                                depth,
                                left,
                                animate,
                            )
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

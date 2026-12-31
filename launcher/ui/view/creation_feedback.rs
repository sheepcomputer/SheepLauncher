use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use image::{Frame, GrayImage, Rgba, RgbaImage};

use gpui::{
    Animation, AnimationExt, Bounds, Context, Corners, Div, ImageSource, Pixels, RenderImage, Role,
    SharedString, Stateful, canvas, div, prelude::*, relative,
};

use super::{INSTANCE_CORNER_RADIUS, Workspace, color, control, pane_units};
use crate::workspace::{
    creation::feedback::{CreationPreview, PendingCreation},
    preferences::translate,
};

#[derive(Default)]
pub(in crate::workspace) struct PreviewReveal {
    height: Cell<Option<Pixels>>,
    offset: Cell<Option<Pixels>>,
}

impl PreviewReveal {
    pub(in crate::workspace) fn request(&self) {
        self.height.set(None);
    }

    pub(super) fn offset(
        &self,
        viewport: Bounds<Pixels>,
        card: Bounds<Pixels>,
        offset: Pixels,
    ) -> Pixels {
        let height = card.size.height;
        if self.height.get() == Some(height) || self.offset.get().is_some_and(|last| last != offset)
        {
            return offset;
        }
        let offset = if height > viewport.size.height || card.bottom() > viewport.bottom() {
            offset + viewport.bottom() - card.bottom()
        } else if card.top() < viewport.top() {
            offset + viewport.top() - card.top()
        } else {
            offset
        };
        self.height.set(Some(height));
        self.offset.set(Some(offset));
        offset
    }
}

impl Workspace {
    pub(super) fn creating_tile(
        &self,
        pending: &PendingCreation,
        cx: Option<&Context<Self>>,
    ) -> Stateful<Div> {
        let animated = !pending.refresh_failed && cx.is_some_and(|cx| !cx.reduce_motion());
        let status = if pending.refresh_failed {
            translate("Instance created. Refresh the library to see it.")
        } else if pending.created_id.is_some() {
            translate("Refreshing library…")
        } else if pending.archive {
            self.archive_import_status()
        } else {
            translate("Creating instance…")
        };
        let id = format!("pane/{}/creating-instance", pending.preview.pane);
        let tile = self.creation_preview_tile(&pending.preview, id, status.clone(), animated);
        let tile = tile.when_some(cx.filter(|_| pending.refresh_failed), |tile, cx| {
            tile.child(div().text_xs().child(status.clone()))
                .child(
                    control(
                        "creation-retry-refresh",
                        "Refresh Library",
                        self.sheep_backend().is_some(),
                    )
                    .on_workspace_action(cx, |this, _, cx| this.retry_creation_refresh(cx)),
                )
                .child(
                    control("creation-dismiss-refresh", "Dismiss", true).on_workspace_action(
                        cx,
                        |this, _, cx| {
                            if this
                                .sheep
                                .creating
                                .as_ref()
                                .is_some_and(|pending| pending.refresh_failed)
                            {
                                this.sheep.creating = None;
                                cx.notify();
                            }
                        },
                    ),
                )
        });
        tile.when_some(
            cx.filter(|_| pending.archive && !pending.refresh_failed),
            |tile, cx| {
                tile.child(
                    div()
                        .id("creation-import-status")
                        .accessibility_id("creation-import-status")
                        .role(Role::Status)
                        .aria_label(status.clone())
                        .text_xs()
                        .text_color(color("window.mutedText"))
                        .child(status),
                )
                .children(self.archive_progress("creation-import-progress"))
                .map(|tile| {
                    let can_cancel = self.sheep.archive_download.is_some()
                        || self.archive_can_cancel_extraction();
                    tile.child(
                        control("creation-import-cancel", "Cancel", can_cancel)
                            .on_workspace_action(cx, |this, _, cx| {
                                if this.cancel_archive_download() {
                                    this.restore_creation(None, cx);
                                } else {
                                    this.cancel_archive_extraction(cx);
                                }
                            }),
                    )
                })
            },
        )
    }
    pub(super) fn creation_preview_tile(
        &self,
        preview: &CreationPreview,
        id: String,
        status: SharedString,
        animated: bool,
    ) -> Stateful<Div> {
        let icon = div()
            .relative()
            .overflow_hidden()
            .child(
                crate::icons::instance_thumbnail(
                    preview.artwork.clone(),
                    pane_units(INSTANCE_CORNER_RADIUS).into(),
                )
                .size_full()
                .opacity(0.56),
            )
            .when(animated, |icon| {
                icon.child(artwork_shine(
                    preview.artwork.clone(),
                    preview.shine.clone(),
                ))
            });
        let title = Self::instance_title(preview.name.clone())
            .relative()
            .text_color(color("window.accentText").opacity(0.65))
            .when(animated, |title| {
                let name = preview.name.clone();
                title.child(title_shine(move || Workspace::instance_title(name.clone())))
            });
        self.instance_card(
            div()
                .id(id.clone())
                .accessibility_id(id)
                .role(Role::Status)
                .aria_label(format!("{} · {status}", preview.name))
                .aria_description(status.clone()),
            icon,
            title,
            false,
            false,
        )
    }
}
const SHINE_MS: u32 = 2000;
const SHINE_FRAMES: usize = 120;
const PEAK_OPACITY: f32 = 0.38;
const HALF_WIDTH: f32 = 0.2;
const SWEEP_MARGIN: f32 = 0.34;

fn sweep(phase: f32) -> f32 {
    let eased = phase * 0.6 + (1. - (std::f32::consts::PI * phase).cos()) * 0.2;
    eased * (1. + 2. * SWEEP_MARGIN) - SWEEP_MARGIN
}

fn highlight(distance: f32) -> f32 {
    let fade = ((HALF_WIDTH - distance.abs()) / (HALF_WIDTH * 0.8)).clamp(0., 1.);
    fade * fade * (3. - 2. * fade)
}

fn shine_animation() -> Animation {
    Animation::new(Duration::from_millis(u64::from(SHINE_MS))).repeat()
}

pub(super) fn artwork_shine(source: ImageSource, shine: Rc<IconShine>) -> impl IntoElement {
    div().absolute().inset_0().with_animation(
        "creation-icon-shine",
        shine_animation(),
        move |overlay, phase| {
            let source = source.clone();
            let shine = shine.clone();
            overlay.child(
                canvas(
                    move |_, window, cx| {
                        if shine.alpha.get().is_none() {
                            let image = crate::icons::resolve_artwork(&source, window, cx)?;
                            let sheep = matches!(&source, ImageSource::Resource(gpui::Resource::Embedded(key))
                                if key.as_ref() == crate::icons::INSTANCE_GRASS);
                            let _ = shine.alpha.set(icon_alpha(&image, sheep)?);
                        }
                        shine.frame(phase)
                    },
                    move |bounds, frame, window, _| {
                        if let Some(frame) = frame {
                            let radius =
                                pane_units(INSTANCE_CORNER_RADIUS).to_pixels(window.rem_size());
                            let _ = window.paint_image(
                                bounds,
                                bounds,
                                Corners::all(radius),
                                frame,
                                0,
                                false,
                            );
                        }
                    },
                )
                .size_full(),
            )
        },
    )
}

pub(super) fn title_shine(text: impl Fn() -> Div + 'static) -> impl IntoElement {
    const STRIPS: usize = 16;
    const WIDTH: f32 = 2. * HALF_WIDTH / STRIPS as f32;
    div().absolute().inset_0().overflow_hidden().with_animation(
        "title-shine",
        shine_animation(),
        move |overlay, phase| {
            let center = sweep(phase);
            overlay.children((0..STRIPS).filter_map(|i| {
                let x = center - HALF_WIDTH + i as f32 * WIDTH;
                if x >= 1. || x + WIDTH <= 0. {
                    return None;
                }
                let strength = highlight(x + WIDTH / 2. - center);
                Some(
                    div()
                        .absolute()
                        .left(relative(x))
                        .w(relative(WIDTH))
                        .h_full()
                        .overflow_hidden()
                        .child(
                            text()
                                .absolute()
                                .left(relative(-x / WIDTH))
                                .w(relative(1. / WIDTH))
                                .text_color(color("window.text"))
                                .opacity(0.85 * strength),
                        ),
                )
            }))
        },
    )
}

pub(in crate::workspace) struct IconShine {
    alpha: OnceCell<GrayImage>,
    frames: [OnceCell<Arc<RenderImage>>; SHINE_FRAMES],
}

impl Default for IconShine {
    fn default() -> Self {
        Self {
            alpha: OnceCell::new(),
            frames: std::array::from_fn(|_| OnceCell::new()),
        }
    }
}

impl IconShine {
    fn frame(&self, phase: f32) -> Option<Arc<RenderImage>> {
        let alpha = self.alpha.get()?;
        let index = (phase * SHINE_FRAMES as f32).round() as usize % SHINE_FRAMES;
        let frame = self.frames[index].get_or_init(|| {
            let center = sweep(index as f32 / SHINE_FRAMES as f32);
            let side = alpha.width();
            let falloff = |distance: f32, spread: f32| (-0.5 * (distance / spread).powi(2)).exp();
            let columns = (0..side)
                .map(|x| falloff((x as f32 + 0.5) / side as f32 - center, 0.11))
                .collect::<Vec<_>>();
            let rows = (0..side)
                .map(|y| falloff((y as f32 + 0.5) / side as f32 - 0.5, 0.4))
                .collect::<Vec<_>>();
            let pixels = RgbaImage::from_fn(side, side, |x, y| {
                let strength = columns[x as usize] * rows[y as usize] * PEAK_OPACITY;
                let opacity = (f32::from(alpha.get_pixel(x, y)[0]) * strength).round() as u8;
                Rgba([255, 255, 255, opacity])
            });
            Arc::new(RenderImage::new([Frame::new(pixels)]))
        });
        Some(frame.clone())
    }
}

pub(super) fn icon_alpha(image: &RenderImage, sheep: bool) -> Option<GrayImage> {
    let size = image.size(0);
    let (width, height) = (u32::from(size.width), u32::from(size.height));
    let bytes = image.as_bytes(0)?;
    let crop = width.min(height);
    let side = crop.min(120);
    if side == 0 {
        return None;
    }
    let sample = |index: u32, length: u32| {
        let offset = (length - crop) as f32 / 2.;
        let position = offset + (index as f32 + 0.5) * crop as f32 / side as f32 - 0.5;
        let start = position.floor() as usize;
        (
            start,
            (start + 1).min(length as usize - 1),
            position.fract(),
        )
    };
    let opacity = |x: usize, y: usize| {
        let pixel = &bytes[(y * width as usize + x) * 4..];
        if sheep {
            const BACKGROUND_BLUE: f32 = 35.;
            const SHEEP_BLUE: f32 = 145.;
            let brightness = f32::from(pixel[0]);
            ((brightness - BACKGROUND_BLUE) / (SHEEP_BLUE - BACKGROUND_BLUE)).clamp(0., 1.) * 255.
        } else {
            f32::from(pixel[3])
        }
    };
    Some(GrayImage::from_fn(side, side, |x, y| {
        let (left, right, dx) = sample(x, width);
        let (top, bottom, dy) = sample(y, height);
        let upper = opacity(left, top) * (1. - dx) + opacity(right, top) * dx;
        let lower = opacity(left, bottom) * (1. - dx) + opacity(right, bottom) * dx;
        image::Luma([(upper * (1. - dy) + lower * dy).round() as u8])
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    fn bounds(top: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(top)), size(px(136.), px(height)))
    }

    #[test]
    fn pending_card_reveals_its_full_height_and_adjusts_for_progress() {
        let reveal = PreviewReveal::default();
        let viewport = bounds(40., 360.);
        let offset = reveal.offset(viewport, bounds(225., 220.), px(-80.));
        assert_eq!(offset, px(-125.));
        assert_eq!(
            reveal.offset(viewport, bounds(180., 229.), offset),
            px(-134.)
        );
        assert_eq!(
            reveal.offset(viewport, bounds(171., 229.), px(-134.)),
            px(-134.)
        );
    }

    #[test]
    fn pending_card_respects_manual_scroll_and_can_be_repositioned() {
        let reveal = PreviewReveal::default();
        let viewport = bounds(40., 360.);
        assert_eq!(
            reveal.offset(viewport, bounds(80., 220.), px(-80.)),
            px(-80.)
        );
        assert_eq!(
            reveal.offset(viewport, bounds(230., 229.), px(-30.)),
            px(-30.)
        );
        reveal.request();
        assert_eq!(
            reveal.offset(viewport, bounds(230., 229.), px(-30.)),
            px(-30.)
        );
        assert_eq!(
            reveal.offset(viewport, bounds(180., 229.), px(-80.)),
            px(-89.)
        );
    }

    #[test]
    fn short_viewport_prioritizes_the_pending_controls() {
        let reveal = PreviewReveal::default();
        assert_eq!(
            reveal.offset(bounds(40., 140.), bounds(12., 229.), px(-70.)),
            px(-131.)
        );
    }

    fn sample_shine(pixels: RgbaImage) -> IconShine {
        let image = RenderImage::new([Frame::new(pixels)]);
        let shine = IconShine::default();
        shine.alpha.set(icon_alpha(&image, false).unwrap()).unwrap();
        shine
    }

    #[test]
    fn sheep_shine_excludes_the_opaque_background() {
        let pixels = RgbaImage::from_fn(3, 3, |x, _| {
            Rgba(if x == 1 {
                [145, 140, 139, 255]
            } else {
                [35, 30, 28, 255]
            })
        });
        let image = RenderImage::new([Frame::new(pixels)]);
        let alpha = icon_alpha(&image, true).unwrap();
        assert_eq!(alpha.get_pixel(0, 1)[0], 0);
        assert_eq!(alpha.get_pixel(1, 1)[0], 255);
        assert_eq!(alpha.get_pixel(2, 1)[0], 0);
        assert_eq!(icon_alpha(&image, false).unwrap().get_pixel(0, 1)[0], 255);
    }

    #[test]
    fn shine_enters_from_the_left_without_a_center_flash() {
        let shine = sample_shine(RgbaImage::from_pixel(32, 32, Rgba([255; 4])));
        let animation = shine_animation();
        let first_phase = (animation.easing)(0.);
        let first = shine.frame(first_phase).unwrap();
        assert!(sweep(first_phase) + HALF_WIDTH <= 0.);
        assert!(
            first
                .as_bytes(0)
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] <= 1)
        );

        let entering = shine.frame((animation.easing)(0.2)).unwrap();
        let row = &entering.as_bytes(0).unwrap().as_chunks::<4>().0[16 * 32..17 * 32];
        assert!(row[0][3] > 20);
        assert_eq!(row[16][3], 0);
    }

    #[test]
    fn highlight_moves_right_with_soft_edges_and_no_tilt() {
        let shine = sample_shine(RgbaImage::from_pixel(33, 33, Rgba([255; 4])));
        let center = shine.frame(0.5).unwrap();
        let bytes = center.as_bytes(0).unwrap();
        let opacity = |x: usize, y: usize| bytes[(y * 33 + x) * 4 + 3];
        assert!(sweep(0.3) < sweep(0.5) && sweep(0.5) < sweep(0.7));
        for y in 0..33 {
            assert!(opacity(16, y) > opacity(15, y));
            assert_eq!(opacity(15, y), opacity(17, y));
        }
        assert!(opacity(16, 16) > opacity(16, 0));
        assert!(opacity(16, 16) > opacity(12, 16) && opacity(12, 16) > opacity(8, 16));
    }

    #[test]
    fn shine_centers_odd_rectangular_crops() {
        let pixels = RgbaImage::from_fn(4, 3, |x, _| Rgba([0, 0, 0, [0, 255, 255, 0][x as usize]]));
        let shine = sample_shine(pixels);
        let peak = |offset: usize| {
            (0..SHINE_FRAMES)
                .map(|i| {
                    shine
                        .frame(i as f32 / SHINE_FRAMES as f32)
                        .unwrap()
                        .as_bytes(0)
                        .unwrap()[offset]
                })
                .max()
                .unwrap()
        };
        assert_eq!(peak(19), 97);
        assert_eq!(peak(15), 49);
        assert_eq!(peak(23), 49);
    }

    #[test]
    fn shine_preserves_transparent_holes_and_soft_edges() {
        let pixels = RgbaImage::from_fn(5, 3, |_, y| Rgba([12, 34, 56, [255, 0, 128][y as usize]]));
        let shine = sample_shine(pixels);
        for index in 0..SHINE_FRAMES {
            let frame = shine.frame(index as f32 / SHINE_FRAMES as f32).unwrap();
            let bytes = frame.as_bytes(0).unwrap();
            for column in 0..3 {
                let alpha = |row: usize| bytes[(row * 3 + column) * 4 + 3];
                assert_eq!(alpha(1), 0);
                assert!(alpha(0) <= 97);
                assert!(alpha(2) <= 49);
            }
        }
        let frame = shine.frame(0.5).unwrap();
        let middle = frame.as_bytes(0).unwrap();
        assert!(middle[7] > middle[3] && middle[3] == middle[11]);
        assert!(middle[31] > 0);
    }
}

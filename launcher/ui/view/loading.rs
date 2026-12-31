use std::{cell::OnceCell, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    App, Div, ImageSource, IntoElement, Pixels, RenderImage, RenderOnce, Role, SharedString,
    Stateful, Task, Window, div, img, prelude::*, px,
};
use image::{Frame, Rgba, RgbaImage};

use super::creation_feedback::{IconShine, artwork_shine, icon_alpha};
use crate::icons::{INSTANCE_GRASS, resolve_artwork};

const REVEAL_DELAY: Duration = Duration::from_millis(180);
const ATLAS_EDGE_INSET: f32 = 1.;

thread_local! {
    static SHEEP_ARTWORK: OnceCell<Arc<RenderImage>> = const { OnceCell::new() };
    static SHEEP_SHINE: Rc<IconShine> = Rc::new(IconShine::default());
}

fn sheep_artwork() -> ImageSource {
    ImageSource::from(|window: &mut gpui::Window, cx: &mut App| {
        SHEEP_ARTWORK.with(|cache| {
            if let Some(image) = cache.get() {
                return Some(Ok(image.clone()));
            }
            let tile = resolve_artwork(&INSTANCE_GRASS.into(), window, cx)?;
            let mask = icon_alpha(&tile, true)?;
            let pixels = RgbaImage::from_fn(mask.width(), mask.height(), |x, y| {
                Rgba([145, 140, 139, mask.get_pixel(x, y)[0]])
            });
            let image = Arc::new(RenderImage::new([Frame::new(pixels)]));
            let _ = cache.set(image.clone());
            Some(Ok(image))
        })
    })
}

pub(in crate::workspace) fn centered_loading(
    id: &'static str,
    label: SharedString,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .child(loading_indicator(id, label, gpui::px(80.), cx))
}

pub(in crate::workspace) fn loading_indicator(
    id: &'static str,
    label: SharedString,
    size: Pixels,
    cx: &App,
) -> Stateful<Div> {
    artwork(id.into(), size, !cx.reduce_motion())
        .accessibility_id(id)
        .role(Role::ProgressIndicator)
        .aria_label(label)
}

pub(super) fn artwork(id: SharedString, size: Pixels, animated: bool) -> Stateful<Div> {
    div()
        .id(id.clone())
        .relative()
        .size(size)
        .flex_none()
        .child(
            div()
                .absolute()
                .inset(px(ATLAS_EDGE_INSET))
                .overflow_hidden()
                .child(LoadingArtwork { id, animated }),
        )
}

struct Reveal {
    visible: bool,
    _timer: Task<()>,
}

#[derive(IntoElement)]
struct LoadingArtwork {
    id: SharedString,
    animated: bool,
}

impl RenderOnce for LoadingArtwork {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let reveal = window.use_keyed_state(self.id, cx, |_, cx| {
            let timer = cx.spawn(async move |state, cx| {
                cx.background_executor().timer(REVEAL_DELAY).await;
                let _ = state.update(cx, |reveal: &mut Reveal, cx| {
                    reveal.visible = true;
                    cx.notify();
                });
            });
            Reveal {
                visible: false,
                _timer: timer,
            }
        });
        div()
            .absolute()
            .inset(px(-ATLAS_EDGE_INSET))
            .when(reveal.read(cx).visible, |icon| {
                let artwork = sheep_artwork();
                icon.child(img(artwork.clone()).size_full())
                    .when(self.animated, |icon| {
                        icon.child(artwork_shine(artwork, SHEEP_SHINE.with(Rc::clone)))
                    })
            })
    }
}

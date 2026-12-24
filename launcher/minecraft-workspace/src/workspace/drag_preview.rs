use gpui::{
    App, Div, Entity, Global, IntoElement, MouseButton, Pixels, Point, Render, Styled, Window,
    WindowId, div, prelude::*, px,
};

struct DragPress {
    window: WindowId,
    position: Point<Pixels>,
}

impl Global for DragPress {}

#[derive(Clone, Copy, Default)]
pub(super) struct Grab {
    pointer_at_start: Point<Pixels>,
    offset_at_start: Point<Pixels>,
    press: Point<Pixels>,
}

impl Grab {
    pub(super) fn press(self) -> Point<Pixels> {
        self.press
    }

    pub(super) fn offset(self) -> Point<Pixels> {
        self.offset_at_start + (self.press - self.pointer_at_start)
    }

    pub(super) fn origin(self, pointer: Point<Pixels>) -> Point<Pixels> {
        pointer - self.offset()
    }

    pub(super) fn gpui_origin(self, pointer: Point<Pixels>) -> Point<Pixels> {
        pointer - self.offset_at_start
    }

    pub(super) fn preview(self, content: impl Styled + IntoElement) -> Div {
        self.preview_translated(content, Point::default())
    }

    pub(super) fn preview_translated(
        self,
        content: impl Styled + IntoElement,
        translation: Point<Pixels>,
    ) -> Div {
        let adjustment = self.pointer_at_start - self.press + translation;
        let offset = self.offset();
        div().child(
            content
                .relative()
                .left(adjustment.x)
                .top(adjustment.y)
                .min_w(offset.x + px(4.))
                .min_h(offset.y + px(4.)),
        )
    }
}

pub(super) trait DragWithGrab: StatefulInteractiveElement {
    fn on_grab_drag<T: 'static, V: Render + 'static>(
        self,
        value: T,
        preview: impl Fn(&T, Grab, &mut Window, &mut App) -> Entity<V> + 'static,
    ) -> Self
    where
        Self: Sized,
    {
        self.on_mouse_down(MouseButton::Left, |event, window, cx| {
            cx.set_global(DragPress {
                window: window.window_handle().window_id(),
                position: event.position,
            });
        })
        .on_drag(value, move |value, offset, window, cx| {
            let pointer = window.mouse_position();
            let press = cx
                .try_global::<DragPress>()
                .filter(|press| press.window == window.window_handle().window_id())
                .map_or(pointer, |press| press.position);
            preview(
                value,
                Grab {
                    pointer_at_start: pointer,
                    offset_at_start: offset,
                    press,
                },
                window,
                cx,
            )
        })
    }
}

impl<T: StatefulInteractiveElement> DragWithGrab for T {}

pub(super) fn insertion_line(
    style: gpui::StyleRefinement,
    source: usize,
    target: usize,
) -> gpui::StyleRefinement {
    let style = style
        .border_0()
        .border_color(super::theme::color("window.accent"));
    if source < target {
        style.border_b_2()
    } else {
        style.border_t_2()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::point;

    #[test]
    fn preview_origin_keeps_mouse_down_offset_after_crossing_threshold() {
        let grab = Grab {
            pointer_at_start: point(px(84.), px(75.)),
            offset_at_start: point(px(34.), px(25.)),
            press: point(px(72.), px(71.)),
        };
        let pointer = point(px(111.), px(90.));
        assert_eq!(grab.offset(), point(px(22.), px(21.)));
        assert_eq!(grab.origin(pointer), point(px(89.), px(69.)));
        assert_eq!(
            grab.origin(pointer) - grab.gpui_origin(pointer),
            grab.pointer_at_start - grab.press(),
        );
    }
}

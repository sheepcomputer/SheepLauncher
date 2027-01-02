use super::{PaneRect, Tab, Workspace};
use crate::{
    platform,
    workspace::drag_preview::{DragWithGrab, Grab},
};
use gpui::{Context, Div, Pixels, Point, Render, Stateful, Window, div, prelude::*};
use std::time::Instant;

pub(in crate::workspace) struct FloatDrag {
    pane: Tab,
    grab: Grab,
    original: PaneRect,
    over_toolbar: bool,
    pointer: Point<Pixels>,
    hover_start: Instant,
    hover_from: f32,
    preview: f32,
    offset: [f32; 2],
}

pub(in crate::workspace) struct Rebound {
    pane: Tab,
    start: Instant,
    target: PaneRect,
    offset: [f32; 2],
}

struct LivePane;
impl Render for LivePane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn axis(origin: f32, size: f32, delta: f32, span: f32, insets: [f32; 2]) -> (f32, f32) {
    let span = span.max(1.);
    let end = 1. - size;
    let held = (origin + delta / span).clamp(-insets[0] / span, end + insets[1] / span);
    (held, held - held.clamp(0., end))
}

fn return_fraction(t: f32) -> f32 {
    (1. - t).powi(2) * (1. - 4. * t)
}

impl Workspace {
    pub(in crate::workspace) fn floating_game_gesture(&self) -> Option<u32> {
        let pane = self
            .floating_drag
            .as_ref()
            .map(|drag| &drag.pane)
            .or_else(|| self.rebound.as_ref().map(|bounce| &bounce.pane))
            .or_else(|| match &self.pane_resize.as_ref()?.kind {
                super::ResizeKind::Float { pane, .. } => Some(pane),
                _ => None,
            })?;
        if self.tabs.selected() != pane
            || self.tabs.is_zoomed()
            || self.tabs.floating_rect(pane).is_none()
        {
            return None;
        }
        Some(self.pane_session(pane)?.game.as_ref()?.id())
    }

    pub(super) fn preview_frame(&self, mut frame: PaneRect, preview: f32) -> PaneRect {
        if preview > 0. {
            let scale = 1. - 0.72 * preview;
            let before = frame;
            frame.width *= scale;
            frame.height *= scale;
            match self.toolbar.layout {
                crate::workspace::toolbar::Layout::Right => frame.x += before.width - frame.width,
                crate::workspace::toolbar::Layout::Below => frame.y += before.height - frame.height,
                _ => {}
            }
        }
        frame
    }

    pub(super) fn toggle_float(&mut self, pane: &Tab, [w, h]: [f32; 2]) -> bool {
        self.stop_rebound();
        if self.tabs.floating_rect(pane).is_some() {
            return self.tabs.set_floating_rect(pane, None);
        }
        if !self.tabs.has_split() {
            return false;
        }
        let Some(rect) = self.tabs.layout(w, h).rect(pane) else {
            return false;
        };
        let width = (rect.width * 0.82).max(280. / w.max(1.)).min(0.92);
        let height = (rect.height * 0.86).max(160. / h.max(1.)).min(0.92);
        self.tabs.set_floating_rect(
            pane,
            Some(PaneRect {
                x: (rect.x + (rect.width - width) * 0.5).clamp(0., 1. - width),
                y: (rect.y + (rect.height - height) * 0.5).clamp(0., 1. - height),
                width,
                height,
            }),
        )
    }

    pub(super) fn float_handle(
        &self,
        leaf: &Tab,
        handle: Stateful<Div>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let owner = cx.weak_entity();
        let pane = leaf.clone();
        handle.on_grab_drag(pane, move |pane, grab, window, cx| {
            let _ = owner.update(cx, |this, cx| {
                this.stop_rebound();
                let Some(original) = this.tabs.floating_rect(pane) else {
                    return;
                };
                this.dismiss_control_tooltip();
                this.pane_motion.clear();
                this.tabs.select(pane.clone());
                this.floating_drag = Some(FloatDrag {
                    pane: pane.clone(),
                    grab,
                    original,
                    over_toolbar: false,
                    pointer: window.mouse_position(),
                    hover_start: Instant::now(),
                    hover_from: 0.,
                    preview: 0.,
                    offset: [0.; 2],
                });
                this.publish_game_layout(false);
                this.drag_float(window.mouse_position(), cx);
                cx.notify();
            });
            cx.new(|_| LivePane)
        })
    }

    pub(in crate::workspace) fn drag_float(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let [w, h] = self.content_size();
        let [edge, top] = super::frame_insets(self.pane_appearance);
        let Some(drag) = &mut self.floating_drag else {
            return;
        };
        let mut rect = drag.original;
        let delta = position - drag.grab.press();
        (rect.x, drag.offset[0]) = axis(rect.x, rect.width, delta.x.into(), w, [edge, edge]);
        (rect.y, drag.offset[1]) = axis(rect.y, rect.height, delta.y.into(), h, [top, edge]);
        if self.tabs.set_floating_rect(&drag.pane, Some(rect)) {
            self.placement_pending = true;
            cx.notify();
        }
    }

    pub(in crate::workspace) fn finish_float_drag(&mut self, cancel: bool, cx: &mut Context<Self>) {
        let Some(drag) = self.floating_drag.take() else {
            return;
        };
        if cancel {
            self.tabs.set_floating_rect(&drag.pane, Some(drag.original));
        } else if drag.offset != [0.; 2]
            && let Some(mut target) = self.tabs.floating_rect(&drag.pane)
        {
            target.x = target.x.clamp(0., 1. - target.width);
            target.y = target.y.clamp(0., 1. - target.height);
            if self.pane_motion.enabled(platform::reduce_motion()) {
                self.rebound = Some(Rebound {
                    pane: drag.pane,
                    start: Instant::now(),
                    target,
                    offset: drag.offset,
                });
            } else {
                self.tabs.set_floating_rect(&drag.pane, Some(target));
            }
        }
        if self.rebound.is_some() && self.floating_game_gesture().is_some() {
            self.update_game_placement();
        } else {
            self.publish_selection();
        }
        cx.notify();
    }

    pub(in crate::workspace) fn hover_float_toolbar(
        &mut self,
        event: &gpui::DragMoveEvent<Tab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inside = event.bounds.contains(&event.event.position);
        if inside {
            self.scroll_dragged_tab(event.event.position, window);
        }
        let Some(drag) = &mut self.floating_drag else {
            return;
        };
        if inside {
            drag.pointer = event.event.position;
            cx.notify();
        }
        if drag.over_toolbar != inside {
            drag.over_toolbar = inside;
            drag.hover_start = Instant::now();
            drag.hover_from = drag.preview;
            cx.notify();
        }
    }

    pub(in crate::workspace) fn animate_float_preview(&mut self, window: &mut Window) {
        let Some(drag) = &mut self.floating_drag else {
            return;
        };
        let target = if drag.over_toolbar { 1. } else { 0. };
        if drag.preview == target {
            return;
        }
        let duration = self
            .pane_motion
            .duration()
            .filter(|_| !platform::reduce_motion())
            .map_or(0., |d| d.as_secs_f32().min(0.16));
        let t = if duration > 0. {
            drag.hover_start.elapsed().as_secs_f32() / duration
        } else {
            1.
        };
        drag.preview = if t >= 1. {
            target
        } else {
            window.request_animation_frame();
            let eased = t * t * (3. - 2. * t);
            drag.hover_from + (target - drag.hover_from) * eased
        };
        self.placement_pending = true;
    }

    pub(in crate::workspace) fn float_toolbar_pointer(&self) -> Option<Point<Pixels>> {
        self.float_tab_grab().map(|(pointer, _)| pointer)
    }

    pub(in crate::workspace) fn float_tab_grab(&self) -> Option<(Point<Pixels>, Grab)> {
        self.floating_drag
            .as_ref()
            .filter(|drag| drag.preview > 0.)
            .map(|drag| (drag.pointer, drag.grab))
    }

    pub(in crate::workspace) fn float_preview(&self, pane: &Tab) -> f32 {
        self.floating_drag
            .as_ref()
            .filter(|drag| &drag.pane == pane)
            .map_or(0., |drag| drag.preview)
    }

    pub(in crate::workspace) fn drop_float_on_toolbar(
        &mut self,
        pane: &Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = self.float_tab_position(window.mouse_position());
        let before = self
            .tabs
            .iter()
            .nth(index)
            .and_then(|tab| self.tabs.tab_id(tab));
        if self
            .floating_drag
            .as_ref()
            .is_some_and(|drag| &drag.pane == pane)
            && self.tabs.dock_in_new_tab(pane)
        {
            self.floating_drag = None;
            if let Some(target) = before
                && let Some(source) = self.tabs.tab_id(pane)
            {
                self.tabs.move_tab(source, target);
            }
            self.tab_scroll_handle.scroll_to_item(index);
            window.focus(&self.focus, cx);
            self.tab_selected(cx);
        }
    }

    fn stop_rebound(&mut self) {
        if let Some(bounce) = self.rebound.take()
            && self.tabs.floating_rect(&bounce.pane).is_some()
        {
            self.tabs
                .set_floating_rect(&bounce.pane, Some(bounce.target));
        }
    }

    pub(in crate::workspace) fn animate_rebound(&mut self, window: &mut Window) {
        let Some(bounce) = &self.rebound else { return };
        let t = self
            .pane_motion
            .duration()
            .filter(|_| !platform::reduce_motion())
            .map_or(1., |duration| {
                bounce.start.elapsed().as_secs_f32() / duration.as_secs_f32()
            });
        if t >= 1. || self.tabs.floating_rect(&bounce.pane).is_none() {
            self.stop_rebound();
            if self.live_drag_pid.is_some() {
                self.publish_selection();
                return;
            }
        } else {
            let strength = return_fraction(t);
            let mut rect = bounce.target;
            rect.x += bounce.offset[0] * strength;
            rect.y += bounce.offset[1] * strength;
            self.tabs.set_floating_rect(&bounce.pane, Some(rect));
            window.request_animation_frame();
        }
        self.update_game_placement();
    }
}

#[cfg(test)]
mod tests {
    use super::{axis, return_fraction};

    #[test]
    fn drag_reaches_outer_edges_and_returns_to_padding() {
        for span in [72., 1200.] {
            for size in [0.2, 0.92] {
                for delta in [-5000., -2., 0., 5., 5000.] {
                    let (held, offset) = axis((1. - size) * 0.5, size, delta, span, [4., 7.]);
                    let target = held.clamp(0., 1. - size);
                    for i in 0..=100 {
                        let position = target + offset * return_fraction(i as f32 / 100.);
                        assert!(
                            position >= -4. / span - 0.00001
                                && position <= 1. - size + 7. / span + 0.00001
                        );
                    }
                }
            }
        }
        assert_eq!(axis(0.25, 0.5, -1000., 1000., [4., 7.]), (-0.004, -0.004));
        assert_eq!(axis(0.25, 0.5, 1000., 1000., [0., 0.]), (0.5, 0.));
        assert_eq!(return_fraction(0.), 1.);
        assert_eq!(return_fraction(1.), 0.);
    }
}

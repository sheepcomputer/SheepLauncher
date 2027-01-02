use super::*;
use crate::workspace::tabs::MIN_PANE_EXTENT;

#[derive(Clone, Copy)]
pub(super) struct Grip {
    name: &'static str,
    x: i8,
    y: i8,
}

pub(super) const GRIPS: [Grip; 8] = [
    Grip::new("left", -1, 0),
    Grip::new("right", 1, 0),
    Grip::new("top", 0, -1),
    Grip::new("bottom", 0, 1),
    Grip::new("top-left", -1, -1),
    Grip::new("top-right", 1, -1),
    Grip::new("bottom-left", -1, 1),
    Grip::new("bottom-right", 1, 1),
];

fn resize_axis(origin: f32, length: f32, span: f32, side: i8, delta: f32) -> (f32, f32) {
    if side == 0 {
        return (origin, length);
    }
    let anchor = if side < 0 { origin + length } else { origin };
    let available = if side < 0 { anchor } else { 1. - anchor };
    let minimum = (MIN_PANE_EXTENT / span).min(length);
    let size = (length + f32::from(side) * delta / span).clamp(minimum, available.max(minimum));
    (
        if side < 0 {
            (anchor - size).max(0.)
        } else {
            origin
        },
        size,
    )
}

impl Grip {
    const fn new(name: &'static str, x: i8, y: i8) -> Self {
        Self { name, x, y }
    }

    fn cursor(self) -> CursorStyle {
        match (self.x, self.y) {
            (0, _) => CursorStyle::ResizeRow,
            (_, 0) => CursorStyle::ResizeColumn,
            (x, y) if x == y => CursorStyle::ResizeUpLeftDownRight,
            _ => CursorStyle::ResizeUpRightDownLeft,
        }
    }

    pub(super) fn zone(self, rect: PaneRect, [w, h]: [f32; 2]) -> PaneRect {
        let corner = self.x != 0 && self.y != 0;
        let axis = |start: f32, length: f32, span: f32, side: i8| {
            let inset = (10. / span).min(length / 3.);
            let reach = if corner {
                inset
            } else {
                (5. / span).min(inset)
            };
            match side {
                -1 => (start, reach),
                1 => (start + length - reach, reach),
                _ => (start + inset, length - 2. * inset),
            }
        };
        let (x, width) = axis(rect.x, rect.width, w, self.x);
        let (y, height) = axis(rect.y, rect.height, h, self.y);
        PaneRect {
            x,
            y,
            width,
            height,
        }
    }

    pub(super) fn resize(self, rect: PaneRect, [w, h]: [f32; 2], [dx, dy]: [f32; 2]) -> PaneRect {
        let (x, width) = resize_axis(rect.x, rect.width, w, self.x, dx);
        let (y, height) = resize_axis(rect.y, rect.height, h, self.y, dy);
        PaneRect {
            x,
            y,
            width,
            height,
        }
    }

    fn adjustment(self, rect: PaneRect, [w, h]: [f32; 2]) -> (f32, f32, f32) {
        let axis = |origin: f32, length: f32, span: f32, side: i8| {
            let current = length * span;
            let room = if side < 0 {
                origin
            } else {
                1. - origin - length
            };
            (
                current,
                (MIN_PANE_EXTENT - current).min(0.),
                room.max(0.) * span,
            )
        };
        let horizontal = axis(rect.x, rect.width, w, self.x);
        let vertical = axis(rect.y, rect.height, h, self.y);
        match (self.x, self.y) {
            (0, _) => vertical,
            (_, 0) => horizontal,
            _ => (
                horizontal.0,
                horizontal.1.max(vertical.1),
                horizontal.2.min(vertical.2),
            ),
        }
    }
}

impl Workspace {
    pub(in crate::workspace) fn cancel_float_resize(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(PaneDrag {
            kind: ResizeKind::Float { pane, original, .. },
            ..
        }) = &self.pane_resize
        else {
            return false;
        };
        if self.tabs.floating_rect(pane).is_some() {
            self.tabs.set_floating_rect(pane, Some(*original));
        }
        self.end_pane_drag(cx);
        true
    }

    fn adjust_float(&mut self, pane: &Tab, grip: Grip, delta: f32, cx: &mut Context<Self>) {
        if !delta.is_finite()
            || self.game_overlay_open()
            || self.tabs.is_zoomed()
            || self.tabs.pane_index(pane).is_none()
        {
            return;
        }
        let Some(rect) = self.tabs.floating_rect(pane) else {
            return;
        };
        let next = grip.resize(
            rect,
            self.content_size(),
            [delta * f32::from(grip.x), delta * f32::from(grip.y)],
        );
        if self.tabs.set_floating_rect(pane, Some(next)) {
            self.pane_motion.clear();
            self.publish_launcher_focus();
            cx.notify();
        }
    }

    pub(super) fn float_resize_handles(
        &self,
        leaf: &Tab,
        frame: PaneRect,
        size: [f32; 2],
        floats: &mut Vec<gpui::AnyElement>,
        cx: &Context<Self>,
    ) {
        let Some(index) = self.tabs.pane_index(leaf) else {
            return;
        };
        for grip in GRIPS {
            let cursor = grip.cursor();
            let id = format!("float-resize-{index}-{}", grip.name);
            let pane = leaf.clone();
            let (extent, shrink, grow) = grip.adjustment(frame, size);
            let adjust = |step: Option<f32>| {
                let target = leaf.clone();
                let owner = cx.weak_entity();
                move |data: Option<&accesskit::ActionData>, _: &mut Window, cx: &mut gpui::App| {
                    let delta = match (step, data) {
                        (Some(step), _) => step,
                        (None, Some(accesskit::ActionData::NumericValue(value))) => {
                            *value as f32 - extent
                        }
                        (None, Some(accesskit::ActionData::Value(value))) => {
                            let Ok(next) = value.parse::<f32>() else {
                                return;
                            };
                            next - extent
                        }
                        _ => return,
                    };
                    let _ = owner.update(cx, |this, cx| {
                        this.adjust_float(&target, grip, delta.clamp(shrink, grow), cx)
                    });
                }
            };
            let handle = position(div(), grip.zone(frame, size))
                .id(id.clone())
                .accessibility_id(id)
                .role(gpui::Role::Slider)
                .aria_label(format!(
                    "Resize floating pane {}",
                    grip.name.replace('-', " ")
                ))
                .aria_orientation(if grip.x == 0 {
                    accesskit::Orientation::Vertical
                } else {
                    accesskit::Orientation::Horizontal
                })
                .aria_numeric_value(extent.into())
                .aria_min_numeric_value((extent + shrink).into())
                .aria_max_numeric_value((extent + grow).into())
                .aria_numeric_value_step(10.)
                .on_a11y_action(AccessibleAction::Increment, adjust(Some(10.)))
                .on_a11y_action(AccessibleAction::Decrement, adjust(Some(-10.)))
                .on_a11y_action(AccessibleAction::SetValue, adjust(None))
                .occlude()
                .cursor(cursor)
                .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                .on_hover(cx.listener(move |this, inside: &bool, _, _| {
                    if this.pane_resize.is_none() {
                        platform::pane_resize_cursor(inside.then_some(cursor));
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        if this.game_overlay_open() || this.tabs.is_zoomed() {
                            return;
                        }
                        let Some(original) = this.tabs.floating_rect(&pane) else {
                            return;
                        };
                        this.dismiss_control_tooltip();
                        this.pane_motion.clear();
                        this.tabs.select(pane.clone());
                        this.hovered_game = None;
                        this.pane_resize = Some(PaneDrag {
                            start: event.position,
                            cursor,
                            kind: ResizeKind::Float {
                                pane: pane.clone(),
                                original,
                                grip,
                            },
                        });
                        platform::pane_resize_cursor(Some(cursor));
                        this.publish_launcher_focus();
                        cx.notify();
                        cx.stop_propagation();
                    }),
                );
            floats.push(handle.into_any_element());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grips_fix_the_opposite_edge_and_stay_in_bounds() {
        let rect = PaneRect {
            x: 0.25,
            y: 0.25,
            width: 0.5,
            height: 0.5,
        };
        for grip in GRIPS {
            for delta in [-2000., -31., 31., 2000.] {
                let resized = grip.resize(rect, [800., 600.], [delta, delta]);
                for (side, start, length, span) in [
                    (grip.x, resized.x, resized.width, 800.),
                    (grip.y, resized.y, resized.height, 600.),
                ] {
                    assert!(start >= 0. && start + length <= 1.);
                    assert!(length * span >= 95.999);
                    if side < 0 {
                        assert_eq!(start + length, 0.75);
                    } else {
                        assert_eq!(start, 0.25);
                        if side == 0 {
                            assert_eq!(length, 0.5);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn diagonal_adjustment_stops_when_either_axis_reaches_its_limit() {
        let corner = Grip::new("bottom-right", 1, 1);
        let rect = PaneRect {
            x: 0.25,
            y: 0.25,
            width: 0.75,
            height: 0.25,
        };
        assert_eq!(corner.adjustment(rect, [800., 384.]), (600., 0., 0.));
        assert_eq!(corner.adjustment(rect, [800., 480.]), (600., -24., 0.));
    }

    #[test]
    fn tiny_views_keep_nonoverlapping_grips_and_no_jump_on_press() {
        let rect = PaneRect {
            x: 0.25,
            y: 0.25,
            width: 0.5,
            height: 0.5,
        };
        let area = [48., 36.];
        for (i, grip) in GRIPS.iter().enumerate() {
            assert_eq!(grip.resize(rect, area, [0., 0.]), rect);
            let a = grip.zone(rect, area);
            for other in &GRIPS[..i] {
                let b = other.zone(rect, area);
                let overlap = |x: f32, w: f32, y: f32, h: f32| (x + w).min(y + h) - x.max(y) > 1e-6;
                assert!(
                    !overlap(a.x, a.width, b.x, b.width) || !overlap(a.y, a.height, b.y, b.height)
                );
            }
        }
    }
}

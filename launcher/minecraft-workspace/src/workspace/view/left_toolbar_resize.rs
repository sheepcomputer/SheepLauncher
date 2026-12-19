use gpui::{
    AccessibleAction, Context, CursorStyle, DispatchPhase, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Role, Window, canvas, div, prelude::*, px,
};

use crate::workspace::{
    Workspace,
    preferences::translate,
    theme::color,
    toolbar::{LEFT_WIDTH_KEY, MIN_LEFT_WIDTH, max_left_width},
};

const WIDTH_STEP: f32 = 8.;

impl Workspace {
    pub(super) fn left_toolbar_resize_handle(
        &self,
        width: f32,
        max_width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        let increase = owner.clone();
        let decrease = owner.clone();
        let set_value = owner.clone();
        div()
            .id("left-sidebar-resize")
            .accessibility_id("left-sidebar-resize")
            .role(Role::Slider)
            .aria_label(translate("Left sidebar width"))
            .aria_numeric_value(width.into())
            .aria_min_numeric_value(MIN_LEFT_WIDTH.into())
            .aria_max_numeric_value(max_width.into())
            .aria_numeric_value_step(WIDTH_STEP.into())
            .focusable()
            .tab_stop(true)
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(5.))
            .occlude()
            .cursor(CursorStyle::ResizeColumn)
            .hover(|handle| handle.bg(color("controls.focus")))
            .focus_visible(|handle| handle.bg(color("controls.focus")))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.left_toolbar_resize = Some(width - f32::from(event.position.x));
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let next = match event.keystroke.key.as_str() {
                    "left" => width - WIDTH_STEP,
                    "right" => width + WIDTH_STEP,
                    "home" => MIN_LEFT_WIDTH,
                    "end" => max_left_width(window.viewport_size().width.into()),
                    _ => return,
                };
                this.set_left_toolbar_width(next, window, cx);
                this.save_left_toolbar_width(cx);
                window.prevent_default();
                cx.stop_propagation();
            }))
            .on_a11y_action(AccessibleAction::Increment, move |_, window, cx| {
                let _ = increase.update(cx, |this, cx| {
                    this.set_left_toolbar_width(width + WIDTH_STEP, window, cx);
                    this.save_left_toolbar_width(cx);
                });
            })
            .on_a11y_action(AccessibleAction::Decrement, move |_, window, cx| {
                let _ = decrease.update(cx, |this, cx| {
                    this.set_left_toolbar_width(width - WIDTH_STEP, window, cx);
                    this.save_left_toolbar_width(cx);
                });
            })
            .on_a11y_action(AccessibleAction::SetValue, move |data, window, cx| {
                let number = match data {
                    Some(accesskit::ActionData::NumericValue(value)) => Some(*value as f32),
                    Some(accesskit::ActionData::Value(value)) => value.parse().ok(),
                    _ => None,
                };
                if let Some(number) = number.filter(|number| number.is_finite()) {
                    let _ = set_value.update(cx, |this, cx| {
                        this.set_left_toolbar_width(number, window, cx);
                        this.save_left_toolbar_width(cx);
                    });
                }
            })
            .when(self.left_toolbar_resize.is_some(), |handle| {
                handle.child(
                    canvas(
                        |_, _, _| (),
                        move |_, (), window, _| {
                            window.set_window_cursor_style(CursorStyle::ResizeColumn);
                            let drag = owner.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Capture {
                                        return;
                                    }
                                    let _ = drag.update(cx, |this, cx| {
                                        if let Some(offset) = this.left_toolbar_resize {
                                            if event.pressed_button == Some(MouseButton::Left) {
                                                this.set_left_toolbar_width(
                                                    f32::from(event.position.x) + offset,
                                                    window,
                                                    cx,
                                                );
                                            } else {
                                                this.finish_left_toolbar_resize(cx);
                                            }
                                            cx.stop_propagation();
                                        }
                                    });
                                },
                            );
                            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture
                                    && event.button == MouseButton::Left
                                {
                                    let _ = owner.update(cx, |this, cx| {
                                        if this.left_toolbar_resize.is_some() {
                                            this.finish_left_toolbar_resize(cx);
                                            cx.stop_propagation();
                                        }
                                    });
                                }
                            });
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
    }

    fn set_left_toolbar_width(&mut self, width: f32, window: &Window, cx: &mut Context<Self>) {
        let max = max_left_width(window.viewport_size().width.into());
        let width = width.round().clamp(MIN_LEFT_WIDTH, max.floor());
        if self.left_toolbar_width != width {
            self.left_toolbar_width = width;
            cx.notify();
        }
    }

    fn finish_left_toolbar_resize(&mut self, cx: &mut Context<Self>) {
        self.left_toolbar_resize = None;
        self.save_left_toolbar_width(cx);
        cx.notify();
    }

    fn save_left_toolbar_width(&mut self, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            let changes = [(LEFT_WIDTH_KEY, self.left_toolbar_width.to_string())].into();
            if let Err(error) = crate::client::save_global_preferences(launcher, &changes) {
                self.report_error(format!("Couldn’t save the left sidebar width: {error}"), cx);
            }
        }
    }
}

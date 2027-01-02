use super::*;

#[derive(Clone, Copy)]
enum Button {
    Minimize,
    Maximize,
    Restore,
    ExitFullscreen,
    Close,
}

impl Button {
    fn activate(self, window: &mut Window) {
        match self {
            Self::Minimize => window.minimize_window(),
            Self::Maximize | Self::Restore => platform::toggle_zoom(window),
            Self::ExitFullscreen => window.toggle_fullscreen(),
            Self::Close => platform::close_window(window),
        }
    }

    fn render(self, over_artwork: bool) -> Stateful<Div> {
        let (id, label) = match self {
            Self::Minimize => ("window-minimize", "Minimize Window"),
            Self::Maximize => ("window-zoom", "Maximize Window"),
            Self::Restore => ("window-zoom", "Restore Window"),
            Self::ExitFullscreen => ("window-zoom", "Exit Full Screen"),
            Self::Close => ("window-close", "Close Window"),
        };
        let close = matches!(self, Self::Close);
        div()
            .id(id)
            .accessibility_id(id)
            .aria_label(super::super::preferences::translate(label))
            .role(Role::Button)
            .occlude()
            .flex_none()
            .flex()
            .w(px(44.))
            .h(px(32.))
            .justify_center()
            .items_center()
            .rounded(px(5.))
            .focusable()
            .tab_stop(true)
            .focus_visible(|s| s.border_1().border_color(color("window.text")))
            .text_color(color("window.text").opacity(0.68))
            .hover(move |s| {
                if close {
                    s.bg(gpui::rgb(0xc42b1c)).text_color(gpui::white())
                } else {
                    s.bg(color("window.text").opacity(0.10))
                        .text_color(color("window.text"))
                }
            })
            .active(|s| s.opacity(0.75))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "return" | "space")
                    && !event.keystroke.modifiers.modified()
                {
                    if !event.is_held {
                        self.activate(window);
                    }
                    cx.stop_propagation();
                }
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                self.activate(window);
            })
            .on_a11y_action(AccessibleAction::Click, move |_, window, _| {
                self.activate(window)
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let at = |x, y| bounds.origin + point(px(x), px(y));
                        let points: &[&[(f32, f32)]] = match self {
                            Self::Minimize => &[&[(1., 6.5), (11., 6.5)]],
                            Self::Maximize => &[&[
                                (1.5, 1.5),
                                (10.5, 1.5),
                                (10.5, 10.5),
                                (1.5, 10.5),
                                (1.5, 1.),
                            ]],
                            Self::Restore | Self::ExitFullscreen => &[
                                &[(1.5, 3.5), (8.5, 3.5), (8.5, 10.5), (1.5, 10.5), (1.5, 3.)],
                                &[(3.5, 3.5), (3.5, 1.5), (10.5, 1.5), (10.5, 8.5), (8.5, 8.5)],
                            ],
                            Self::Close => {
                                &[&[(1.5, 1.5), (10.5, 10.5)], &[(10.5, 1.5), (1.5, 10.5)]]
                            }
                        };
                        let stroke = |width| {
                            let mut path = PathBuilder::stroke(px(width));
                            for line in points {
                                path.move_to(at(line[0].0, line[0].1));
                                for &(x, y) in &line[1..] {
                                    path.line_to(at(x, y));
                                }
                            }
                            path.build()
                        };
                        // Outline just the glyph when artwork can be as bright as the icon.
                        if over_artwork && let Ok(path) = stroke(2.5) {
                            window.paint_path(path, gpui::black().opacity(0.65));
                        }
                        if let Ok(path) = stroke(1.) {
                            let ink = if over_artwork {
                                gpui::white()
                            } else {
                                window.text_style().color
                            };
                            window.paint_path(path, ink);
                        }
                    },
                )
                .size(px(12.)),
            )
    }
}

pub(in crate::workspace) fn row(window: &Window, over_artwork: bool) -> Div {
    let middle = if window.is_fullscreen() {
        Button::ExitFullscreen
    } else if window.is_maximized() {
        Button::Restore
    } else {
        Button::Maximize
    };
    div()
        .absolute()
        .top(px(TOOLBAR_EDGE))
        .right(px(TOOLBAR_EDGE))
        .flex()
        .items_center()
        .children(
            [Button::Minimize, middle, Button::Close].map(|button| button.render(over_artwork)),
        )
}

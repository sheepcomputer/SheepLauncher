use std::{cell::Cell, rc::Rc, time::Instant};

use gpui::{
    AccessibleAction, AnyElement, Bounds, Context, Div, FontWeight, MouseButton, Pixels, Role,
    Stateful, Toggled, Window, canvas, div, img, prelude::*, px, relative,
};

use super::{Preferences, translate};
use crate::{
    icons::glyph,
    platform::dock_icon,
    workspace::{
        account_window::hint_below,
        editor, pane_appearance,
        preferences::shell,
        scrollbar,
        theme::{color, glass},
        toolbar,
    },
};

#[derive(Clone, Copy)]
pub(in crate::workspace) struct SelectionSlide {
    from: f32,
    to: usize,
    started: Instant,
}

impl SelectionSlide {
    fn position(self) -> Option<f32> {
        let progress = self.started.elapsed().as_secs_f32() / 0.16;
        (progress < 1.).then(|| {
            let eased = 1. - (1. - progress).powi(3);
            self.from + (self.to as f32 - self.from) * eased
        })
    }
}

pub(in crate::workspace) fn shared_slider<T: 'static>(
    control: glass::Control,
    value: i32,
    cx: &Context<T>,
    drag: fn(&mut T) -> &mut Option<&'static str>,
    get: impl Fn(&T, &Context<T>) -> i32 + Copy + 'static,
    set: impl Fn(&mut T, i32, &mut Context<T>) + Copy + 'static,
) -> Stateful<Div> {
    let key = control.key;
    let label = translate(control.label);
    let fraction = (value - control.min) as f32 / (control.max - control.min) as f32;
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let geometry = bounds.clone();
    let set_at = move |prefs: &mut T, x: Pixels, cx: &mut Context<T>| {
        let bounds = bounds.get();
        let width = bounds.size.width - px(14.);
        if width > px(0.) {
            let fraction = ((x - bounds.origin.x - px(7.)) / width).clamp(0., 1.);
            let value =
                control.min + (fraction * (control.max - control.min) as f32).round() as i32;
            set(prefs, value, cx);
        }
    };
    let move_to = set_at.clone();
    let pointer = cx.weak_entity();
    let set_accessible = cx.weak_entity();
    let increment = set_accessible.clone();
    let decrement = set_accessible.clone();
    let show_markers = key == crate::workspace::tab_icons::COUNT.key;
    div()
        .id(key)
        .accessibility_id(key)
        .role(Role::Slider)
        .aria_label(label.clone())
        .aria_numeric_value(f64::from(value))
        .aria_min_numeric_value(f64::from(control.min))
        .aria_max_numeric_value(f64::from(control.max))
        .aria_numeric_value_step(1.)
        .focusable()
        .tab_stop(true)
        .w(px(170.))
        .flex_shrink_1()
        .min_w(px(80.))
        .h(px(28.))
        .relative()
        .rounded_md()
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|slider| slider.border_color(color("controls.focus")))
        .child(
            canvas(
                move |bounds, _, _| geometry.set(bounds),
                move |_, _, window, _| {
                    window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                        if phase.bubble() && event.pressed_button == Some(MouseButton::Left) {
                            let _ = pointer.update(cx, |prefs, cx| {
                                if *drag(prefs) == Some(key) {
                                    move_to(prefs, event.position.x, cx);
                                }
                            });
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .absolute()
                .left(px(7.))
                .right(px(7.))
                .top(px(11.))
                .h(px(4.))
                .rounded_full()
                .bg(color("controls.divider"))
                .child(
                    div()
                        .h_full()
                        .w(relative(fraction))
                        .rounded_full()
                        .bg(color("window.accent")),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(fraction))
                        .ml(px(-7.))
                        .top(px(-5.))
                        .size(px(14.))
                        .rounded_full()
                        .bg(color("window.text")),
                ),
        )
        .when(show_markers, |slider| {
            slider.child(
                div()
                    .absolute()
                    .left(px(7.))
                    .right(px(7.))
                    .top(px(22.))
                    .children((control.min..=control.max).map(|stop| {
                        let fraction =
                            (stop - control.min) as f32 / (control.max - control.min) as f32;
                        div()
                            .absolute()
                            .left(relative(fraction))
                            .ml(px(-1.))
                            .size(px(2.))
                            .rounded_full()
                            .bg(color("controls.secondary"))
                    })),
            )
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |prefs, event: &gpui::MouseDownEvent, _, cx| {
                *drag(prefs) = Some(key);
                set_at(prefs, event.position.x, cx);
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(move |prefs, _, _, _| *drag(prefs) = None),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(move |prefs, _, _, _| *drag(prefs) = None),
        )
        .on_key_down(
            cx.listener(move |prefs, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let value = get(prefs, cx);
                let next = match event.keystroke.key.as_str() {
                    "left" | "down" => value - 1,
                    "right" | "up" => value + 1,
                    "home" => control.min,
                    "end" => control.max,
                    _ => return,
                };
                window.prevent_default();
                cx.stop_propagation();
                set(prefs, next, cx);
            }),
        )
        .on_a11y_action(AccessibleAction::SetValue, move |data, _, cx| {
            let value = match data {
                Some(accesskit::ActionData::NumericValue(value)) => Some(*value),
                Some(accesskit::ActionData::Value(value)) => value.parse().ok(),
                _ => None,
            };
            if let Some(value) = value.filter(|value| value.is_finite()) {
                let _ = set_accessible.update(cx, |prefs, cx| set(prefs, value.round() as i32, cx));
            }
        })
        .on_a11y_action(AccessibleAction::Increment, move |_, _, cx| {
            let _ = increment.update(cx, |prefs, cx| {
                let value = get(prefs, cx);
                set(prefs, value + 1, cx);
            });
        })
        .on_a11y_action(AccessibleAction::Decrement, move |_, _, cx| {
            let _ = decrement.update(cx, |prefs, cx| {
                let value = get(prefs, cx);
                set(prefs, value - 1, cx);
            });
        })
}

impl Preferences {
    pub(in crate::workspace::preferences) fn appearance_card(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let scheme = self.color_scheme(cx);
        let style = self.get("InterfaceStyle", cx);
        let tint = self.get("TintWithTheme", cx) != "false";
        shell::preferences_card()
            .child(self.appearance_row("Theme", "ColorScheme", &scheme, SCHEMES, window, cx))
            .child(self.appearance_row("Interface", "InterfaceStyle", &style, STYLES, window, cx))
            .when(style == "glass", |card| {
                let label = translate("Apply to panes and sidebar");
                let key = glass::FULL_WORKSPACE;
                let enabled = self.get(key, cx) == "true";
                card.children(glass::CONTROLS.map(|control| {
                    shell::card_row(true).child(self.appearance_slider(control, cx))
                }))
                .child(
                    shell::card_row(true).child(shell::setting_row().child(label.clone()).child(
                        shell::action(
                            shell::preferences_toggle(key, label, enabled),
                            key,
                            true,
                            cx,
                            move |prefs, _, cx| {
                                prefs.set(key, if enabled { "false" } else { "true" }, cx);
                            },
                        ),
                    )),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .min_h(px(38.))
                    .border_t_1()
                    .border_color(color("controls.divider"))
                    .child(translate("Theme tint"))
                    .child(shell::action(
                        shell::preferences_toggle("TintWithTheme", translate("Theme tint"), tint),
                        "TintWithTheme",
                        true,
                        cx,
                        move |prefs, _, cx| {
                            prefs.set("TintWithTheme", if tint { "false" } else { "true" }, cx);
                        },
                    )),
            )
            .into_any_element()
    }

    pub(in crate::workspace::preferences) fn highlight_colors(&self, cx: &Context<Self>) -> Div {
        let selected = self.get(pane_appearance::HIGHLIGHT_COLOR, cx);
        let mut colors = div().flex().items_center().gap(px(2.)).flex_none();
        for option in pane_appearance::HighlightColor::OPTIONS {
            if matches!(option.key, "red" | "gray") {
                colors = colors.child(
                    div()
                        .w(px(1.))
                        .h(px(14.))
                        .mx(px(2.))
                        .bg(color("controls.divider")),
                );
            }
            let id = format!("preferences-pane-highlight/{}", option.key);
            let active = selected == option.key;
            let fill = option.resolve();
            colors = colors.child(shell::action(
                div()
                    .id(id.clone())
                    .role(Role::RadioButton)
                    .aria_label(translate(option.label))
                    .aria_toggled(if active {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .size(px(26.))
                    .border_2()
                    .border_color(if active { fill } else { gpui::rgba(0) })
                    .hover(|item| item.bg(color("controls.divider")))
                    .focus_visible(|item| item.border_color(color("window.text")))
                    .child(div().size(px(18.)).rounded_full().bg(fill)),
                id,
                true,
                cx,
                move |prefs, _, cx| prefs.set(pane_appearance::HIGHLIGHT_COLOR, option.key, cx),
            ));
        }
        shell::setting_row()
            .child(translate("Highlight color"))
            .child(colors)
    }

    pub(in crate::workspace::preferences) fn appearance_slider(
        &self,
        control: glass::Control,
        cx: &Context<Self>,
    ) -> Div {
        let key = control.key;
        let label = translate(control.label);
        let value = control.value(&self.get(key, cx));
        let slider = shared_slider(
            control,
            value,
            cx,
            |prefs| &mut prefs.appearance_slider_drag,
            move |prefs, cx| control.value(&prefs.get(key, cx)),
            move |prefs, next, cx| prefs.set_appearance_slider(control, next, cx),
        );
        let readout = if key == crate::workspace::tab_icons::COUNT.key {
            value.to_string()
        } else {
            format!("{value}%")
        };
        let mut controls = div().flex().items_center().gap_3();
        if matches!(
            key,
            pane_appearance::CONTENT_OPACITY | pane_appearance::SURFACE_OPACITY
        ) {
            let id = format!("preferences-reset/{key}");
            let default = pane_appearance::DEFAULT_INACTIVE_OPACITY.to_string();
            let keys = [
                pane_appearance::CONTENT_OPACITY,
                pane_appearance::SURFACE_OPACITY,
            ];
            let enabled = keys.iter().any(|key| self.get(key, cx) != default);
            let hint = translate("Reset both inactive pane opacities to 70%");
            let button = editor::button(id.clone(), "", enabled)
                .size(px(24.))
                .px_0()
                .aria_label(format!("{hint} ({label})"))
                .child(glyph("undo-2", color("window.mutedText").into()).size(px(14.)));
            controls = controls.child(hint_below(
                shell::action(button, id, enabled, cx, move |prefs, _, cx| {
                    for key in keys {
                        prefs.update_value(key, &default, cx);
                    }
                    prefs.operation_error = None;
                    prefs.autosave(cx);
                }),
                hint,
            ));
        }
        shell::setting_row().child(label).child(
            controls.child(slider).child(
                div()
                    .w(px(48.))
                    .text_right()
                    .text_color(color("controls.secondary"))
                    .child(readout),
            ),
        )
    }

    fn set_appearance_slider(
        &mut self,
        control: glass::Control,
        value: i32,
        cx: &mut Context<Self>,
    ) {
        let value = value.clamp(control.min, control.max);
        if value != control.value(&self.get(control.key, cx)) {
            self.set(control.key, &value.to_string(), cx);
        }
    }

    pub(in crate::workspace::preferences) fn dock_icon_card(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let current = dock_icon::resolve(self.initial.get("DockIcon").map_or("", String::as_str));
        let accent = color("window.accent");
        let scale = dock_icon::preview_scale(window.scale_factor());
        let scroll = &self.dock_icon_scroll;
        let preview_size = dock_icon::PREVIEW_SIZE as f32;
        let tile_height = shell::PICKER_PREVIEW_HEIGHT;
        let dynamic_gap = 4.;
        let dynamic_previews = dock_icon::dynamic_previews(&self.initial["ColorScheme"]);
        let dynamic_count = dynamic_previews.len() as f32;
        let dynamic_width = tile_height + (dynamic_count - 1.) * (preview_size + dynamic_gap);
        let outline_inset = (tile_height - preview_size) / 2. + preview_size * (100. / 1024.) - 6.;
        let tile = |width, selected| {
            shell::picker_preview(width, gpui::transparent_black().into())
                .flex()
                .items_center()
                .justify_center()
                .when(selected, |tile| {
                    tile.child(
                        div()
                            .absolute()
                            .inset(px(outline_inset))
                            .rounded(px(14.))
                            .border_2()
                            .border_color(accent),
                    )
                })
        };
        let dynamic = translate("Dynamic");
        let dynamic_selected = current.is_none();
        let dynamic_tile = dock_icon_option(
            dock_icon::SYSTEM,
            dynamic.clone(),
            dynamic_selected,
            div()
                .w(px(dynamic_width))
                .flex()
                .flex_col()
                .child(shell::picker_heading(dynamic))
                .child(
                    tile(dynamic_width, dynamic_selected)
                        .gap(px(dynamic_gap))
                        .children(
                            dynamic_previews
                                .into_iter()
                                .map(|artwork| dock_preview(artwork, scale)),
                        ),
                )
                .child(shell::picker_caption("Sheep Launcher", dynamic_selected)),
            cx,
        );
        let icons = dock_icon::ARTWORK.iter().enumerate().map(|(index, icon)| {
            let label = translate(icon.label);
            let selected = current.is_some_and(|current| current.id == icon.id);
            let first = index == 0;
            dock_icon_option(
                icon.id,
                label.clone(),
                selected,
                div()
                    .pt(px(shell::PICKER_HEADING_HEIGHT))
                    .w(px(tile_height))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        tile(tile_height, selected)
                            .when(first, |tile| tile.child(shell::picker_divider()))
                            .child(dock_preview(&icon.artwork, scale)),
                    )
                    .child(shell::picker_caption(label, selected).w_full()),
                cx,
            )
            .when(first, |option| option.ml_2())
        });
        shell::picker_panel(
            scroll,
            "dock-icons",
            scrollbar::Axis::Horizontal
                .region("dock-icon-options", scroll)
                .accessibility_id("preferences-dock-icons")
                .role(Role::RadioGroup)
                .aria_label(translate(if cfg!(windows) {
                    "Window Icon"
                } else {
                    "Dock Icon"
                })),
            std::iter::once(dynamic_tile).chain(icons),
        )
        .into_any_element()
    }

    pub(in crate::workspace::preferences) fn toolbar_layout(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Div {
        self.appearance_row(
            "Toolbar layout",
            toolbar::LAYOUT_KEY,
            &self.get(toolbar::LAYOUT_KEY, cx),
            LAYOUTS,
            window,
            cx,
        )
    }

    pub(in crate::workspace::preferences) fn pane_animation(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Div {
        let key = crate::workspace::pane_animation::KEY;
        self.appearance_row(
            "Animation style",
            key,
            &self.get(key, cx),
            &[
                ("snappy", "Snappy", None),
                ("natural", "Natural", None),
                ("off", "Off", None),
            ],
            window,
            cx,
        )
    }

    pub(in crate::workspace::preferences) fn pane_style(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> Div {
        self.appearance_row(
            "Pane style",
            pane_appearance::STYLE,
            &self.get(pane_appearance::STYLE, cx),
            pane_appearance::Style::OPTIONS,
            window,
            cx,
        )
    }

    fn appearance_row(
        &self,
        title: &'static str,
        key: &'static str,
        current: &str,
        options: &[(&'static str, &'static str, Option<&'static str>)],
        window: &mut Window,
        cx: &Context<Preferences>,
    ) -> Div {
        let segments = self.appearance_segments(title, key, current, options, window, cx);
        row(title, key, segments)
    }

    pub(super) fn appearance_segments(
        &self,
        title: &'static str,
        key: &'static str,
        current: &str,
        options: &[(&'static str, &'static str, Option<&'static str>)],
        window: &mut Window,
        cx: &Context<Preferences>,
    ) -> gpui::Stateful<Div> {
        segments(
            (title, key),
            current,
            options,
            self.appearance_slides.get(key).copied(),
            window,
            cx,
            move |prefs, value, slide, cx| {
                if let Some(slide) = slide {
                    prefs.appearance_slides.insert(key, slide);
                }
                if key == "ColorScheme" {
                    prefs.choose_scheme(value, cx);
                } else if key == "IconPreviewMode" {
                    prefs.icon_gallery.set_preview_light(value == "light");
                    cx.notify();
                } else {
                    prefs.set(key, value, cx);
                }
            },
        )
    }
}

pub(in crate::workspace) fn row(
    title: &'static str,
    key: &'static str,
    segments: Stateful<Div>,
) -> Div {
    let row = shell::setting_row().child(translate(title)).child(segments);
    let interface = key == "InterfaceStyle";
    if interface || key == "ColorScheme" {
        shell::card_row(interface).child(row)
    } else {
        row
    }
}

pub(in crate::workspace) type Options =
    &'static [(&'static str, &'static str, Option<&'static str>)];
pub(in crate::workspace) const SCHEMES: Options = &[
    ("auto", "Auto", Some("theme-auto")),
    ("light", "Light", Some("theme-light")),
    ("dark", "Dark", Some("theme-dark")),
];
pub(in crate::workspace) const STYLES: Options =
    &[("classic", "Default", None), ("glass", "Glass", None)];
pub(in crate::workspace) const LAYOUTS: Options = &[
    ("above", "Above", Some("toolbar-above")),
    ("left", "Left", Some("sidebar-left")),
    ("right", "Right", Some("sidebar-toggle")),
    ("below", "Below", Some("toolbar-below")),
];

pub(in crate::workspace) fn segments<T: 'static>(
    (title, key): (&'static str, &'static str),
    current: &str,
    options: &[(&'static str, &'static str, Option<&'static str>)],
    slide: Option<SelectionSlide>,
    window: &mut Window,
    cx: &Context<T>,
    activate: impl Fn(&mut T, &'static str, Option<SelectionSlide>, &mut Context<T>) + Clone + 'static,
) -> Stateful<Div> {
    let group_id = format!("preferences-appearance/{key}");
    let label = translate(title);
    let selected_index = options.iter().position(|&(value, _, _)| value == current);
    let moving = slide
        .filter(|_| !cx.reduce_motion())
        .filter(|slide| Some(slide.to) == selected_index)
        .and_then(SelectionSlide::position);
    if moving.is_some() {
        window.request_animation_frame();
    }
    let segment_width = px(match key {
        toolbar::LAYOUT_KEY => 66.,
        "PaneStyle" => 94.,
        _ => 74.,
    });
    let segment_height = px(25.);
    let segment_gap = px(4.);
    let track_padding = px(4.);
    div()
        .id(group_id.clone())
        .accessibility_id(group_id.clone())
        .role(Role::RadioGroup)
        .aria_label(label.clone())
        .flex()
        .flex_none()
        .relative()
        .rounded_full()
        .bg(color("window.background"))
        .gap(segment_gap)
        .p(track_padding)
        .children(selected_index.map(|index| {
            div()
                .absolute()
                .top(track_padding)
                .left(
                    track_padding + (segment_width + segment_gap) * moving.unwrap_or(index as f32),
                )
                .w(segment_width)
                .h(segment_height)
                .rounded_full()
                .bg(color("controls.button"))
        }))
        .children(
            options
                .iter()
                .enumerate()
                .map(|(index, &(value, name, icon))| {
                    let id = format!("{group_id}/{value}");
                    let label = translate(name);
                    let selected = current == value;
                    let activate = activate.clone();
                    let select = move |owner: &mut T, cx: &mut Context<T>| {
                        if selected {
                            return;
                        }
                        let next = selected_index.map(|previous| SelectionSlide {
                            from: moving.unwrap_or(previous as f32),
                            to: index,
                            started: Instant::now(),
                        });
                        activate(owner, value, next, cx);
                    };
                    let keyboard = select.clone();
                    let hover = color("controls.buttonHover");
                    let focus = color("controls.focus");
                    shell::action(
                        div()
                            .id(id.clone())
                            .role(Role::RadioButton)
                            .aria_label(label.clone())
                            .aria_toggled(if selected {
                                Toggled::True
                            } else {
                                Toggled::False
                            })
                            .focusable()
                            .tab_stop(true)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .relative()
                            .h(segment_height)
                            .w(segment_width)
                            .gap_1()
                            .px_1()
                            .rounded_full()
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .focus_visible(move |button| button.border_color(focus))
                            .when(selected, |button| button.font_weight(FontWeight::SEMIBOLD))
                            .when(!selected, |button| {
                                button.hover(move |button| button.bg(hover))
                            })
                            .children(icon.map(|icon| {
                                crate::icons::glyph(icon, color("window.text").into()).size(px(13.))
                            }))
                            .child(div().min_w_0().truncate().child(label))
                            .on_key_down(cx.listener(
                                move |owner, event: &gpui::KeyDownEvent, _, cx| {
                                    if matches!(
                                        event.keystroke.key.as_str(),
                                        "enter" | "return" | "space"
                                    ) {
                                        keyboard(owner, cx);
                                        cx.stop_propagation();
                                    }
                                },
                            )),
                        id,
                        true,
                        cx,
                        move |owner, _, cx| select(owner, cx),
                    )
                }),
        )
}

fn dock_preview(artwork: &dock_icon::DockPreview, scale: usize) -> Div {
    let side = px(dock_icon::PREVIEW_SIZE as f32);
    div()
        .flex_none()
        .size(side)
        .child(img(artwork.preview(scale)).size(side))
}

fn dock_icon_option(
    id: &'static str,
    label: gpui::SharedString,
    selected: bool,
    content: Div,
    cx: &Context<Preferences>,
) -> Stateful<Div> {
    let control_id = format!("preferences-dock-icon/{id}");
    let accent = color("window.accent");
    shell::action(
        div()
            .id(control_id.clone())
            .role(Role::RadioButton)
            .aria_label(label)
            .aria_toggled(if selected {
                Toggled::True
            } else {
                Toggled::False
            })
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .flex_none()
            .rounded(px(10.))
            .focus_visible(move |option| option.bg(accent.opacity(0.15)))
            .child(content),
        control_id,
        true,
        cx,
        move |prefs, _, cx| prefs.set("DockIcon", id, cx),
    )
}

use super::{BackgroundEditor, ColorPickerState, button, theme, translate};
use gpui::{
    Anchor, App, Context, Div, Entity, Hsla, Role, Toggled, div, hsla, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use gpui_component::{
    Colorize, Sizable, button::Button, input::Input, popover::Popover, slider::Slider,
};

pub(super) fn color_control(
    state: &Entity<ColorPickerState>,
    id: String,
    title: String,
    cx: &Context<BackgroundEditor>,
) -> gpui::Stateful<Div> {
    let picker = state.read(cx);
    let open = picker.is_open();
    let color = picker.value().unwrap_or_default();
    let trigger = Button::new("swatch")
        .role(None::<Role>)
        .tab_stop(false)
        .size(px(32.))
        .bg(color)
        .border_1()
        .border_color(theme::color("controls.divider"));
    let keyboard = state.clone();
    let accessible = state.clone();
    let popup = state.clone();
    let popover = Popover::new(("color-picker", state.entity_id()))
        .anchor(Anchor::BottomRight)
        .w_72()
        .open(open)
        .trigger(trigger)
        .on_open_change(move |open, _, cx| {
            popup.update(cx, |picker, cx| picker.set_open(*open, cx));
        })
        .when(open, |popover| {
            let state = state.clone();
            let id = id.clone();
            popover.content(move |_, window, cx| {
                state.update(cx, |picker, cx| picker.sync_pending_value(window, cx));
                panel(&state, &id, cx)
            })
        });
    div()
        .id(id.clone())
        .accessibility_id(id)
        .role(Role::Button)
        .aria_label(title)
        .aria_expanded(open)
        .focusable()
        .tab_stop(true)
        .on_key_down(move |event, window, cx| {
            if matches!(event.keystroke.key.as_str(), "space" | "enter" | "return") {
                keyboard.update(cx, |picker, cx| picker.toggle_open(cx));
                window.prevent_default();
                cx.stop_propagation();
            }
        })
        .on_a11y_action(gpui::AccessibleAction::Click, move |_, _, cx| {
            accessible.update(cx, |picker, cx| picker.toggle_open(cx));
        })
        .child(popover)
}

fn panel(state: &Entity<ColorPickerState>, id: &str, cx: &App) -> Div {
    let picker = state.read(cx);
    let active = picker.active_tab();
    let color = picker.displayed_color().unwrap_or_default();
    let modes = div()
        .flex()
        .gap_1()
        .p_1()
        .rounded(px(8.))
        .bg(theme::color("window.background"))
        .children(
            ["Palette", "HSLA"]
                .into_iter()
                .enumerate()
                .map(|(index, label)| {
                    let key = format!("{id}-mode-{index}");
                    let click = state.clone();
                    button(key.clone(), label, true)
                        .accessibility_id(key)
                        .role(Role::RadioButton)
                        .aria_toggled(if index == active {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                        .flex_1()
                        .h(px(24.))
                        .border_0()
                        .when(index != active, |tab| tab.bg(gpui::transparent_black()))
                        .on_click(move |_, _, cx| {
                            click.update(cx, |picker, cx| picker.set_active_tab(index, cx));
                        })
                        .on_a11y_action(gpui::AccessibleAction::Click, {
                            let state = state.clone();
                            move |_, _, cx| {
                                state.update(cx, |picker, cx| picker.set_active_tab(index, cx))
                            }
                        })
                }),
        );
    div()
        .flex()
        .flex_col()
        .gap_3()
        .text_size(px(13.))
        .text_color(theme::color("window.text"))
        .child(if active == 0 {
            palette(state, id, cx)
        } else {
            sliders(state, id, cx)
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().size_5().rounded_sm().bg(color))
                .child(
                    Input::new(picker.hex_input())
                        .small()
                        .accessibility_id(format!("{id}-hex"))
                        .aria_label(translate("Hex color")),
                ),
        )
        .child(modes)
}

fn palette(state: &Entity<ColorPickerState>, id: &str, cx: &App) -> Div {
    use gpui_component::{
        ActiveTheme, blue, cyan, green, orange, pink, purple, red, stone, yellow,
    };
    let colors = cx.theme();
    let featured = [
        colors.red,
        colors.red_light,
        colors.blue,
        colors.blue_light,
        colors.green,
        colors.green_light,
        colors.yellow,
        colors.yellow_light,
        colors.cyan,
        colors.cyan_light,
        colors.magenta,
        colors.magenta_light,
    ];
    let swatch = |key: String, color: Hsla| {
        let hover = state.clone();
        let select = state.clone();
        Button::new(key.clone())
            .accessibility_id(key)
            .accessibility_label(color.to_hex())
            .aria_selected(state.read(cx).value() == Some(color))
            .size_5()
            .p_0()
            .rounded_sm()
            .bg(color)
            .border_1()
            .border_color(color.darken(0.1))
            .on_hover(move |entered, window, cx| {
                if *entered {
                    hover.update(cx, |picker, cx| picker.preview_color(color, window, cx));
                }
            })
            .on_click(move |_, window, cx| {
                select.update(cx, |picker, cx| picker.select_color(color, window, cx));
            })
    };
    let shades = [950, 900, 800, 700, 600, 500, 400, 300, 200, 100, 50];
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div().flex().gap_1().mb_2().children(
                featured
                    .into_iter()
                    .enumerate()
                    .map(|(index, color)| swatch(format!("{id}-featured-{index}"), color)),
            ),
        )
        .children(
            [stone, red, orange, yellow, green, cyan, blue, purple, pink]
                .into_iter()
                .enumerate()
                .map(|(row, family)| {
                    div().flex().gap_1().children(
                        shades.map(|shade| {
                            swatch(format!("{id}-swatch-{row}-{shade}"), family(shade))
                        }),
                    )
                }),
        )
}

fn sliders(state: &Entity<ColorPickerState>, id: &str, cx: &App) -> Div {
    let picker = state.read(cx);
    let color = picker.displayed_color().unwrap_or_default();
    let sliders = picker.sliders();
    let gradient = |start, end| {
        linear_gradient(
            90.,
            linear_color_stop(start, 0.),
            linear_color_stop(end, 1.),
        )
    };
    let hue = div()
        .flex()
        .size_full()
        .children((0..72).map(|i| div().flex_1().bg(hsla(i as f32 / 72., 1., 0.5, 1.))));
    let track = |start, end| div().size_full().bg(gradient(start, end));
    div().flex().flex_col().gap_2().children(
        [
            ("Hue", sliders.hue(), color.h * 360., hue),
            (
                "Saturation",
                sliders.saturation(),
                color.s * 100.,
                track(
                    hsla(color.h, 0., color.l, 1.),
                    hsla(color.h, 1., color.l, 1.),
                ),
            ),
            (
                "Lightness",
                sliders.lightness(),
                color.l * 100.,
                div()
                    .flex()
                    .size_full()
                    .child(track(hsla(color.h, 1., 0., 1.), hsla(color.h, 1., 0.5, 1.)))
                    .child(track(hsla(color.h, 1., 0.5, 1.), hsla(color.h, 1., 1., 1.))),
            ),
            (
                "Alpha",
                sliders.alpha(),
                color.a * 100.,
                track(color.opacity(0.), color.opacity(1.)),
            ),
        ]
        .into_iter()
        .map(|(label, slider, value, track)| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(12.))
                .child(div().w_16().child(translate(label)))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .flex()
                        .items_center()
                        .h_8()
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .h(px(5.))
                                .rounded_full()
                                .overflow_hidden()
                                .child(track),
                        )
                        .child(
                            Slider::new(slider)
                                .accessibility_id(format!("{id}-{}", label.to_ascii_lowercase()))
                                .accessibility_label(translate(label))
                                .flex_1()
                                .bg(gpui::transparent_black()),
                        ),
                )
                .child(div().w_8().text_right().child(format!("{value:.0}")))
        }),
    )
}

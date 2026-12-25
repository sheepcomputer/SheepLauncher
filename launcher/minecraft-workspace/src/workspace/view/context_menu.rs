use gpui::{
    Div, ElementId, IntoElement, Pixels, Point, Role, SharedString, Stateful, div, prelude::*, px,
};

use crate::workspace::theme::{self, color};

pub(in crate::workspace) const ROW_HEIGHT: f32 = 24.;

pub(in crate::workspace) fn surface(
    id: impl Into<ElementId>,
    accessibility_id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    width: f32,
) -> Stateful<Div> {
    menu_surface(id, accessibility_id, label).w(px(width))
}

fn menu_surface(
    id: impl Into<ElementId>,
    accessibility_id: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id)
        .accessibility_id(accessibility_id)
        .role(Role::Menu)
        .text_size(px(12.))
        .aria_label(label)
        .flex()
        .flex_col()
        .p_1()
        .rounded_md()
        .border_1()
        .border_color(color("window.border"))
        .bg(color("window.surface"))
        .when(theme::shadows(), |menu| menu.shadow_lg())
        .occlude()
}

pub(in crate::workspace) fn row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::MenuItem)
        .aria_label(label)
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(ROW_HEIGHT))
        .px_2()
        .rounded_sm()
        .when(enabled, |item| {
            item.focusable()
                .tab_stop(true)
                .cursor_pointer()
                .hover(|style| style.bg(color("controls.controlHover")))
                .focus_visible(|style| style.bg(color("controls.controlHover")))
        })
        .when(!enabled, |item| item.opacity(theme::DISABLED_OPACITY))
}

pub(in crate::workspace) fn at(
    position: Point<Pixels>,
    content: impl IntoElement,
) -> impl IntoElement {
    gpui::anchored()
        .position(position)
        .snap_to_window_with_margin(px(8.))
        .child(content)
}

use gpui::{Context, FocusHandle, ScrollHandle, Window};
use std::{cell::Cell, rc::Rc};

pub(in crate::workspace) fn trigger<V: 'static>(
    control: Stateful<Div>,
    id: impl Into<SharedString>,
    enabled: bool,
    open: bool,
    cx: &Context<V>,
    activate: impl Fn(&mut V, Point<Pixels>, &mut Window, &mut Context<V>) + Clone + 'static,
) -> Stateful<Div> {
    let anchor = Rc::new(Cell::new(gpui::point(px(0.), px(0.))));
    let target = anchor.clone();
    let control = control.relative().aria_expanded(open).child(
        gpui::canvas(
            move |bounds, _, _| {
                target.set(bounds.bottom_left() + gpui::point(px(0.), px(4.)));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0(),
    );
    crate::workspace::preferences::shell::dropdown_action(
        control,
        id,
        enabled,
        open,
        cx,
        move |view, window, cx| activate(view, anchor.get(), window, cx),
    )
}

pub(in crate::workspace) struct Item {
    pub id: String,
    pub label: SharedString,
    pub icon: Option<&'static str>,
    pub enabled: bool,
    pub checked: bool,
}

impl Item {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<SharedString>,
        icon: impl Into<Option<&'static str>>,
        enabled: bool,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: icon.into(),
            enabled,
            checked: false,
        }
    }
}

type Select<V> = Rc<dyn Fn(&mut V, usize, &mut Window, &mut Context<V>)>;

pub(in crate::workspace) struct Popup<V> {
    pub id: &'static str,
    pub label: SharedString,
    position: Point<Pixels>,
    items: Vec<Item>,
    selected: usize,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
    scroll: ScrollHandle,
    select: Select<V>,
}

impl<V: 'static> Popup<V> {
    pub fn open(
        id: &'static str,
        label: impl Into<SharedString>,
        position: Point<Pixels>,
        items: Vec<Item>,
        window: &mut Window,
        cx: &mut Context<V>,
        select: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
    ) -> Option<Self> {
        let selected = items.iter().position(|item| item.enabled)?;
        let previous = window.focused(cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.notify();
        Some(Self {
            id,
            label: label.into(),
            position,
            items,
            selected,
            focus,
            previous,
            scroll: ScrollHandle::new(),
            select: Rc::new(select),
        })
    }

    fn finish(slot: &mut Option<Self>, window: &mut Window, cx: &mut Context<V>) -> Option<Self> {
        let menu = slot.take()?;
        if let Some(previous) = &menu.previous {
            window.focus(previous, cx);
        }
        cx.notify();
        Some(menu)
    }

    fn activate(
        view: &mut V,
        slot: fn(&mut V) -> &mut Option<Self>,
        index: usize,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        if let Some(menu) = Self::finish(slot(view), window, cx)
            && menu.items.get(index).is_some_and(|item| item.enabled)
        {
            (menu.select)(view, index, window, cx);
        }
    }

    pub fn render(
        &self,
        window: &Window,
        cx: &Context<V>,
        slot: fn(&mut V) -> &mut Option<Self>,
    ) -> impl IntoElement {
        let menu = menu_surface(self.id, self.id, self.label.clone())
            .max_w(window.viewport_size().width - px(16.))
            .track_focus(&self.focus)
            .text_color(color("controls.text"))
            .max_h(window.viewport_size().height - px(16.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .on_mouse_down_out(cx.listener(move |view, _, window, cx| {
                Self::finish(slot(view), window, cx);
                cx.stop_propagation();
            }))
            .on_key_down(
                cx.listener(move |view, event: &gpui::KeyDownEvent, window, cx| {
                    let Some(menu) = slot(view).as_mut() else {
                        return;
                    };
                    let key = event.keystroke.key.as_str();
                    match key {
                        "escape" | "tab" => {
                            Self::finish(slot(view), window, cx);
                        }
                        "enter" | "return" | "space" => {
                            if !event.is_held {
                                let index = menu.selected;
                                Self::activate(view, slot, index, window, cx);
                            }
                        }
                        "up" | "down" | "home" | "end" => {
                            let len = menu.items.len();
                            let next = (1..=len)
                                .map(|step| match key {
                                    "up" => (menu.selected + len - step) % len,
                                    "down" => (menu.selected + step) % len,
                                    "home" => step - 1,
                                    _ => len - step,
                                })
                                .find(|&index| menu.items[index].enabled);
                            if let Some(index) = next {
                                menu.selected = index;
                                menu.scroll.scroll_to_item(index);
                                cx.notify();
                            }
                        }
                        _ => return,
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }),
            )
            .children(self.items.iter().enumerate().map(|(index, item)| {
                let id = format!("{}/{}", self.id, item.id);
                let selected = self.selected == index && window.last_input_was_keyboard();
                let entry = row(id.clone(), item.label.clone(), item.enabled)
                    .tab_stop(false)
                    .aria_selected(selected)
                    .when(selected, |entry| entry.bg(color("controls.controlHover")))
                    .when_some(item.icon, |entry, icon| {
                        entry.child(
                            crate::icons::glyph(icon, color("controls.text").into()).size(px(14.)),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(item.label.clone()),
                    )
                    .when(item.checked, |entry| {
                        entry.aria_toggled(gpui::Toggled::True).child(
                            crate::icons::glyph("check", color("controls.text").into())
                                .size(px(14.)),
                        )
                    })
                    .when(item.enabled, |entry| {
                        entry.on_hover(cx.listener(move |view, hovered: &bool, window, cx| {
                            if *hovered
                                && !window.last_input_was_keyboard()
                                && let Some(menu) = slot(view)
                            {
                                menu.selected = index;
                                cx.notify();
                            }
                        }))
                    });
                crate::workspace::preferences::shell::action(
                    entry,
                    id,
                    item.enabled,
                    cx,
                    move |view, window, cx| Self::activate(view, slot, index, window, cx),
                )
            }));
        gpui::deferred(at(self.position, menu)).with_priority(2)
    }
}

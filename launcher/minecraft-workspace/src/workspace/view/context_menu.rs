// SPDX-License-Identifier: GPL-3.0-only

use gpui::{
    Div, ElementId, IntoElement, Pixels, Point, Role, SharedString, Stateful, div, prelude::*, px,
};

use crate::workspace::theme::{self, color};

pub(in crate::workspace) const ROW_HEIGHT: f32 = 28.;

pub(in crate::workspace) fn surface(
    id: impl Into<ElementId>,
    accessibility_id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    width: f32,
) -> Stateful<Div> {
    div()
        .id(id)
        .accessibility_id(accessibility_id)
        .role(Role::Menu)
        .aria_label(label)
        .flex()
        .flex_col()
        .w(px(width))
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

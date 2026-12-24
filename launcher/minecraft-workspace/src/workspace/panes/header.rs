mod layout;

use std::{cell::Cell, rc::Rc};

use gpui::{
    AccessibleAction, Context, DispatchPhase, Div, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, Role, SharedString, Stateful, Window, canvas, div, prelude::*, px, relative,
};

use crate::{
    icons::inherited_glyph,
    keybindings::{PaneAction, PaneDirection},
};

use super::super::{
    Tab, Workspace,
    pane_appearance::{HOVER_HEADER_PILL_HEIGHT, HeaderBehavior, Style},
    tabs::PaneRect,
    theme::{color, number},
    view::{
        CHROME_OVERLAY_INSET, IconLocation, PANE_BUTTON_SIZE, disabled_control, icon_button,
        window_drag_area, workspace_action,
    },
};

use layout::{CONTROLS_PILL_PADDING, HoverLayout, Layout, TITLE_PILL_PADDING, Title};

const HOVER_EDGE_PADDING: f32 = 8. + CHROME_OVERLAY_INSET;
const TITLE_ZONE: &str = "pane-title-hover-zone";
const CONTROLS_ZONE: &str = "pane-controls-hover-zone";

pub(super) struct PaneHeaderGeometry {
    pub width: f32,
    pub toolbar_space: [f32; 2],
    pub drag_window: bool,
}

pub(super) struct HoverHeaderGeometry {
    pub frame: PaneRect,
    pub workspace_width: f32,
    pub pane_height: f32,
    pub toolbar_space: [f32; 2],
    pub top_row: bool,
}

struct LibraryTime(String);

impl Render for LibraryTime {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("library-total-playtime")
            .accessibility_id("library-total-playtime")
            .role(gpui::Role::Status)
            .aria_label(self.0.clone())
            .px_2()
            .py_1()
            .rounded_md()
            .text_xs()
            .bg(color("window.surface"))
            .text_color(color("window.text"))
            .child(self.0.clone())
    }
}

impl Workspace {
    pub(in crate::workspace) fn pane_heading(&self, leaf: &Tab, scale: f32) -> Div {
        self.pane_heading_shell(scale)
            .child(self.pane_title(leaf, scale, Title::Full, true))
    }

    fn pane_surface_alpha(&self, leaf: &Tab) -> f32 {
        self.pane_appearance
            .surface_alpha(leaf == self.tabs.selected())
    }

    fn pane_heading_shell(&self, scale: f32) -> Div {
        let unit = |value: f32| px(value * scale);
        let compact = self.pane_appearance.style == Style::Compact;
        div()
            .h(unit(self.pane_appearance.chrome_header_height()))
            .flex_none()
            .flex()
            .items_center()
            .px(unit(if compact { 5. } else { 8. }))
            .overflow_hidden()
            .when(!compact, |header| {
                header.rounded_t(unit(
                    (number("sidebar.borderRadius") - super::BORDER).max(0.),
                ))
            })
    }

    fn pane_title(&self, leaf: &Tab, scale: f32, title: Title, shown: bool) -> Div {
        let unit = |value: f32| px(value * scale);
        let label: SharedString = self.tab_title(leaf).to_owned().into();
        let compact = self.pane_appearance.style == Style::Compact;
        let overlay = self.pane_appearance.header_behavior == HeaderBehavior::Hover;
        div()
            .when(!overlay, |title| title.flex_1().pr(unit(4.)))
            .when(overlay, |title| {
                title
                    .when(shown, |title| title.occlude())
                    .flex_shrink_1()
                    .rounded_full()
                    .px(unit(TITLE_PILL_PADDING))
                    .h(unit(HOVER_HEADER_PILL_HEIGHT))
                    .bg(color("controls.button").alpha(self.pane_surface_alpha(leaf)))
            })
            .min_w(unit(
                layout::ICON_WIDTH + if overlay { 2. * TITLE_PILL_PADDING } else { 4. },
            ))
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(unit(if compact { 4. } else { 6. }))
            .text_size(unit(13.))
            .text_color(color("sidebar.text"))
            .child({
                let icon = self.pane_icon(leaf, unit(layout::ICON_WIDTH));
                if scale == 1. && shown {
                    div()
                        .relative()
                        .flex_none()
                        .size(unit(layout::ICON_WIDTH))
                        .child(icon.group_hover("pane-handle", |s| s.opacity(0.)))
                        .child(
                            inherited_glyph("move")
                                .absolute()
                                .top(px(3.))
                                .left(px(3.))
                                .size(px(12.))
                                .opacity(0.)
                                .group_hover("pane-handle", |s| s.opacity(1.)),
                        )
                } else {
                    icon
                }
            })
            .when(title == Title::Full, |title| {
                title.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(label)
                        .id("pane-title")
                        .when_some(
                            self.global_play_time
                                .as_ref()
                                .filter(|_| matches!(leaf, Tab::Library(_)) && scale == 1.),
                            |heading, duration| {
                                let label = format!("Total play time · {duration}");
                                heading.tooltip(move |_, cx| {
                                    cx.new(|_| LibraryTime(label.clone())).into()
                                })
                            },
                        ),
                )
            })
    }

    pub(super) fn pane_header(
        &self,
        leaf: &Tab,
        show_controls: bool,
        geometry: PaneHeaderGeometry,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let PaneHeaderGeometry {
            width,
            toolbar_space: [leading_space, trailing_space],
            drag_window,
        } = geometry;
        let compact = self.pane_appearance.style == Style::Compact;
        let padding = if compact { 5. } else { 8. };
        let layout = Layout::new(
            width - 2. * padding - leading_space - trailing_space,
            false,
            compact,
            self.toolbar_buttons.pane_count(self.tabs.is_zoomed()),
        );
        let focus = self.pane_header_focus(leaf, cx);
        let focused = focus.contains_focused(window, cx) && !focus.is_focused(window);
        self.pane_heading_shell(1.)
            .bg(super::pane_background(leaf).opacity(self.pane_surface_alpha(leaf)))
            .id("workspace-pane-header")
            .track_focus(&focus)
            .tab_stop(false)
            .pl(px(leading_space + padding))
            .pr(px(trailing_space + padding))
            .when(layout.title != Title::Hidden, |header| {
                let title = self
                    .pane_title(leaf, 1., layout.title, true)
                    .flex_initial()
                    .ml(px(-4.))
                    .pl(px(4.))
                    .h(px(26.))
                    .rounded_full();
                header.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .child(self.pane_handle(leaf, title, cx))
                        .when(drag_window, |row| {
                            row.child(
                                window_drag_area("pane-header-window-drag")
                                    .flex_1()
                                    .h_full(),
                            )
                        }),
                )
            })
            .when(drag_window && layout.title == Title::Hidden, |header| {
                header.child(
                    window_drag_area("pane-header-window-drag")
                        .flex_1()
                        .h_full(),
                )
            })
            .when(layout.controls > 0, |header| {
                header.child(self.pane_controls(leaf, layout, false, true, cx).when(
                    !show_controls && !focused,
                    |row| {
                        if self.hovered_game.is_some() || self.dragging_divider.is_some() {
                            row.invisible()
                        } else {
                            row.opacity(0.)
                                .group_hover("workspace-pane", |style| style.opacity(1.))
                        }
                    },
                ))
            })
    }

    pub(super) fn hover_pane_header(
        &self,
        leaf: &Tab,
        geometry: HoverHeaderGeometry,
        window: &Window,
        cx: &Context<Self>,
    ) -> (u8, Stateful<Div>) {
        let focus = self.pane_header_focus(leaf, cx);
        let focused = focus.contains_focused(window, cx) && !focus.is_focused(window);
        let hovered = self
            .hovered_pane_header
            .as_ref()
            .is_some_and(|(pane, _)| pane == leaf);
        let shown = focused || hovered;
        let compact = self.pane_appearance.style == Style::Compact;
        let HoverHeaderGeometry {
            frame,
            workspace_width,
            pane_height,
            toolbar_space,
            top_row,
        } = geometry;
        let [leading, trailing] = if top_row { toolbar_space } else { [0.; 2] };
        let edge = super::BORDER + HOVER_EDGE_PADDING;
        let pane = [
            frame.x * workspace_width + super::BORDER,
            (frame.x + frame.width) * workspace_width - super::BORDER,
        ];
        let workspace = [edge + leading, workspace_width - edge - trailing];
        let local = [
            (pane[0] + HOVER_EDGE_PADDING).max(workspace[0]),
            (pane[1] - HOVER_EDGE_PADDING).min(workspace[1]),
        ];
        let anchor = [
            pane[0].max(leading + super::BORDER),
            pane[1].min(workspace_width - trailing - super::BORDER),
        ];
        let HoverLayout {
            left,
            width,
            spill,
            content,
        } = HoverLayout::new(
            local,
            workspace,
            shown,
            compact,
            self.toolbar_buttons.pane_count(self.tabs.is_zoomed()),
        );
        let title = if spill { Title::Hidden } else { content.title };
        let pane_index = self.tabs.pane_index(leaf).unwrap_or_default();
        let header = div()
            .absolute()
            .top(relative(frame.y))
            .mt(px(super::BORDER))
            .left_0()
            .h(px(
                (pane_height - 2. * super::BORDER).clamp(0., 42. + CHROME_OVERLAY_INSET)
            ))
            .overflow_hidden()
            .w_full()
            .id(("workspace-pane-hover-header", pane_index))
            .track_focus(&focus)
            .tab_stop(false)
            .when(spill && anchor[1] > anchor[0], |header| {
                header.child(
                    div()
                        .absolute()
                        .left(px(anchor[0]))
                        .w(px(anchor[1] - anchor[0]))
                        .h_full()
                        .child(self.pane_header_zone(leaf, CONTROLS_ZONE, focused)),
                )
            })
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .w(px(width))
                    .h_full()
                    .flex()
                    .items_start()
                    .overflow_hidden()
                    .when(!shown, |header| header.opacity(0.))
                    .when(title != Title::Hidden, |header| {
                        header.child(
                            self.hover_header_column()
                                .when(content.controls > 0, |column| {
                                    column.pr(px(layout::PILL_GAP))
                                })
                                .child(self.pane_header_zone(leaf, TITLE_ZONE, focused))
                                .child(self.pane_title(leaf, 1., title, shown).map(|title| {
                                    if shown {
                                        self.pane_handle(leaf, title, cx).into_any_element()
                                    } else {
                                        title.into_any_element()
                                    }
                                })),
                        )
                    })
                    .when(content.controls > 0, |header| {
                        header.child(
                            self.hover_header_column()
                                .flex_none()
                                .when(title != Title::Hidden, |column| column.ml_auto())
                                .when(!spill || shown, |column| {
                                    column.child(self.pane_header_zone(
                                        leaf,
                                        CONTROLS_ZONE,
                                        focused,
                                    ))
                                })
                                .child(self.pane_controls(leaf, content, true, shown, cx)),
                        )
                    }),
            );
        (u8::from(focused) + 2 * u8::from(hovered), header)
    }

    fn pane_header_focus(&self, leaf: &Tab, cx: &Context<Self>) -> gpui::FocusHandle {
        self.pane_header_focus
            .borrow_mut()
            .entry(leaf.clone())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    fn pane_controls(
        &self,
        leaf: &Tab,
        layout: Layout,
        hover: bool,
        shown: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let floating = self.tabs.floating_rect(leaf).is_some();
        let split = self.tabs.has_split() || floating;
        let (zoom_icon, zoom_label) = if self.tabs.is_zoomed() {
            ("pane-restore", "Restore Pane Layout")
        } else {
            ("pane-zoom", "Zoom Pane")
        };
        let controls = [
            (
                "pane-split-right",
                "Split Right",
                PaneAction::Split(PaneDirection::Right),
                true,
            ),
            (
                "pane-split-down",
                "Split Down",
                PaneAction::Split(PaneDirection::Down),
                true,
            ),
            (
                "pane-move-to-new-tab",
                if floating { "Dock Pane" } else { "Float Pane" },
                PaneAction::ToggleFloat,
                split,
            ),
            (zoom_icon, zoom_label, PaneAction::Zoom, split),
            (
                "pane-close",
                "Close Pane",
                PaneAction::Close,
                !self.tabs.is_sole_library_pane() && !self.creating_in_pane(leaf),
            ),
        ];
        let pane_index = self.tabs.pane_index(leaf).unwrap_or_default();
        let anchor = Rc::new(Cell::new(Point::default()));
        let position = anchor.clone();
        let owner = cx.weak_entity();
        div()
            .id(("pane-controls", pane_index))
            .w(px(layout.controls_width))
            .flex_none()
            .flex()
            .items_center()
            .when(shown, |row| {
                row.relative()
                    .accessibility_id(format!("pane-controls/{pane_index}"))
                    .role(Role::Group)
                    .aria_label(crate::workspace::preferences::translate("Pane Controls"))
                    .capture_any_mouse_down(cx.listener(
                        |this, event: &MouseDownEvent, window, cx| {
                            if event.button == MouseButton::Right
                                || (event.button == MouseButton::Left && event.modifiers.control)
                            {
                                window.prevent_default();
                                cx.stop_propagation();
                                this.show_pane_controls_menu(event.position, window, cx);
                            }
                        },
                    ))
                    .on_a11y_action(AccessibleAction::ShowContextMenu, move |_, window, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.show_pane_controls_menu(position.get(), window, cx)
                        });
                    })
                    .child(
                        canvas(
                            move |bounds, _, _| anchor.set(bounds.bottom_left()),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
            })
            .when(hover, |row| {
                row.when(shown, |row| row.occlude())
                    .rounded_full()
                    .h(px(HOVER_HEADER_PILL_HEIGHT))
                    .px(px(CONTROLS_PILL_PADDING))
                    .bg(color("controls.button").alpha(self.pane_surface_alpha(leaf)))
            })
            .children(
                super::super::toolbar::Button::PANE
                    .into_iter()
                    .zip(controls)
                    .filter(|(button, _)| {
                        self.toolbar_buttons
                            .pane_visible(*button, self.tabs.is_zoomed())
                    })
                    .map(|(_, control)| control)
                    .take(layout.controls)
                    .map(|(icon, label, action, enabled)| {
                        pane_control(leaf, pane_index, icon, label, action, enabled, cx)
                    }),
            )
    }

    fn hover_header_column(&self) -> Div {
        div()
            .flex()
            .items_start()
            .flex_shrink_1()
            .min_w_0()
            .h_full()
            .pt(px((self.pane_appearance.hover_header_content_height()
                - HOVER_HEADER_PILL_HEIGHT)
                / 2.
                + CHROME_OVERLAY_INSET))
            .relative()
    }

    fn pane_header_zone(
        &self,
        pane: &Tab,
        id: &'static str,
        focused: bool,
    ) -> impl IntoElement + use<> {
        let key = (pane.clone(), id);
        let zones = self.pane_header_hover_zones.clone();
        canvas(
            |bounds, _, _| bounds,
            move |bounds, _, _, _| zones.borrow_mut().push((key, bounds, focused)),
        )
        .absolute()
        .inset_0()
    }

    pub(in crate::workspace) fn pane_header_at(
        &self,
        position: Point<Pixels>,
    ) -> Option<(Tab, &'static str)> {
        self.pane_header_hover_zones
            .borrow()
            .iter()
            .rev()
            .find(|(_, bounds, _)| bounds.contains(&position))
            .map(|(key, _, _)| key.clone())
    }

    pub(super) fn hover_pane_header_events(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let update = move |position, cx: &mut gpui::App| {
                    let dragging = cx.has_active_drag();
                    let _ = owner.update(cx, |workspace, cx| {
                        let hovered = if dragging
                            || workspace.dragging_divider.is_some()
                            || workspace.game_overlay_open()
                        {
                            None
                        } else {
                            workspace.pane_header_at(position)
                        };
                        if workspace.hovered_pane_header != hovered {
                            workspace.hovered_pane_header = hovered;
                            cx.notify();
                        }
                    });
                };
                let update_click = update.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        update(event.position, cx);
                    }
                });
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        update_click(event.position, cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

fn pane_control(
    leaf: &Tab,
    pane_index: usize,
    icon: &'static str,
    label: &'static str,
    action: PaneAction,
    enabled: bool,
    cx: &Context<Workspace>,
) -> Stateful<Div> {
    let action_id = action.shortcut_name();
    let id = if pane_index == 0 {
        action_id.to_owned()
    } else {
        format!("{action_id}/{pane_index}")
    };
    let button = icon_button(
        id,
        label,
        inherited_glyph(icon).size(px(14.)),
        IconLocation::Pane,
        cx,
    );
    let floating = action == PaneAction::ToggleFloat && label == "Dock Pane";
    let zoomed = action == PaneAction::Zoom && icon == "pane-restore";
    let button = button
        .when(
            action == PaneAction::ToggleFloat || action == PaneAction::Zoom,
            |button| {
                button.aria_toggled(if floating || zoomed {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
            },
        )
        .when(floating || zoomed, |button| {
            button
                .text_color(color("window.accent"))
                .bg(color("window.accent").opacity(0.14))
        });
    if !enabled {
        return disabled_control(button)
            .cursor_default()
            .opacity(crate::workspace::theme::DISABLED_OPACITY);
    }

    let pane = leaf.clone();
    workspace_action(
        button,
        move |this, window, cx| {
            cx.stop_propagation();
            if this.game_overlay_open()
                || this.tabs.tab_id(&pane) != this.tabs.tab_id(this.tabs.selected())
            {
                return;
            }
            if this.tabs.selected() != &pane {
                this.tabs.select(pane.clone());
            }
            this.pane_action(action, window, cx);
        },
        cx,
    )
}

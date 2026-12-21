use gpui::{
    Context, DispatchPhase, Div, MouseButton, MouseDownEvent, MouseMoveEvent, SharedString,
    Stateful, Window, canvas, div, prelude::*, px,
};

use crate::{
    icons::inherited_glyph,
    keybindings::{PaneAction, PaneDirection},
};

use super::super::{
    Tab, Workspace,
    pane_appearance::{HOVER_HEADER_PILL_HEIGHT, HeaderBehavior, Style},
    theme::{color, number},
    view::{
        CHROME_OVERLAY_INSET, IconLocation, PANE_BUTTON_SIZE, disabled_control, icon_button,
        workspace_action,
    },
};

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
        self.pane_heading_shell(leaf, scale)
            .child(self.pane_title(leaf, scale))
    }

    fn pane_heading_shell(&self, leaf: &Tab, scale: f32) -> Div {
        let unit = |value: f32| px(value * scale);
        let compact = self.pane_appearance.style == Style::Compact;
        let overlay = self.pane_appearance.header_behavior == HeaderBehavior::Hover;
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
            .when(!overlay, |header| header.bg(super::pane_background(leaf)))
    }

    fn pane_title(&self, leaf: &Tab, scale: f32) -> Div {
        let unit = |value: f32| px(value * scale);
        let title: SharedString = self.tab_title(leaf).to_owned().into();
        let compact = self.pane_appearance.style == Style::Compact;
        let overlay = self.pane_appearance.header_behavior == HeaderBehavior::Hover;
        div()
            .when(!overlay, |title| title.flex_1().pr(unit(4.)))
            .when(overlay, |title| {
                title
                    .occlude()
                    .flex_shrink_1()
                    .rounded_full()
                    .px(unit(11.))
                    .h(unit(HOVER_HEADER_PILL_HEIGHT))
                    .bg(color("controls.button").alpha(1.))
            })
            .min_w(unit(14.))
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(unit(if compact { 4. } else { 6. }))
            .text_size(unit(13.))
            .text_color(color("sidebar.text"))
            .child(self.pane_icon(leaf, unit(18.)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(title)
                    .id("pane-title")
                    .when_some(
                        self.global_play_time
                            .as_ref()
                            .filter(|_| matches!(leaf, Tab::Library(_)) && scale == 1.),
                        |heading, duration| {
                            let label = format!("Total play time · {duration}");
                            heading
                                .tooltip(move |_, cx| cx.new(|_| LibraryTime(label.clone())).into())
                        },
                    ),
            )
    }

    pub(super) fn pane_header(
        &self,
        leaf: &Tab,
        show_controls: bool,
        [leading_space, trailing_space]: [f32; 2],
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let split = self.tabs.has_split();
        let pane_index = self.tabs.pane_index(leaf).unwrap_or_default();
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
                "Move Pane to New Tab",
                PaneAction::MoveToNewTab,
                split,
            ),
            (zoom_icon, zoom_label, PaneAction::Zoom, split),
            (
                "pane-close",
                "Close Pane",
                PaneAction::Close,
                !self.tabs.is_sole_library_pane(),
            ),
        ];
        let pane = leaf.clone();
        let overlay = self.pane_appearance.header_behavior == HeaderBehavior::Hover;
        let edge_padding = if overlay {
            8. + CHROME_OVERLAY_INSET
        } else if self.pane_appearance.style == Style::Compact {
            5.
        } else {
            8.
        };
        let focus = self
            .pane_header_focus
            .borrow_mut()
            .entry(leaf.clone())
            .or_insert_with(|| cx.focus_handle())
            .clone();
        let header_focused = focus.contains_focused(window, cx) && !focus.is_focused(window);
        let header_hovered = self
            .hovered_pane_header
            .as_ref()
            .is_some_and(|(pane, _)| pane == leaf);
        let title = self.pane_title(leaf, 1.);
        self.pane_heading_shell(leaf, 1.)
            .id("workspace-pane-header")
            .track_focus(&focus)
            .tab_stop(false)
            .when(overlay, |header| {
                header
                    .h(px(42. + CHROME_OVERLAY_INSET))
                    .px(px(edge_padding))
                    .items_start()
                    .when(!header_focused && !header_hovered, |header| {
                        header.opacity(0.)
                    })
            })
            .when(leading_space > 0., |header| {
                header.pl(px(leading_space + edge_padding))
            })
            .when(trailing_space > 0., |header| {
                header.pr(px(trailing_space + edge_padding))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.dismiss_control_tooltip();
                    if !this.game_overlay_open() && this.tabs.selected() != &pane {
                        this.select_tab(pane.clone(), cx);
                    }
                }),
            )
            .child(if overlay {
                self.pane_header_zone(leaf, "pane-title-hover-zone", title, header_focused, cx)
                    .pr(px(16.))
                    .into_any_element()
            } else {
                title.into_any_element()
            })
            .child(
                div()
                    .id("pane-controls")
                    .w(PANE_BUTTON_SIZE * controls.len() as f32)
                    .when(
                        self.pane_appearance.header_behavior == HeaderBehavior::Hover,
                        |row| {
                            row.occlude()
                                .rounded_full()
                                .w(PANE_BUTTON_SIZE * controls.len() as f32 + px(12.))
                                .h(px(HOVER_HEADER_PILL_HEIGHT))
                                .px(px(6.))
                                .items_center()
                                .bg(color("controls.button").alpha(1.))
                        },
                    )
                    .focusable()
                    .tab_stop(false)
                    .min_w_0()
                    .flex_shrink_1()
                    .overflow_hidden()
                    .flex()
                    .justify_end()
                    .when(!overlay && !show_controls && !header_focused, |row| {
                        if self.hovered_game.is_some() || self.dragging_divider.is_some() {
                            row.invisible()
                        } else {
                            row.opacity(0.)
                                .group_hover("workspace-pane", |style| style.opacity(1.))
                        }
                    })
                    .children(controls.into_iter().map(|(icon, label, action, enabled)| {
                        pane_control(leaf, pane_index, icon, label, action, enabled, cx)
                    }))
                    .map(|controls| {
                        if overlay {
                            self.pane_header_zone(
                                leaf,
                                "pane-controls-hover-zone",
                                controls,
                                header_focused,
                                cx,
                            )
                            .ml_auto()
                            .pl(px(16.))
                            .into_any_element()
                        } else {
                            controls.into_any_element()
                        }
                    }),
            )
    }

    fn pane_header_zone(
        &self,
        pane: &Tab,
        id: &'static str,
        content: impl IntoElement,
        focused: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let key = (pane.clone(), id);
        let owner = cx.weak_entity();
        let game_zones = self
            .pane_session(pane)
            .filter(|session| session.game.is_some())
            .map(|_| self.game_header_hover_zones.clone());
        div()
            .id(id)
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
            .child(
                canvas(
                    |bounds, _, _| bounds,
                    move |bounds, _, window, _| {
                        if let Some(zones) = game_zones {
                            zones.borrow_mut().push((key.clone(), bounds, focused));
                        }
                        let update = move |position, cx: &mut gpui::App| {
                            let hovered = bounds.contains(&position) && !cx.has_active_drag();
                            let _ = owner.update(cx, |workspace, cx| {
                                let current = workspace.hovered_pane_header.as_ref() == Some(&key);
                                let hovered = hovered && !workspace.game_overlay_open();
                                if hovered != current {
                                    workspace.hovered_pane_header = hovered.then(|| key.clone());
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
                .inset_0(),
            )
            .child(content)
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

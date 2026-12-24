use std::{cell::Cell, collections::HashMap, rc::Rc, time::Instant};

use gpui::{
    Anchor, BorderStyle, Bounds, Context, CursorStyle, Div, ImageSource, Pixels, Point, Render,
    Role, Stateful, Window, anchored, canvas, div, point, prelude::*, px, quad,
};

use super::{Direction, PaneRect, Tab, Workspace, position};
use crate::{
    icons::rounded_icon,
    macos,
    workspace::{tab_icons, theme::color, view::tab_pill},
};

struct MovingPane(Tab);

struct Preview {
    title: String,
    artwork: Option<ImageSource>,
    grayscale: bool,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        anchored()
            .anchor(Anchor::TopLeft)
            .position(window.mouse_position() + point(px(8.), px(8.)))
            .snap_to_window()
            .child(
                tab_pill(true, 1.)
                    .id("pane-drag-preview")
                    .accessibility_id("pane-drag-preview")
                    .role(Role::Status)
                    .aria_label(self.title.clone())
                    .max_w(px(240.))
                    .gap(px(6.))
                    .pr(px(10.))
                    .when_some(self.artwork.clone(), |pill, image| {
                        pill.child(
                            rounded_icon(image, px(4.5))
                                .grayscale(self.grayscale)
                                .flex_none()
                                .size(px(tab_icons::SIDE as f32)),
                        )
                    })
                    .child(div().min_w_0().truncate().child(self.title.clone())),
            )
    }
}

fn zone(mut bounds: Bounds<Pixels>, pointer: Point<Pixels>) -> Option<(Direction, Bounds<Pixels>)> {
    if !bounds.contains(&pointer) || bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
        return None;
    }
    let x = (pointer.x - bounds.origin.x) / bounds.size.width - 0.5;
    let y = (pointer.y - bounds.origin.y) / bounds.size.height - 0.5;
    let direction = if x.abs() > y.abs() {
        bounds.size.width /= 2.;
        if x < 0. {
            Direction::Left
        } else {
            bounds.origin.x += bounds.size.width;
            Direction::Right
        }
    } else {
        bounds.size.height /= 2.;
        if y < 0. {
            Direction::Up
        } else {
            bounds.origin.y += bounds.size.height;
            Direction::Down
        }
    };
    Some((direction, bounds))
}

impl Workspace {
    pub(super) fn pane_handle(&self, leaf: &Tab, title: Div, cx: &Context<Self>) -> Stateful<Div> {
        let owner = cx.weak_entity();
        let pane = leaf.clone();
        let index = self.tabs.pane_index(leaf).unwrap_or_default();
        let surface = self
            .pane_appearance
            .surface_alpha(self.tabs.selected() == leaf);
        let handle = title
            .id(("pane-drag-handle", index))
            .group("pane-handle")
            .hover(move |style| style.bg(color("window.hover").opacity(surface)))
            .cursor(CursorStyle::OpenHand)
            .accessibility_id(format!("pane-drag-handle/{index}"))
            .role(Role::Button)
            .aria_label(format!("Focus {}", self.tab_title(leaf)))
            .aria_selected(self.tabs.selected() == leaf);
        let handle = crate::workspace::view::workspace_action(
            handle,
            move |this, _, cx| {
                this.dismiss_control_tooltip();
                if !this.game_overlay_open() && this.tabs.selected() != &pane {
                    this.select_tab(pane.clone(), cx);
                }
            },
            cx,
        )
        .tab_stop(false);
        if !self.tabs.is_zoomed() && self.tabs.floating_rect(leaf).is_some() {
            return self.float_handle(leaf, handle, cx);
        }
        handle.on_drag(MovingPane(leaf.clone()), move |drag, _, _, cx| {
            let preview = owner
                .update(cx, |this, cx| {
                    this.dismiss_control_tooltip();
                    this.moving_pane = Some(drag.0.clone());
                    this.publish_game_layout(false);
                    cx.notify();
                    Preview {
                        title: this.tab_title(&drag.0).to_owned(),
                        artwork: (this.tab_icon_preferences.count > 0)
                            .then(|| this.tab_artwork(&drag.0)),
                        grayscale: this.tab_icon_preferences.color.grayscale(true, true),
                    }
                })
                .expect("drag source belongs to a live workspace");
            cx.new(|_| preview)
        })
    }

    pub(super) fn pane_drop_target(
        &self,
        index: usize,
        leaf: &Tab,
        rect: PaneRect,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let target = leaf.clone();
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let measured = bounds.clone();
        let radius = px(self.game_corner_radius());
        position(div(), rect)
            .id(("pane-drop-zone", index))
            .accessibility_id(format!("pane-drop-zone/{index}"))
            .role(Role::Group)
            .aria_label(format!("Split {}", self.tab_title(leaf)))
            .occlude()
            .child(
                canvas(
                    move |area, window, _| {
                        measured.set(area);
                        window.insert_hitbox(area, Default::default())
                    },
                    move |area, hit, window, _| {
                        if hit.is_hovered(window)
                            && let Some((_, half)) = zone(area, window.mouse_position())
                        {
                            let accent = color("window.accent");
                            window.paint_quad(quad(
                                half,
                                radius,
                                accent.opacity(0.23),
                                px(2.),
                                accent,
                                BorderStyle::Solid,
                            ));
                        }
                    },
                )
                .size_full(),
            )
            .on_drop(cx.listener(move |this, drag: &MovingPane, window, cx| {
                if let Some((direction, _)) = zone(bounds.get(), window.mouse_position()) {
                    this.finish_pane_move(&drag.0, &target, direction, window, cx);
                }
            }))
    }

    pub(in crate::workspace) fn tab_pane_drop_target(
        &self,
        tab: Stateful<Div>,
        id: u64,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let source_tab = self
            .moving_pane
            .as_ref()
            .and_then(|pane| self.tabs.tab_id(pane));
        let destination = self.tabs.tab_by_id(id).and_then(|pane| {
            std::iter::once(pane)
                .chain(self.tabs.tab_members(pane))
                .find(|candidate| self.tabs.floating_rect(candidate).is_none())
                .cloned()
        });
        let can_drop = destination.is_some();
        tab.on_drag_move(cx.listener(
            move |this, event: &gpui::DragMoveEvent<MovingPane>, window, cx| {
                let pending = this
                    .pane_tab_timer
                    .as_ref()
                    .is_some_and(|(target, _)| *target == id);
                let bounds = event.bounds;
                if !bounds.contains(&event.event.position) {
                    if pending {
                        this.pane_tab_timer = None;
                    }
                    return;
                }
                if pending || this.tabs.tab_id(this.tabs.selected()) == Some(id) {
                    return;
                }
                let delay = cx
                    .background_executor()
                    .timer(std::time::Duration::from_secs(2));
                let task = cx.spawn_in(window, async move |workspace, cx| {
                    delay.await;
                    let _ = cx.update(|window, app| {
                        workspace.update(app, |this, cx| {
                            if !this
                                .pane_tab_timer
                                .as_ref()
                                .is_some_and(|(target, _)| *target == id)
                            {
                                return;
                            }
                            this.pane_tab_timer = None;
                            if cx.has_active_drag()
                                && this.moving_pane.is_some()
                                && this
                                    .tabs
                                    .entry_index(id)
                                    .and_then(|index| this.tab_scroll_handle.bounds_for_item(index))
                                    .is_some_and(|slot| {
                                        slot.contains(
                                            &(window.mouse_position()
                                                - this.tab_scroll_handle.offset()),
                                        )
                                    })
                                && this.tabs.preview_entry(id)
                            {
                                this.publish_game_layout(false);
                                cx.notify();
                            }
                        })
                    });
                });
                this.pane_tab_timer = Some((id, task));
            },
        ))
        .drag_over::<MovingPane>(move |style, _, _, _| {
            if !can_drop || source_tab == Some(id) {
                return style;
            }
            style
                .bg(color("window.accent").opacity(0.18))
                .border_color(color("window.accent").opacity(0.5))
        })
        .on_drop(cx.listener(move |this, drag: &MovingPane, window, cx| {
            if this.tabs.tab_id(&drag.0) != Some(id)
                && let Some(target) = &destination
            {
                this.finish_pane_move(&drag.0, target, Direction::Right, window, cx);
            }
        }))
    }

    pub(super) fn motion_start(&self, id: u64, now: Instant) -> Option<HashMap<Tab, PaneRect>> {
        if !self.pane_motion.enabled(macos::reduce_motion()) {
            return None;
        }
        let [w, h] = self.content_size();
        let (_, layout) = self.tabs.layout_for_tab(id, w, h)?;
        if layout
            .panes
            .iter()
            .any(|(pane, _)| self.pane_session(pane).is_some_and(|s| s.game.is_some()))
        {
            return None;
        }
        let progress = self.pane_motion.progress(id, now);
        Some(
            layout
                .panes
                .into_iter()
                .map(|(pane, rect)| {
                    let start = progress.map_or(rect, |t| self.pane_motion.rect(pane, rect, t));
                    (pane.clone(), start)
                })
                .collect(),
        )
    }

    pub(in crate::workspace) fn cancel_pane_move(&mut self, cx: &mut Context<Self>) {
        self.pane_tab_timer = None;
        if let Some(source) = self.moving_pane.take()
            && let Some(id) = self.tabs.tab_id(&source)
        {
            self.tabs.preview_entry(id);
        }
        self.publish_selection();
        cx.notify();
    }

    fn finish_pane_move(
        &mut self,
        source: &Tab,
        target: &Tab,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.tabs.tab_id(target) else {
            return;
        };
        let now = Instant::now();
        let start = self.motion_start(id, now);
        if self.moving_pane.as_ref() != Some(source)
            || !self.tabs.relocate(source, target, direction)
        {
            self.cancel_pane_move(cx);
            return;
        }
        self.pane_tab_timer = None;
        self.moving_pane = None;
        if let Some(previous) = start {
            self.pane_motion.begin(id, previous, Some(direction), now);
        }
        if matches!(source, Tab::Library(_)) {
            window.focus(&self.focus, cx);
        }
        self.tab_selected(cx);
    }
}

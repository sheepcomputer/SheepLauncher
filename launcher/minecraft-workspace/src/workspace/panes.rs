mod floating;
pub(super) use floating::{FloatDrag, Rebound};
mod header;
mod movement;

use std::time::Instant;

use gpui::{
    AccessibleAction, Context, CursorStyle, DispatchPhase, Div, ElementId, HoverListenerMode,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Rgba, Stateful, Window, canvas, div,
    prelude::*, px, relative,
};

use super::{
    Session, Tab, Workspace,
    pane_appearance::{self, GameFill, HighlightAnimation},
    pane_highlight,
    tabs::{Axis, Direction, Divider, PaneLayout, PaneRect, Tabs},
    theme::{color, preset_color},
    view::{INSTANCE_PANEL_INSET, INSTANCE_PANEL_TOP_INSET, disabled_control, instance_panel},
};
use crate::{
    keybindings::{PaneAction, PaneDirection},
    launch::RunningGame,
    macos,
};

const BORDER: f32 = 1.;

#[derive(Clone, Copy)]
struct ResizeTarget {
    rect: PaneRect,
    cursor: CursorStyle,
    primary: Divider,
    secondary: Option<Divider>,
}

#[derive(Clone, Copy)]
pub(super) struct PaneDrag {
    target: ResizeTarget,
    start: gpui::Point<gpui::Pixels>,
    snapped: [bool; 2],
}

impl PaneDrag {
    fn resize(&mut self, tabs: &mut Tabs, [w, h]: [f32; 2], event: &MouseMoveEvent) -> bool {
        let delta = event.position - self.start;
        let mut resized = false;
        for (i, divider) in [Some(self.target.primary), self.target.secondary]
            .into_iter()
            .flatten()
            .enumerate()
        {
            let rect = divider.rect;
            let ratio = divider.ratio_at(
                rect.x + rect.width / 2. + f32::from(delta.x) / w,
                rect.y + rect.height / 2. + f32::from(delta.y) / h,
            );
            self.snapped[i] =
                !event.modifiers.alt && divider.snap_ratio(ratio, [w, h], self.snapped[i]);
            let ratio = if self.snapped[i] {
                Divider::SNAP_RATIO
            } else {
                ratio
            };
            resized |= divider.apply_ratio(tabs, ratio);
        }
        resized
    }
}

fn resize_targets(layout: &PaneLayout<'_>, [w, h]: [f32; 2]) -> Vec<ResizeTarget> {
    let mut targets: Vec<_> = layout
        .dividers
        .iter()
        .map(|&divider| ResizeTarget {
            rect: divider.resize_zone(w, h),
            cursor: divider.cursor(),
            primary: divider,
            secondary: None,
        })
        .collect();
    if targets.len() < 2 {
        return targets;
    }

    for (_, pane) in &layout.panes {
        let columns = pane.adjacent_dividers(Axis::Horizontal, &layout.dividers);
        let rows = pane.adjacent_dividers(Axis::Vertical, &layout.dividers);
        for (x, column) in columns.into_iter().enumerate() {
            let Some(column) = column else { continue };
            for (y, row) in rows.into_iter().enumerate() {
                let Some(row) = row else { continue };
                let (left, width) = corner_span(column.rect.x, column.rect.width, w, x == 0);
                let (top, height) = corner_span(row.rect.y, row.rect.height, h, y == 0);
                targets.push(ResizeTarget {
                    rect: PaneRect {
                        x: left,
                        y: top,
                        width,
                        height,
                    },
                    cursor: if x == y {
                        CursorStyle::ResizeUpLeftDownRight
                    } else {
                        CursorStyle::ResizeUpRightDownLeft
                    },
                    primary: column,
                    secondary: Some(row),
                });
            }
        }
    }
    targets
}

fn corner_span(start: f32, gutter: f32, extent: f32, leading: bool) -> (f32, f32) {
    let inset = 5. / extent;
    let center = start + gutter / 2.;
    if leading {
        (center, gutter / 2. + inset)
    } else {
        (start - inset, gutter / 2. + inset + 1. / extent)
    }
}

pub(super) fn frame_insets(appearance: pane_appearance::Preferences) -> [f32; 2] {
    match appearance.style {
        pane_appearance::Style::Comfortable => [INSTANCE_PANEL_INSET, INSTANCE_PANEL_TOP_INSET],
        pane_appearance::Style::Compact => [0., 0.],
    }
}

pub(super) fn layout_size(
    [width, height]: [f32; 2],
    appearance: pane_appearance::Preferences,
) -> [f32; 2] {
    let [edge, top] = frame_insets(appearance);
    [(width - 2. * edge).max(1.), (height - top - edge).max(1.)]
}

impl Divider {
    fn resize_zone(self, width: f32, height: f32) -> PaneRect {
        let mut zone = self.rect;
        match self.axis {
            Axis::Horizontal => {
                let reach = if zone.width == 0. { 5. } else { BORDER };
                zone.x -= reach / width;
                zone.width += 2. * reach / width;
            }
            Axis::Vertical => {
                let reach = if zone.height == 0. { 5. } else { BORDER };
                zone.y -= reach / height;
                zone.height += 2. * reach / height;
            }
        }
        zone
    }

    fn cursor(self) -> CursorStyle {
        match self.axis {
            Axis::Horizontal => CursorStyle::ResizeColumn,
            Axis::Vertical => CursorStyle::ResizeRow,
        }
    }
}

impl From<PaneDirection> for Direction {
    fn from(direction: PaneDirection) -> Self {
        match direction {
            PaneDirection::Left => Self::Left,
            PaneDirection::Right => Self::Right,
            PaneDirection::Up => Self::Up,
            PaneDirection::Down => Self::Down,
        }
    }
}

impl Workspace {
    pub(super) fn pane_area(
        viewport: gpui::Size<gpui::Pixels>,
        [left, top, right, bottom]: [f32; 4],
        fullscreen_inset: f32,
    ) -> [f32; 2] {
        [
            (f32::from(viewport.width) - left - right - 2.).max(1.),
            (f32::from(viewport.height) - top - bottom - fullscreen_inset - 1.).max(1.),
        ]
    }

    pub(super) fn preferred_viewport_size(&self, [width, height]: [u32; 2]) -> [f32; 2] {
        let [pad_x, pad_y] = self.pane_appearance.game_padding();
        let [edge, top_edge] = frame_insets(self.pane_appearance);
        let pane_width = width as f32 + 2. * (BORDER + edge + pad_x as f32);
        let mut content_width = pane_width;
        if self.game_sidebar_open {
            for _ in 0..5 {
                content_width = pane_width + Self::sidebar_extent(content_width);
            }
        }
        let [left, top, right, bottom] = self.pane_insets;
        [
            content_width + left + right + 2.,
            height as f32
                + 2. * (BORDER + pad_y as f32)
                + self.pane_appearance.header_height()
                + top_edge
                + edge
                + top
                + bottom
                + 1.,
        ]
    }

    pub(super) fn update_pane_size(
        &mut self,
        window: &Window,
        fullscreen_inset: f32,
        insets: [f32; 4],
    ) {
        let insets_changed = self.pane_insets != insets;
        if insets_changed {
            self.pane_insets = insets;
            macos::set_overview_pane_insets(insets);
        }
        let size = Self::pane_area(window.viewport_size(), insets, fullscreen_inset);
        if insets_changed || self.pane_size != size {
            self.pane_size = size;
            if self.sessions.iter().any(|session| session.game.is_some()) {
                self.scroll_to_selected_tab();
                self.update_game_placement();
            }
        }
    }

    pub(super) fn pane_session(&self, pane: &Tab) -> Option<&Session> {
        let Tab::Game(key) = pane else { return None };
        self.sessions.iter().find(|s| &s.key == key)
    }

    pub(super) fn game_overlay_open(&self) -> bool {
        self.moving_pane.is_some()
            || self.floating_drag.is_some()
            || self.toolbar_menu.is_some()
            || self.sidebar_menu.is_some()
            || self.customizing_sidebar
            || self.toolbar_menu_blocked()
    }

    pub(super) fn toolbar_menu_blocked(&self) -> bool {
        self.palette.is_some()
            || self.tab_overlay_open()
            || self.tab_close_pending
            || self.sheep.prompt_open
            || self.dragging_divider.is_some()
            || self.dialog.is_some()
    }

    pub(super) fn workspace_layout(&self, area: [f32; 2]) -> WorkspaceLayout<'_> {
        WorkspaceLayout::new(
            self.tabs.layout(area[0], area[1]),
            area,
            self.pane_appearance,
        )
    }

    pub(super) fn visible_games(&self) -> Vec<(u32, [f32; 4])> {
        if let Some(pid) = self.game_only {
            return vec![(pid, [0., 0., 1., 1.])];
        }
        let layout = self.workspace_layout(self.content_size());
        let left_sidebar = if self.instance_sidebar_on_left() {
            self.sidebar_width()
        } else {
            0.
        };
        layout
            .panes()
            .filter_map(|(pane, _, geometry)| {
                if self.float_preview(pane) >= 1. {
                    return None;
                }
                let pid = self.pane_session(pane)?.game.as_ref()?.id();
                let placement = geometry.native_rect(self.pane_size, left_sidebar);
                (placement[2] > 0. && placement[3] > 0.).then_some((pid, placement))
            })
            .collect()
    }

    pub(super) fn game_occlusions(&self, games: &[(u32, [f32; 4])]) -> Vec<(u32, [f32; 4])> {
        if games.is_empty() || self.game_only.is_some() || self.tabs.is_zoomed() {
            return Vec::new();
        }
        let [w, h] = self.content_size();
        let [edge, top_edge] = frame_insets(self.pane_appearance);
        let sidebar = if self.instance_sidebar_on_left() {
            self.sidebar_width()
        } else {
            0.
        };
        let layout = self.tabs.layout(w, h);
        let mut cutouts = Vec::new();
        let mut higher_panes: Vec<[f32; 4]> = Vec::new();
        for &(pane, rect) in layout.panes.iter().rev() {
            if self.float_preview(pane) >= 1. {
                continue;
            }
            if let Some(pid) = self
                .pane_session(pane)
                .and_then(|session| session.game.as_ref())
                .map(RunningGame::id)
                && let Some(&(_, game)) = games.iter().find(|entry| entry.0 == pid)
            {
                let [left, top, width, height] = game;
                for &[x, y, w, h] in &higher_panes {
                    let x0 = left.max(x);
                    let y0 = top.max(y);
                    let x1 = (left + width).min(x + w);
                    let y1 = (top + height).min(y + h);
                    if x1 > x0 && y1 > y0 {
                        cutouts.push((pid, [x0, y0, x1 - x0, y1 - y0]));
                    }
                }
            }
            if self.tabs.floating_rect(pane).is_some() {
                let [width, height] = self.pane_size;
                if width <= 0. || height <= 0. {
                    continue;
                }
                let x0 = (sidebar + edge + rect.x * w).round().clamp(0., width);
                let y0 = (top_edge + rect.y * h).round().clamp(0., height);
                let x1 = (sidebar + edge + (rect.x + rect.width) * w)
                    .round()
                    .clamp(x0, width);
                let y1 = (top_edge + (rect.y + rect.height) * h)
                    .round()
                    .clamp(y0, height);
                higher_panes.push([
                    x0 / width,
                    y0 / height,
                    (x1 - x0) / width,
                    (y1 - y0) / height,
                ]);
            }
        }
        cutouts
    }

    pub(super) fn reflect_game_focus(&mut self, pid: u32, cx: &mut Context<Self>) {
        if self.game_only.is_some() || self.game_overlay_open() || !self.tabs.has_split() {
            return;
        }
        let [w, h] = self.content_size();
        let target = self
            .tabs
            .layout(w, h)
            .panes
            .into_iter()
            .find_map(|(leaf, _)| {
                (self
                    .pane_session(leaf)
                    .and_then(|s| s.game.as_ref())
                    .map(RunningGame::id)
                    == Some(pid))
                .then(|| leaf.clone())
            });
        if let Some(target) = target
            && &target != self.tabs.selected()
        {
            self.tabs.select(target);
            self.publish_launcher_focus();
            cx.notify();
        }
    }

    fn detach_pane(&mut self, pane: &Tab) {
        self.detach_session(pane);
        self.tabs.remove(pane);
    }

    pub(super) fn pane_action(
        &mut self,
        action: PaneAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(action, PaneAction::Close) && self.tabs.is_sole_library_pane() {
            return;
        }
        let [w, h] = self.content_size();
        let selected = self.tabs.selected().clone();
        let split = match action {
            PaneAction::Split(direction) => Some(direction.into()),
            PaneAction::SplitAuto => Some(self.tabs.layout(w, h).rect(&selected).map_or(
                Direction::Right,
                |rect| {
                    if rect.width * w >= rect.height * h {
                        Direction::Right
                    } else {
                        Direction::Down
                    }
                },
            )),
            _ => None,
        };
        let animates = split.is_some()
            || matches!(
                action,
                PaneAction::Close
                    | PaneAction::CloseOthers
                    | PaneAction::Move(_)
                    | PaneAction::Resize(_)
                    | PaneAction::Zoom
                    | PaneAction::Balance
                    | PaneAction::ToggleFloat
                    | PaneAction::MoveToNewTab
            );
        let tab_id = self.tabs.tab_id(&selected);
        let now = Instant::now();
        let previous = tab_id
            .filter(|_| animates)
            .and_then(|id| self.motion_start(id, now));
        let changed = match action {
            PaneAction::Split(_) | PaneAction::SplitAuto => {
                self.tabs.split(split.expect("split direction"));
                true
            }
            PaneAction::Close => {
                self.detach_pane(&selected);
                true
            }
            PaneAction::CloseOthers => {
                let siblings: Vec<_> = self
                    .tabs
                    .tab_members(&selected)
                    .into_iter()
                    .filter(|leaf| *leaf != &selected)
                    .cloned()
                    .collect();
                for sibling in &siblings {
                    self.detach_pane(sibling);
                }
                !siblings.is_empty()
            }
            PaneAction::Back => self.tabs.navigate_history(false),
            PaneAction::Forward => self.tabs.navigate_history(true),
            PaneAction::ToggleFloat => self.toggle_float(&selected, [w, h]),
            PaneAction::MoveToNewTab => self.tabs.move_to_new_tab(),
            PaneAction::Focus(d) => self.tabs.focus_direction(d.into(), w, h),
            PaneAction::FocusNext => self.tabs.cycle_pane(true),
            PaneAction::FocusPrevious => self.tabs.cycle_pane(false),
            PaneAction::Move(d) => self.tabs.swap_focused(d.into(), w, h),
            PaneAction::Resize(d) => self.tabs.resize_focused(d.into(), w, h),
            PaneAction::Zoom => self.tabs.toggle_zoom(),
            PaneAction::Balance => self.tabs.balance(),
        };
        self.cancel_pane_resize();
        if changed
            && let Some(tab_id) = tab_id
            && self.tabs.tab_id(self.tabs.selected()) == Some(tab_id)
            && let Some(previous) = previous
        {
            self.pane_motion.begin(tab_id, previous, split, now);
        }
        if changed && self.tabs.selected() != &selected {
            if matches!(self.tabs.selected(), Tab::Library(_)) {
                cx.activate(true);
                window.activate_window();
                window.focus(&self.focus, cx);
            }
            self.tab_selected(cx);
        } else {
            self.publish_selection();
            cx.notify();
        }
    }

    pub(super) fn game_corner_radius(&self) -> f32 {
        if self.game_only.is_some() || self.pane_appearance.style == pane_appearance::Style::Compact
        {
            return 0.;
        }
        let [horizontal, vertical] = self.pane_appearance.game_padding();
        let inset = BORDER + horizontal.max(vertical) as f32;
        (super::theme::number("sidebar.borderRadius") - inset).max(0.)
    }

    pub(super) fn pane_program_color(&self, pid: Option<u32>) -> Option<Rgba> {
        if self.pane_appearance.game_fill == GameFill::Always {
            return None;
        }
        self.selection.as_ref().ok()?.pane_program_color(pid?, true)
    }

    pub(super) fn workspace_panes(
        &mut self,
        [top_left_header_space, top_right_header_space]: [f32; 2],
        dim_highlight: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let now = Instant::now();
        self.pane_header_hover_zones.borrow_mut().clear();
        self.game_pane_bounds.borrow_mut().clear();
        self.pane_header_focus
            .borrow_mut()
            .retain(|pane, _| self.tabs.tab_id(pane).is_some());
        self.library_keyboard
            .borrow_mut()
            .retain(|pane, _| self.tabs.tab_id(&Tab::Library(*pane)).is_some());
        self.library_scrolls
            .borrow_mut()
            .retain(|pane, _| self.tabs.tab_id(&Tab::Library(*pane)).is_some());
        let [w, h] = self.content_size();
        let layout = WorkspaceLayout::new(self.tabs.layout(w, h), [w, h], self.pane_appearance);
        let split = layout.split.panes.len() > 1;
        let reduced_motion = macos::reduce_motion();
        let progress = if self.pane_motion.enabled(reduced_motion)
            && !layout.split.panes.iter().any(|(pane, _)| {
                self.pane_session(pane)
                    .is_some_and(|session| session.game.is_some())
            }) {
            self.tabs
                .tab_id(self.tabs.selected())
                .and_then(|id| self.pane_motion.progress(id, now))
        } else {
            None
        };
        let targets = if progress.is_some() {
            window.request_animation_frame();
            Vec::new()
        } else {
            self.pane_motion.clear();
            layout.targets()
        };
        let resizing = self.dragging_divider.is_some();
        let hover_headers =
            self.pane_appearance.header_behavior == pane_appearance::HeaderBehavior::Hover;
        let mut headers = Vec::new();
        let mut floats = Vec::new();
        let mut outlines = Vec::new();
        let game_radius = px(self.game_corner_radius());
        let extension = self.compact_frame_extension();
        let mut area = div().relative().flex_1().min_w_0().min_h_0().when(
            extension == 0. && self.floating_drag.is_none() && self.rebound.is_none(),
            |area| area.overflow_hidden(),
        );
        let mut active_frame = None;
        for (leaf, rect, geometry) in layout.panes() {
            let floating = self.tabs.floating_rect(leaf).is_some() && !self.tabs.is_zoomed();
            let preview = self.float_preview(leaf);
            if preview >= 1. {
                continue;
            }
            let mut frame = progress.map_or(rect, |t| self.pane_motion.rect(leaf, rect, t));
            if preview > 0. {
                let scale = 1. - 0.72 * preview;
                frame.width *= scale;
                frame.height *= scale;
                match self.toolbar.layout {
                    super::toolbar::Layout::Right => frame.x += rect.width - frame.width,
                    super::toolbar::Layout::Below => frame.y += rect.height - frame.height,
                    _ => {}
                }
            }
            let key = leaf.clone();
            let focused = leaf == self.tabs.selected();
            if focused
                && self.pane_appearance.active_edges
                && self.pane_appearance.highlight_opacity > 0
            {
                active_frame = Some(frame);
            }
            let pid = self
                .pane_session(leaf)
                .and_then(|s| s.game.as_ref())
                .map(RunningGame::id);
            let transparent = pid.is_some_and(|pid| self.presented_backdrops.contains(&pid));
            let id = match leaf {
                Tab::Library(id) => ElementId::from(("library-pane", *id)),
                Tab::Game(path) => ElementId::Path(path.as_path().into()),
            };
            let body = div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                    if this.game_overlay_open() {
                        return;
                    }
                    if pid.is_some()
                        && this
                            .pane_header_focus
                            .borrow()
                            .get(&key)
                            .is_some_and(|focus| focus.contains_focused(window, cx))
                    {
                        window.blur(cx);
                        if this.publish_game_header_chrome(&[]) {
                            cx.notify();
                        }
                    }
                    if &key != this.tabs.selected() {
                        this.select_tab(key.clone(), cx);
                    }
                }))
                .when_some(
                    pid.filter(|_| {
                        self.pane_appearance.header_behavior
                            == pane_appearance::HeaderBehavior::Hover
                    }),
                    |body, pid| {
                        let game_bounds = self.game_pane_bounds.clone();
                        body.child(
                            canvas(
                                |bounds, _, _| bounds,
                                move |bounds, _, _, _| game_bounds.borrow_mut().push((pid, bounds)),
                            )
                            .absolute()
                            .inset_0(),
                        )
                    },
                );
            let geometry = if frame == rect {
                geometry
            } else {
                resolve_pane(
                    frame,
                    [w, h],
                    self.pane_appearance,
                    matches!(leaf, Tab::Game(_)),
                )
            };
            let [x, y] = geometry.padding;
            let header_height = geometry.header_height;
            let opacity = self.pane_appearance.content_alpha(focused);
            let surface = self.pane_appearance.surface_alpha(focused);
            let body = match leaf {
                Tab::Library(id) => body.px(px(x)).py(px(y)).child(
                    div().size_full().opacity(opacity).child(self.library(
                        *id,
                        geometry.bounds[2].max(1.),
                        cx,
                    )),
                ),
                Tab::Game(_) => {
                    let body = if pid.is_some() {
                        let padding_fill = self
                            .pane_program_color(pid)
                            .unwrap_or_else(|| pane_background(leaf));
                        body.rounded_b(game_radius)
                            .when(self.round_game_pane_top(), |body| {
                                body.rounded_t(game_radius)
                            })
                            .border_l(px(x))
                            .border_r(px(x))
                            .border_t(px(y))
                            .border_b(px(y))
                            .border_color(surface_color(padding_fill, surface))
                    } else {
                        body.rounded_b(px(
                            (super::theme::number("sidebar.borderRadius") - BORDER).max(0.)
                        ))
                        .px(px(x))
                        .py(px(y))
                    };
                    body.when(!transparent, |body| {
                        body.child(
                            div()
                                .size_full()
                                .when(pid.is_some(), |panel| {
                                    panel
                                        .rounded_b(game_radius)
                                        .when(self.round_game_pane_top(), |surface| {
                                            surface.rounded_t(game_radius)
                                        })
                                        .bg(surface_color(pane_background(leaf), surface))
                                })
                                .child(
                                    div()
                                        .size_full()
                                        .opacity(opacity)
                                        .child(self.session_body(leaf, Some(cx))),
                                ),
                        )
                    })
                }
            };
            let show_controls =
                focused || (!resizing && pid.is_some_and(|pid| self.hovered_game == Some(pid)));
            let header_space = header_space(rect, [top_left_header_space, top_right_header_space]);
            let mut float_header = None;
            if hover_headers {
                let (priority, header) = self.hover_pane_header(
                    leaf,
                    header::HoverHeaderGeometry {
                        frame,
                        workspace_width: w,
                        pane_height: frame.height * h,
                        toolbar_space: [top_left_header_space, top_right_header_space],
                        top_row: rect.y == 0.,
                    },
                    window,
                    cx,
                );
                if floating {
                    float_header = Some(header.opacity(opacity));
                } else {
                    headers.push((priority, header.opacity(opacity)));
                }
            }
            let header = || {
                self.pane_header(
                    leaf,
                    show_controls,
                    (frame.width * w - 2. * BORDER).max(0.),
                    header_space,
                    window,
                    cx,
                )
                .when(
                    super::theme::full_workspace_glass() && !transparent,
                    |header| header.bg(gpui::transparent_black()),
                )
            };
            let card = pane_frame(
                frame,
                transparent || pid.is_some(),
                split,
                focused,
                leaf,
                self.pane_appearance,
            )
            .when(
                !floating && self.pane_appearance.style == pane_appearance::Style::Compact,
                |pane| compact_pane_borders(pane, rect),
            )
            .when(floating, |pane| {
                pane.occlude()
                    .rounded(px(super::theme::number("sidebar.borderRadius")))
                    .shadow_lg()
                    .when(!transparent, |pane| {
                        pane.bg(pane_background(leaf).alpha(1.))
                    })
            })
            .when(!floating && extension > 0. && frame.y == 0., |pane| {
                pane.top(px(-extension))
                    .h(px(frame.height * h + extension))
                    .pt(px(extension))
            })
            .id(id)
            .group("workspace-pane")
            .when(header_height > 0., |pane| {
                pane.child(header().opacity(opacity))
            })
            .child(body);
            if floating {
                floats.push(card.opacity(1. - preview).into_any_element());
                if let Some(header) = float_header {
                    floats.push(header.opacity(opacity * (1. - preview)).into_any_element());
                }
            } else {
                area = area.child(card);
            }
        }
        let active_float =
            self.tabs.floating_rect(self.tabs.selected()).is_some() && !self.tabs.is_zoomed();
        if let Some(frame) = active_frame {
            let extension = if active_float { 0. } else { extension };
            let mode = if reduced_motion
                || resizing
                || progress.is_some()
                || self.floating_drag.is_some()
                || self.rebound.is_some()
            {
                HighlightAnimation::Off
            } else {
                self.pane_appearance.highlight_animation
            };
            let (active, fading) =
                self.pane_highlight
                    .layers(&layout.split, self.tabs.selected(), frame, mode, now);
            if self.pane_highlight.animating() {
                window.request_animation_frame();
            }
            if let Some(previous) = fading {
                outlines.push(pane_highlight::outline(
                    previous,
                    self.pane_appearance,
                    extension,
                    dim_highlight,
                ));
            }
            outlines.push(pane_highlight::outline(
                active,
                self.pane_appearance,
                extension,
                dim_highlight,
            ));
        }
        for (id, target) in targets.into_iter().enumerate() {
            let cursor = target.cursor;
            let handle = position(div(), target.rect)
                .id(("pane-gutter", id))
                .when(target.secondary.is_none(), |handle| {
                    self.accessible_pane_divider(handle, target.primary, cx)
                });
            if target.primary.limits().is_none()
                && target
                    .secondary
                    .is_none_or(|other| other.limits().is_none())
            {
                if target.secondary.is_none() {
                    area = area.child(handle);
                }
                continue;
            }
            area = area.child(
                handle
                    .occlude()
                    .cursor(cursor)
                    .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                    .on_mouse_move(move |event, _, cx| {
                        if event.pressed_button.is_none() && !cx.has_active_drag() {
                            macos::pane_resize_cursor(Some(cursor));
                        }
                    })
                    .on_hover(cx.listener(move |this, inside: &bool, _, _| {
                        if this.dragging_divider.is_none() {
                            macos::pane_resize_cursor(inside.then_some(cursor));
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            if event.click_count == 2 {
                                this.tabs.balance();
                            } else {
                                this.dragging_divider = Some(PaneDrag {
                                    target,
                                    start: event.position,
                                    snapped: [false; 2],
                                });
                                this.hovered_game = None;
                                macos::pane_resize_cursor(Some(cursor));
                            }
                            this.publish_launcher_focus();
                            cx.notify();
                            cx.stop_propagation();
                        }),
                    ),
            );
        }
        if split {
            area = area.child(self.resize_events(cx));
        }
        if hover_headers {
            headers.sort_by_key(|(priority, _)| *priority);
            area = area
                .children(headers.into_iter().map(|(_, header)| header))
                .child(self.hover_pane_header_events(cx));
        }
        area = if active_float {
            let alpha = 1. - self.float_preview(self.tabs.selected());
            area.children(floats)
                .children(outlines.into_iter().map(|outline| outline.opacity(alpha)))
        } else {
            area.children(outlines).children(floats)
        };
        if let Some(source) = &self.moving_pane {
            for (index, (leaf, rect, _)) in layout.panes().enumerate() {
                if self.tabs.floating_rect(leaf).is_some() {
                    area = area.child(position(div(), rect).occlude());
                } else if leaf != source {
                    area = area.child(self.pane_drop_target(index, leaf, rect, cx));
                }
            }
        }
        if resizing {
            area = area.child(div().absolute().inset_0().occlude());
        }
        let [edge, top] = frame_insets(self.pane_appearance);
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .p(px(edge))
            .pt(px(top))
            .when(extension > 0., |container| {
                container
                    .mt(px(-extension))
                    .pt(px(extension))
                    .overflow_hidden()
            })
            .border_l_1()
            .border_r_1()
            .border_b_1()
            .border_color(gpui::transparent_black())
            .child(area)
    }

    fn accessible_pane_divider(
        &self,
        handle: Stateful<Div>,
        divider: Divider,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        const STEP_PERCENT: f64 = 5.;
        let id = divider.id;
        let horizontal = divider.axis == Axis::Horizontal;
        let handle = handle
            .accessibility_id(format!("pane-divider/{id}"))
            .role(gpui::Role::Slider)
            .aria_label(if horizontal {
                "Resize columns"
            } else {
                "Resize rows"
            })
            .aria_orientation(if horizontal {
                accesskit::Orientation::Horizontal
            } else {
                accesskit::Orientation::Vertical
            });
        let Some((min, max)) = divider.limits() else {
            return disabled_control(handle);
        };
        let owner = cx.weak_entity();
        let increase = owner.clone();
        let decrease = owner.clone();
        let percent = f64::from(divider.ratio) * 100.;
        handle
            .aria_numeric_value(percent)
            .aria_min_numeric_value(f64::from(min) * 100.)
            .aria_max_numeric_value(f64::from(max) * 100.)
            .aria_numeric_value_step(STEP_PERCENT)
            .focusable()
            .tab_stop(true)
            .focus_visible(|handle| handle.bg(color("controls.focus")))
            .on_key_down(
                cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    let next = match (horizontal, event.keystroke.key.as_str()) {
                        (true, "left") | (false, "up") => percent - STEP_PERCENT,
                        (true, "right") | (false, "down") => percent + STEP_PERCENT,
                        _ => return,
                    };
                    this.set_accessible_pane_size(id, next, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }),
            )
            .on_a11y_action(AccessibleAction::Increment, move |_, _, cx| {
                let _ = increase.update(cx, |this, cx| {
                    this.set_accessible_pane_size(id, percent + STEP_PERCENT, cx);
                });
            })
            .on_a11y_action(AccessibleAction::Decrement, move |_, _, cx| {
                let _ = decrease.update(cx, |this, cx| {
                    this.set_accessible_pane_size(id, percent - STEP_PERCENT, cx);
                });
            })
            .on_a11y_action(AccessibleAction::SetValue, move |data, _, cx| {
                let next = match data {
                    Some(accesskit::ActionData::NumericValue(value)) => Some(*value),
                    Some(accesskit::ActionData::Value(value)) => value.parse().ok(),
                    _ => None,
                };
                if let Some(next) = next {
                    let _ =
                        owner.update(cx, |this, cx| this.set_accessible_pane_size(id, next, cx));
                }
            })
    }

    fn set_accessible_pane_size(&mut self, id: u64, percent: f64, cx: &mut Context<Self>) {
        if !percent.is_finite() || self.game_overlay_open() || self.dragging_divider.is_some() {
            return;
        }
        let [width, height] = self.content_size();
        let divider = self
            .workspace_layout([width, height])
            .split
            .dividers
            .into_iter()
            .find(|divider| divider.id == id);
        if let Some(divider) = divider
            && divider.apply_ratio(&mut self.tabs, (percent.clamp(0., 100.) / 100.) as f32)
        {
            self.publish_launcher_focus();
            cx.notify();
        }
    }

    fn resize_events(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let drag = self.dragging_divider;
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if let Some(drag) = drag {
                    window.set_window_cursor_style(drag.target.cursor);
                }
                let owner = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture
                        || (drag.is_none() && event.pressed_button.is_none())
                    {
                        return;
                    }
                    let _ = owner.update(cx, |this, cx| {
                        if this.dragging_divider.is_some() {
                            this.drag_pane_divider(event, cx);
                            cx.stop_propagation();
                        }
                    });
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = view.update(cx, |this, cx| {
                            if this.dragging_divider.is_some() {
                                this.end_pane_drag(cx);
                                cx.stop_propagation();
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn drag_pane_divider(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.end_pane_drag(cx);
            return;
        }
        let size = self.content_size();
        if let Some(drag) = &mut self.dragging_divider {
            macos::pane_resize_cursor(Some(drag.target.cursor));
            if drag.resize(&mut self.tabs, size, event) {
                self.publish_launcher_focus();
                cx.notify();
            }
        }
    }

    pub(super) fn cancel_pane_resize(&mut self) {
        self.dragging_divider = None;
        macos::pane_resize_cursor(None);
    }

    fn end_pane_drag(&mut self, cx: &mut Context<Self>) {
        if self.dragging_divider.is_some() {
            self.cancel_pane_resize();
            self.publish_launcher_focus();
            cx.notify();
        }
    }
}

pub(super) struct WorkspaceLayout<'a> {
    pub(super) split: PaneLayout<'a>,
    area: [f32; 2],
    appearance: pane_appearance::Preferences,
}

impl<'a> WorkspaceLayout<'a> {
    pub(super) fn new(
        split: PaneLayout<'a>,
        area: [f32; 2],
        appearance: pane_appearance::Preferences,
    ) -> Self {
        Self {
            split,
            area,
            appearance,
        }
    }

    fn targets(&self) -> Vec<ResizeTarget> {
        resize_targets(&self.split, self.area)
    }

    pub(super) fn panes(&self) -> impl Iterator<Item = (&'a Tab, PaneRect, ResolvedPane)> + '_ {
        self.split.panes.iter().map(|&(leaf, rect)| {
            (
                leaf,
                rect,
                resolve_pane(
                    rect,
                    self.area,
                    self.appearance,
                    matches!(leaf, Tab::Game(_)),
                ),
            )
        })
    }
}

pub(super) fn header_space(rect: PaneRect, [leading, trailing]: [f32; 2]) -> [f32; 2] {
    if rect.y != 0. {
        return [0.; 2];
    }
    [
        if rect.x == 0. { leading } else { 0. },
        if rect.x + rect.width >= 1. - f32::EPSILON {
            trailing
        } else {
            0.
        },
    ]
}

pub(super) struct ResolvedPane {
    pub(super) header_height: f32,
    pub(super) padding: [f32; 2],
    pub(super) bounds: [f32; 4],
}

fn resolve_pane(
    rect: PaneRect,
    [w, h]: [f32; 2],
    appearance: pane_appearance::Preferences,
    game: bool,
) -> ResolvedPane {
    let [edge, top_edge] = frame_insets(appearance);
    let left = (edge + rect.x * w + BORDER).round();
    let top = (top_edge + rect.y * h + BORDER + appearance.header_height()).round();
    let right = (edge + (rect.x + rect.width) * w - BORDER).round();
    let bottom = (top_edge + (rect.y + rect.height) * h - BORDER).round();
    let [x, y] = pane_appearance::fit_padding(
        [right - left, bottom - top],
        if game {
            appearance.game_padding()
        } else {
            appearance.content_padding()
        },
    );
    ResolvedPane {
        header_height: appearance.header_height(),
        padding: [x, y],
        bounds: [
            left + x,
            top + y,
            (right - left - 2. * x).max(0.),
            (bottom - top - 2. * y).max(0.),
        ],
    }
}

fn game_bounds(
    rect: PaneRect,
    [w, h]: [f32; 2],
    appearance: pane_appearance::Preferences,
) -> [f32; 4] {
    resolve_pane(rect, [w, h], appearance, true).bounds
}

pub(super) fn game_size(
    rect: PaneRect,
    area: [f32; 2],
    appearance: pane_appearance::Preferences,
) -> [f32; 2] {
    let [_, _, width, height] = game_bounds(rect, area, appearance);
    [width, height]
}

impl ResolvedPane {
    fn native_rect(&self, [full_w, full_h]: [f32; 2], left_sidebar: f32) -> [f32; 4] {
        let [x, y, width, height] = self.bounds;
        if width <= 0. || height <= 0. {
            return [0.; 4];
        }
        let axis = |origin: f32, extent: f32, total: f32| {
            if total <= 0. {
                return [0., 0.];
            }
            let start = origin.clamp(0., total);
            let end = (origin + extent).clamp(start, total);
            [start / total, (end - start) / total]
        };
        let [x, width] = axis(x + left_sidebar, width, full_w);
        let [y, height] = axis(y, height, full_h);
        [x, y, width, height]
    }
}

#[cfg(test)]
fn native_pane_rect(
    rect: PaneRect,
    area: [f32; 2],
    full: [f32; 2],
    appearance: pane_appearance::Preferences,
    left_sidebar: f32,
) -> [f32; 4] {
    resolve_pane(rect, area, appearance, true).native_rect(full, left_sidebar)
}

fn game_pane_background() -> Rgba {
    color("panes.background").alpha(1.)
}

fn pane_background(leaf: &Tab) -> Rgba {
    let fill = match leaf {
        Tab::Library(_) => preset_color("workspace.library", "sidebar.background").alpha(1.),
        Tab::Game(_) => game_pane_background(),
    };
    super::theme::workspace_panel_color(fill)
}

fn pane_border_color(leaf: &Tab, split: bool) -> Rgba {
    if split {
        color("panes.divider")
    } else if matches!(leaf, Tab::Library(_)) {
        preset_color("workspace.libraryBorder", "sidebar.border")
    } else {
        color("sidebar.border")
    }
}

#[derive(Clone, Copy)]
pub(super) enum SidebarEdge {
    Top,
    Bottom,
}

pub(super) fn sidebar_seam_color(
    edge: SidebarEdge,
    layout: &PaneLayout<'_>,
    focused: &Tab,
    sidebar_on_left: bool,
    appearance: pane_appearance::Preferences,
) -> Option<Rgba> {
    if appearance.style != pane_appearance::Style::Compact {
        return None;
    }
    let (leaf, _) = layout.panes.iter().find(|(_, rect)| {
        let touches_edge = match edge {
            SidebarEdge::Top => rect.y == 0.,
            SidebarEdge::Bottom => rect.y + rect.height >= 1. - f32::EPSILON,
        };
        touches_edge
            && if sidebar_on_left {
                rect.x == 0.
            } else {
                rect.x + rect.width >= 1. - f32::EPSILON
            }
    })?;
    Some(surface_color(
        pane_border_color(leaf, layout.panes.len() > 1),
        appearance.surface_alpha(*leaf == focused),
    ))
}

pub(super) fn surface_color(fill: Rgba, opacity: f32) -> Rgba {
    if opacity >= 1. {
        return fill;
    }
    let canvas = super::theme::launcher_color();
    fill.blend(canvas.alpha(1. - opacity))
        .alpha(canvas.a + (fill.a - canvas.a) * opacity)
}

pub(super) fn pane_frame(
    rect: PaneRect,
    transparent: bool,
    split: bool,
    focused: bool,
    leaf: &Tab,
    appearance: pane_appearance::Preferences,
) -> Div {
    let surface = appearance.surface_alpha(focused);
    position(instance_panel(), rect)
        .overflow_hidden()
        .when(
            appearance.style == pane_appearance::Style::Compact,
            |pane| pane.rounded_none(),
        )
        .bg(surface_color(pane_background(leaf), surface))
        .border_color(surface_color(pane_border_color(leaf, split), surface))
        .when(transparent, |pane| pane.bg(gpui::transparent_black()))
}

pub(super) fn compact_pane_borders(pane: Div, rect: PaneRect) -> Div {
    pane.when(rect.x > 0., |pane| {
        pane.border_l(px(0.)).pl(gpui::rems(BORDER / 16.))
    })
    .when(rect.y > 0., |pane| {
        pane.border_t(px(0.)).pt(gpui::rems(BORDER / 16.))
    })
}

fn position(pane: Div, rect: PaneRect) -> Div {
    pane.absolute()
        .left(relative(rect.x))
        .top(relative(rect.y))
        .w(relative(rect.width))
        .h(relative(rect.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_padding_tracks_fill_style_and_available_space() {
        use pane_appearance::{GameFill, Preferences, Style};
        let rect = PaneRect {
            x: 0.,
            y: 0.,
            width: 1.,
            height: 1.,
        };
        let preview_padding = |size, prefs, game| resolve_pane(rect, size, prefs, game).padding;
        let mut prefs = Preferences {
            padding: [12, 10],
            ..Default::default()
        };
        let size = [120., 100.];
        assert_eq!(preview_padding(size, prefs, true), [0., 0.]);
        assert_eq!(preview_padding(size, prefs, false), [12., 10.]);
        prefs.active_edges = true;
        assert_eq!(preview_padding(size, prefs, true), [1., 1.]);
        prefs.active_edges = false;
        prefs.game_fill = GameFill::Never;
        assert_eq!(preview_padding(size, prefs, true), [12., 10.]);
        assert_eq!(preview_padding([15., 45.], prefs, true), [6., 4.]);
        prefs.style = Style::Compact;
        assert_eq!(preview_padding(size, prefs, true), [0., 0.]);
    }

    #[test]
    fn snapshot_aligns_targets_content_and_clipped_games() {
        let mut tabs = Tabs::new();
        tabs.split(Direction::Right);
        tabs.split(Direction::Down);
        let layout =
            WorkspaceLayout::new(tabs.layout(801., 501.), [801., 501.], Default::default());
        let targets = layout.targets();
        assert_eq!(targets.iter().filter(|t| t.secondary.is_none()).count(), 2);
        let mut spaces = Vec::new();
        for (_, rect, pane) in layout.panes() {
            spaces.push(header_space(rect, [80., 50.]));
            let [x, y, w, h] = pane.native_rect([1024., 600.], 120.);
            assert_eq!(
                [
                    x * 1024. - 120.,
                    (y * 600.).round(),
                    w * 1024.,
                    (h * 600.).round()
                ],
                pane.bounds
            );
        }
        assert_eq!(spaces, [[80., 0.], [0., 50.], [0., 0.]]);
        let tiny = resolve_pane(
            layout.split.panes[0].1,
            [801., 20.],
            Default::default(),
            true,
        );
        assert_eq!(tiny.native_rect([801., 501.], 0.)[3], 0.);
    }

    #[test]
    fn padded_game_uses_the_same_content_box_as_library() {
        let prefs = pane_appearance::Preferences {
            padding: [9, 17],
            game_fill: GameFill::Never,
            ..Default::default()
        };
        let rect = PaneRect {
            x: 0.,
            y: 0.,
            width: 1.,
            height: 1.,
        };
        let game = resolve_pane(rect, [500., 400.], prefs, true);
        assert_eq!(game.padding, [9., 17.]);
        assert_eq!(game.bounds[2..], [480., 330.]);
        assert_eq!(
            game.bounds,
            resolve_pane(rect, [500., 400.], prefs, false).bounds
        );
    }

    #[test]
    fn game_geometry_respects_customization_and_split_boundaries() {
        use pane_appearance::{HeaderBehavior, Preferences, Style};
        for style in [Style::Compact, Style::Comfortable] {
            for header_behavior in [
                HeaderBehavior::Always,
                HeaderBehavior::Hover,
                HeaderBehavior::Never,
            ] {
                for game_fill in [GameFill::Always, GameFill::Never] {
                    for padding in [[0, 0], [6, 13], [64, 0], [0, 64], [64, 64]] {
                        let prefs = Preferences {
                            style,
                            header_behavior,
                            game_fill,
                            padding,
                            ..Preferences::default()
                        };
                        let mut tabs = Tabs::new();
                        tabs.set_compact(style == Style::Compact);
                        tabs.split(Direction::Right);
                        tabs.split(Direction::Down);
                        for area in [[241., 213.], [1201., 801.]] {
                            let [w, h] = area;
                            let [left, top] = frame_insets(prefs);
                            for (_, rect) in tabs.layout(w, h).panes {
                                let bounds = game_bounds(rect, area, prefs);
                                let [x, y, width, height] = bounds;
                                assert!(width >= 1. && height >= 1.);
                                assert!(x >= (left + rect.x * w).round());
                                assert!(y >= (top + rect.y * h).round() + prefs.header_height());
                                assert!(x + width <= (left + (rect.x + rect.width) * w).round());
                                assert!(y + height <= (top + (rect.y + rect.height) * h).round());
                                let dimmed = Preferences {
                                    content_opacity: pane_appearance::MIN_CONTENT_OPACITY,
                                    surface_opacity: 0,
                                    ..prefs
                                };
                                assert_eq!(bounds, game_bounds(rect, area, dimmed));
                                if style == Style::Compact || game_fill == GameFill::Always {
                                    assert_eq!(
                                        bounds,
                                        game_bounds(
                                            rect,
                                            area,
                                            Preferences {
                                                padding: [0, 0],
                                                ..prefs
                                            }
                                        )
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn compact_splits_touch_and_keep_a_resize_target() {
        let mut tabs = Tabs::new();
        tabs.split(Direction::Right);
        let size = [800., 600.];
        assert!(tabs.layout(size[0], size[1]).dividers[0].rect.width > 0.);

        tabs.set_compact(true);
        let layout = tabs.layout(size[0], size[1]);
        let [(_, left), (_, right)] = layout.panes[..] else {
            panic!("expected two panes");
        };
        assert_eq!(left.x + left.width, right.x);
        assert_eq!(layout.dividers[0].rect.width, 0.);
        assert!(resize_targets(&layout, size)[0].rect.width * size[0] >= 9.);
    }

    #[test]
    fn compact_hover_and_hidden_headers_leave_the_same_game_bounds() {
        let comfortable = pane_appearance::Preferences::default();
        let hover = pane_appearance::Preferences {
            style: pane_appearance::Style::Compact,
            header_behavior: pane_appearance::HeaderBehavior::Hover,
            ..comfortable
        };
        let hidden = pane_appearance::Preferences {
            header_behavior: pane_appearance::HeaderBehavior::Never,
            ..hover
        };
        let size = [600., 500.];
        let rect = PaneRect {
            x: 0.,
            y: 0.,
            width: 1.,
            height: 1.,
        };
        assert_ne!(layout_size(size, comfortable), size);
        assert_eq!(layout_size(size, hover), size);
        assert_eq!(game_bounds(rect, size, hover), [1., 1., 598., 498.]);
        assert_eq!(game_bounds(rect, size, hidden), [1., 1., 598., 498.]);
    }

    #[test]
    fn left_instance_sidebar_offsets_native_games_without_resizing_them() {
        let rect = PaneRect {
            x: 0.5,
            y: 0.,
            width: 0.5,
            height: 1.,
        };
        let full_size = [800., 600.];
        let content = layout_size([600., 600.], pane_appearance::Preferences::default());
        let appearance = pane_appearance::Preferences {
            padding: [8, 12],
            ..Default::default()
        };
        let right = native_pane_rect(rect, content, full_size, appearance, 0.);
        let left = native_pane_rect(rect, content, full_size, appearance, 200.);
        assert!((left[0] - right[0] - 0.25).abs() < f32::EPSILON);
        assert_eq!(left[1..], right[1..]);
    }

    #[test]
    fn native_placement_clips_to_host_without_sliding_over_neighbors() {
        let rect = PaneRect {
            x: 0.,
            y: 0.,
            width: 1.,
            height: 1.,
        };
        let prefs = pane_appearance::Preferences {
            style: pane_appearance::Style::Compact,
            header_behavior: pane_appearance::HeaderBehavior::Never,
            ..Default::default()
        };
        let short = PaneRect {
            height: 0.05,
            ..rect
        };
        assert_eq!(
            native_pane_rect(short, [300., 300.], [300., 300.], Default::default(), 0.),
            [0.; 4]
        );
        assert_eq!(
            native_pane_rect(rect, [300., 300.], [100., 100.], prefs, 49.),
            [0.5, 0.01, 0.5, 0.99]
        );
        assert_eq!(
            native_pane_rect(rect, [300., 300.], [0., 0.], prefs, 0.),
            [0.; 4]
        );
    }

    #[test]
    fn pointer_and_accessibility_respect_the_same_divider_limits() {
        for compact in [false, true] {
            let mut tabs = Tabs::new();
            tabs.set_compact(compact);
            tabs.split(Direction::Right);
            let disabled = tabs.layout(140., 400.).dividers[0];
            assert!(!disabled.apply_ratio(&mut tabs, 0.7));
            assert!(!tabs.resize_focused(Direction::Left, 140., 400.));
            let divider = tabs.layout(400., 400.).dividers[0];
            assert_eq!(divider.ratio, 0.5);
            assert!(!divider.apply_ratio(&mut tabs, f32::NAN));
            assert!(divider.apply_ratio(&mut tabs, 2.));
            let (_, max) = divider.limits().unwrap();
            assert_eq!(tabs.layout(1000., 400.).dividers[0].ratio, max);
            let layout = tabs.layout(400., 400.);
            let target = resize_targets(&layout, [400., 400.])[0];
            assert_eq!(target.primary.id, divider.id);
            assert!(target.rect.x <= layout.dividers[0].rect.x);
        }
    }

    #[test]
    fn toolbar_geometry_reserves_fullscreen_inset_in_addition_to_the_chosen_edge() {
        let viewport = gpui::size(px(800.), px(600.));
        assert_eq!(
            Workspace::pane_area(
                viewport,
                [164., super::super::view::SIDE_PANE_TOP_OFFSET, 0., 0.],
                24.
            ),
            [634., 569.]
        );
        assert_eq!(
            Workspace::pane_area(viewport, [0., 6., 0., 40.], 24.),
            [798., 529.]
        );
    }
}

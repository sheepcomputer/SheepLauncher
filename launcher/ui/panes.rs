mod float_resize;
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
    CloseMember, CloseTarget, Session, Tab, Workspace,
    pane_appearance::{self, HighlightAnimation},
    pane_highlight,
    tabs::{Axis, Direction, Divider, PaneLayout, PaneRect, Tabs},
    theme::{color, preset_color},
    view::{INSTANCE_PANEL_INSET, INSTANCE_PANEL_TOP_INSET, disabled_control, instance_panel},
};
use crate::{
    keybindings::{PaneAction, PaneDirection},
    launch::RunningGame,
    platform,
};

const BORDER: f32 = 1.;

#[derive(Clone, Copy)]
struct ResizeTarget {
    rect: PaneRect,
    cursor: CursorStyle,
    primary: Divider,
    secondary: Option<Divider>,
}

pub(super) struct PaneDrag {
    start: gpui::Point<gpui::Pixels>,
    cursor: CursorStyle,
    kind: ResizeKind,
}

enum ResizeKind {
    Split {
        target: ResizeTarget,
        snapped: [bool; 2],
    },
    Float {
        pane: Tab,
        original: PaneRect,
        grip: float_resize::Grip,
    },
}

impl PaneDrag {
    fn resize(&mut self, tabs: &mut Tabs, [w, h]: [f32; 2], event: &MouseMoveEvent) -> bool {
        let delta = event.position - self.start;
        let (target, snapped) = match &mut self.kind {
            ResizeKind::Float {
                pane,
                original,
                grip,
            } => {
                if tabs.is_zoomed() || tabs.selected() != pane || tabs.floating_rect(pane).is_none()
                {
                    return false;
                }
                let rect = grip.resize(*original, [w, h], [delta.x.into(), delta.y.into()]);
                return tabs.set_floating_rect(pane, Some(rect));
            }
            ResizeKind::Split { target, snapped } => (target, snapped),
        };
        let mut resized = false;
        for (i, divider) in [Some(target.primary), target.secondary]
            .into_iter()
            .flatten()
            .enumerate()
        {
            let rect = divider.rect;
            let ratio = divider.ratio_at(
                rect.x + rect.width / 2. + f32::from(delta.x) / w,
                rect.y + rect.height / 2. + f32::from(delta.y) / h,
            );
            snapped[i] = !event.modifiers.alt && divider.snap_ratio(ratio, [w, h], snapped[i]);
            let ratio = if snapped[i] {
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
        // Keep a ten-pixel drag target centered on the visible gap, even in Compact.
        #[cfg(windows)]
        let reach = |gap: f32| (5. - gap / 2.).max(BORDER);
        #[cfg(not(windows))]
        let reach = |gap: f32| if gap == 0. { 5. } else { BORDER };
        match self.axis {
            Axis::Horizontal => {
                let reach = reach(zone.width * width);
                zone.x -= reach / width;
                zone.width += 2. * reach / width;
            }
            Axis::Vertical => {
                let reach = reach(zone.height * height);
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
            #[cfg(not(windows))]
            platform::set_overview_pane_insets(insets);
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
        self.floating_drag.is_some() || self.pane_resize.is_some() || self.requires_game_underlay()
    }

    pub(super) fn requires_game_underlay(&self) -> bool {
        self.moving_pane.is_some()
            || self.toolbar_menu.is_some()
            || self.sidebar_menu.is_some()
            || self.customizing_sidebar
            || self.modal_blocks_toolbar()
            || matches!(
                self.pane_resize.as_ref().map(|drag| &drag.kind),
                Some(ResizeKind::Split { .. })
            )
    }

    pub(super) fn toolbar_menu_blocked(&self) -> bool {
        self.pane_resize.is_some() || self.modal_blocks_toolbar()
    }

    fn modal_blocks_toolbar(&self) -> bool {
        self.onboarding.is_some()
            || self.palette.is_some()
            || self.tab_overlay_open()
            || self.close_pending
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
            .filter_map(|(pane, rect, geometry)| {
                let preview = self.float_preview(pane);
                if preview >= 1. {
                    return None;
                }
                let pid = self.pane_session(pane)?.game.as_ref()?.id();
                let geometry = if preview > 0. {
                    resolve_pane(
                        self.preview_frame(rect, preview),
                        self.content_size(),
                        self.pane_appearance,
                        true,
                    )
                } else {
                    geometry
                };
                let placement = geometry.native_rect(self.pane_size, left_sidebar);
                (placement[2] > 0. && placement[3] > 0.).then_some((pid, placement))
            })
            .collect()
    }

    pub(super) fn game_occlusions(
        &self,
        games: &[(u32, [f32; 4])],
    ) -> Vec<platform::PaneOcclusion> {
        let mut cutouts = Vec::new();
        if games.is_empty() || self.game_only.is_some() {
            return cutouts;
        }
        if let Some([left, top, right, bottom]) = self.toolbar_overlay {
            for &(pid, [x, y, width, height]) in games {
                let x0 = x.max(left);
                let y0 = y.max(top);
                let x1 = (x + width).min(right);
                let y1 = (y + height).min(bottom);
                if x1 > x0 && y1 > y0 {
                    cutouts.push(platform::PaneOcclusion {
                        pid,
                        bounds: [x0, y0, x1 - x0, y1 - y0],
                        pointer_only: false,
                    });
                }
            }
        }
        if self.tabs.is_zoomed() {
            return cutouts;
        }
        let [w, h] = self.content_size();
        let [edge, top_edge] = frame_insets(self.pane_appearance);
        let sidebar = if self.instance_sidebar_on_left() {
            self.sidebar_width()
        } else {
            0.
        };
        let layout = self.tabs.layout(w, h);
        let mut higher_panes: Vec<[f32; 4]> = Vec::new();
        for &(pane, rect) in layout.panes.iter().rev() {
            let preview = self.float_preview(pane);
            if preview >= 1. {
                continue;
            }
            let rect = self.preview_frame(rect, preview);
            if let Some(pid) = self
                .pane_session(pane)
                .and_then(|session| session.game.as_ref())
                .map(RunningGame::id)
                && let Some(&(_, game)) = games.iter().find(|entry| entry.0 == pid)
            {
                let [left, top, width, height] = game;
                if self.tabs.floating_rect(pane).is_some() {
                    let [pw, ph] = self.pane_size;
                    for grip in float_resize::GRIPS {
                        let zone = grip.zone(rect, [w, h]);
                        let x = ((sidebar + edge + zone.x * w) / pw).max(left);
                        let y = ((top_edge + zone.y * h) / ph).max(top);
                        let right =
                            ((sidebar + edge + (zone.x + zone.width) * w) / pw).min(left + width);
                        let bottom =
                            ((top_edge + (zone.y + zone.height) * h) / ph).min(top + height);
                        if right > x && bottom > y {
                            cutouts.push(platform::PaneOcclusion {
                                pid,
                                bounds: [x, y, right - x, bottom - y],
                                pointer_only: true,
                            });
                        }
                    }
                }
                for &[x, y, w, h] in &higher_panes {
                    let x0 = left.max(x);
                    let y0 = top.max(y);
                    let x1 = (left + width).min(x + w);
                    let y1 = (top + height).min(y + h);
                    if x1 > x0 && y1 > y0 {
                        cutouts.push(platform::PaneOcclusion {
                            pid,
                            bounds: [x0, y0, x1 - x0, y1 - y0],
                            pointer_only: false,
                        });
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
            #[cfg(not(windows))]
            self.publish_launcher_focus();
            #[cfg(windows)]
            self.scroll_to_selected_tab();
            cx.notify();
        }
    }

    pub(super) fn pane_action(
        &mut self,
        action: PaneAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(action, PaneAction::Close | PaneAction::CloseOthers) {
            let selected = self.tabs.selected().clone();
            let Some(tab_id) = self.tabs.tab_id(&selected) else {
                return;
            };
            let target = if action == PaneAction::Close {
                CloseTarget::Pane { tab_id, selected }
            } else {
                CloseTarget::Others { tab_id, selected }
            };
            self.request_close(target, window, cx);
            return;
        }
        self.apply_pane_action(action, &[], window, cx);
    }

    pub(super) fn apply_pane_action(
        &mut self,
        action: PaneAction,
        closing: &[CloseMember],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
            PaneAction::Close | PaneAction::CloseOthers => {
                for member in closing {
                    self.tabs.remove(&member.pane);
                }
                !closing.is_empty()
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

    #[cfg(windows)]
    pub(super) fn pane_program_color(&self, _: Option<u32>) -> Option<Rgba> {
        None
    }

    #[cfg(not(windows))]
    pub(super) fn pane_program_color(&self, pid: Option<u32>) -> Option<Rgba> {
        if self.pane_appearance.game_fill == pane_appearance::GameFill::Always {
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
        self.console_panes
            .retain(|path, _| self.tabs.tab_id(&Tab::Console(path.clone())).is_some());
        let [w, h] = self.content_size();
        let layout = WorkspaceLayout::new(self.tabs.layout(w, h), [w, h], self.pane_appearance);
        let split = layout.split.panes.len() > 1;
        let reduced_motion = platform::reduce_motion();
        let animate_background = (!self.pause_animated_backgrounds || window.is_window_active())
            && self.pane_motion.enabled(reduced_motion)
            && layout
                .split
                .panes
                .iter()
                .any(|(pane, _)| matches!(pane, Tab::Library(_)));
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
        let resizing = self.pane_resize.is_some();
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
        let mut studio_visible = false;
        for (leaf, rect, geometry) in layout.panes() {
            let floating = self.tabs.floating_rect(leaf).is_some() && !self.tabs.is_zoomed();
            let preview = self.float_preview(leaf);
            if preview >= 1. {
                continue;
            }
            let frame = self.preview_frame(
                progress.map_or(rect, |t| self.pane_motion.rect(leaf, rect, t)),
                preview,
            );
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
                Tab::Console(path) => {
                    ElementId::from((ElementId::Path(path.as_path().into()), "console-pane"))
                }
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
                        #[cfg(not(windows))]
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
                Tab::Console(path) => body.px(px(x)).py(px(y)).child(
                    self.console_pane_view(path, geometry.bounds[2], cx)
                        .opacity(opacity),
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
                                        .child(self.session_body(leaf, Some(cx)))
                                        .map(|panel| {
                                            #[cfg(windows)]
                                            let panel = panel.when_some(
                                                pid.filter(|_| self.requires_game_underlay())
                                                    .and_then(|pid| self.games.cached_preview(pid)),
                                                |panel, image| {
                                                    panel.child(
                                                        gpui::img(image)
                                                            .absolute()
                                                            .inset_0()
                                                            .size_full()
                                                            .object_fit(gpui::ObjectFit::Contain),
                                                    )
                                                },
                                            );
                                            panel
                                        }),
                                ),
                        )
                    })
                }
            };
            let show_controls =
                focused || (!resizing && pid.is_some_and(|pid| self.hovered_game == Some(pid)));
            let header_space = header_space(rect, [top_left_header_space, top_right_header_space]);
            let drag_window = !floating && rect.y == 0. && !window.is_fullscreen();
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
                    header::PaneHeaderGeometry {
                        width: (frame.width * w - 2. * BORDER).max(0.),
                        toolbar_space: header_space,
                        drag_window,
                    },
                    window,
                    cx,
                )
                .when(
                    super::theme::full_workspace_glass() && !transparent,
                    |header| header.bg(gpui::transparent_black()),
                )
            };
            let studio = self
                .background_editor
                .as_ref()
                .filter(|(id, _)| leaf == &Tab::Library(*id))
                .map(|(_, editor)| editor.clone());
            studio_visible |= studio.is_some();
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
            .when(matches!(leaf, Tab::Library(_)), |pane| {
                let compact =
                    self.pane_appearance.style == pane_appearance::Style::Compact && !floating;
                let radius = if compact {
                    0.
                } else {
                    (super::theme::number("sidebar.borderRadius") - BORDER).max(0.)
                };
                let inset = gpui::rems(BORDER / 16.);
                let background = self
                    .background
                    .layer(gpui::rems(radius / 16.).into())
                    .map(|layer| layer.top(inset).bottom(inset).left(inset).right(inset));
                pane.children(background)
            })
            .when(header_height > 0., |pane| {
                pane.child(header().opacity(opacity))
            })
            .child(body)
            .when_some(studio, |pane, editor| {
                let inset = ((geometry.bounds[3] - 90.) / 2.).clamp(0., 14.);
                pane.child(
                    div()
                        .absolute()
                        .bottom(px(inset))
                        .right(px(14.))
                        .w(px((geometry.bounds[2] - 28.).clamp(1., 368.)))
                        .h(px((geometry.bounds[3] - 2. * inset).clamp(1., 590.)))
                        .child(editor),
                )
            });
            if floating {
                floats.push(card.opacity(1. - preview).into_any_element());
                if let Some(header) = float_header {
                    floats.push(header.opacity(opacity * (1. - preview)).into_any_element());
                }
                if progress.is_none() && !self.game_overlay_open() && self.rebound.is_none() {
                    self.float_resize_handles(leaf, frame, [w, h], &mut floats, cx);
                }
            } else {
                area = area.child(card);
            }
        }
        self.play_background(animate_background, studio_visible, cx);
        if let Some((_, editor)) = &self.background_editor
            && !studio_visible
        {
            editor.read(cx).hide_preview();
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
                            platform::pane_resize_cursor(Some(cursor));
                        }
                    })
                    .on_hover(cx.listener(move |this, inside: &bool, _, _| {
                        if this.pane_resize.is_none() {
                            platform::pane_resize_cursor(inside.then_some(cursor));
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            if event.click_count == 2 {
                                this.tabs.balance();
                            } else {
                                this.pane_resize = Some(PaneDrag {
                                    cursor,
                                    start: event.position,
                                    kind: ResizeKind::Split {
                                        target,
                                        snapped: [false; 2],
                                    },
                                });
                                this.hovered_game = None;
                                platform::pane_resize_cursor(Some(cursor));
                            }
                            this.publish_launcher_focus();
                            cx.notify();
                            cx.stop_propagation();
                        }),
                    ),
            );
        }
        if split || !floats.is_empty() || resizing {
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
        if !percent.is_finite() || self.game_overlay_open() || self.pane_resize.is_some() {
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
        let cursor = self.pane_resize.as_ref().map(|drag| drag.cursor);
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if let Some(cursor) = cursor {
                    window.set_window_cursor_style(cursor);
                }
                let owner = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture
                        || (cursor.is_none() && event.pressed_button.is_none())
                    {
                        return;
                    }
                    let _ = owner.update(cx, |this, cx| {
                        if this.pane_resize.is_some() {
                            this.drag_pane_resize(event, cx);
                            cx.stop_propagation();
                        }
                    });
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = view.update(cx, |this, cx| {
                            if this.pane_resize.is_some() {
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

    fn drag_pane_resize(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.end_pane_drag(cx);
            return;
        }
        let size = self.content_size();
        if let Some(drag) = &mut self.pane_resize {
            platform::pane_resize_cursor(Some(drag.cursor));
            if drag.resize(&mut self.tabs, size, event) {
                self.placement_pending = true;
                cx.notify();
            }
        }
    }

    pub(super) fn cancel_pane_resize(&mut self) {
        self.pane_resize = None;
        platform::pane_resize_cursor(None);
    }

    fn end_pane_drag(&mut self, cx: &mut Context<Self>) {
        if self.pane_resize.is_some() {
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

fn game_pane_background() -> Rgba {
    color("panes.background").alpha(1.)
}

fn pane_background(leaf: &Tab) -> Rgba {
    let fill = match leaf {
        Tab::Library(_) => preset_color("workspace.library", "sidebar.background").alpha(1.),
        Tab::Game(_) => game_pane_background(),
        Tab::Console(_) => color("controls.logBackground"),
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
    position(pane_surface(leaf, split, focused, appearance), rect)
        .when(transparent, |pane| pane.bg(gpui::transparent_black()))
}

pub(super) fn pane_surface(
    leaf: &Tab,
    split: bool,
    focused: bool,
    appearance: pane_appearance::Preferences,
) -> Div {
    let surface = appearance.surface_alpha(focused);
    instance_panel()
        .overflow_hidden()
        .when(
            appearance.style == pane_appearance::Style::Compact,
            |pane| pane.rounded_none(),
        )
        .bg(surface_color(pane_background(leaf), surface))
        .border_color(surface_color(pane_border_color(leaf, split), surface))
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

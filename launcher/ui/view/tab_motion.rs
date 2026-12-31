mod pull;

use super::*;
use crate::workspace::TabStripDrag;
use gpui::{Bounds, BoxShadow, ContentMask, fill, linear_color_stop, linear_gradient, size};

pub(super) const PILL_HEIGHT: f32 = 32.;

pub(super) fn overflow_edges(strip: &ScrollHandle) -> impl IntoElement {
    let strip = strip.clone();
    let background = theme::launcher_color();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let hidden_left = -strip.offset().x;
            let hidden_right = strip.max_offset().x - hidden_left;
            let blur = px(16.);
            let margin = blur * 3.;
            let width = (blur * 2.).min(bounds.size.width / 2.);
            if width <= px(0.) {
                return;
            }
            for (left, hidden) in [(true, hidden_left), (false, hidden_right)] {
                if hidden <= px(0.5) {
                    continue;
                }
                let tint = background.opacity((hidden / width).min(1.));
                let x = if left { bounds.left() } else { bounds.right() };
                let shadow = BoxShadow::new(px(0.), px(0.), tint.into()).blur_radius(blur);
                let edge = Bounds::new(
                    point(if left { x - margin } else { x }, bounds.top() - margin),
                    size(margin, bounds.size.height + margin * 2.),
                );
                let seam = Bounds::new(
                    point(if left { x } else { x - width }, bounds.top()),
                    size(width, bounds.size.height),
                );
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.paint_drop_shadows(edge, Default::default(), &[shadow]);
                    window.paint_quad(fill(
                        seam,
                        linear_gradient(
                            if left { 90. } else { 270. },
                            linear_color_stop(tint, 0.),
                            linear_color_stop(tint.opacity(0.), 1.),
                        ),
                    ));
                });
            }
        },
    )
    .absolute()
    .inset_0()
}

pub(super) const GHOST_FADE_DURATION: std::time::Duration = super::reveal::REVEAL_DURATION;

pub(super) fn ease_ghost_fade(progress: f32) -> f32 {
    progress * progress * (3. - 2. * progress)
}

fn ghost_fade_progress(started: std::time::Instant) -> f32 {
    ease_ghost_fade((started.elapsed().as_secs_f32() / GHOST_FADE_DURATION.as_secs_f32()).min(1.))
}

pub(super) struct TabPull {
    pub origin: Point<Pixels>,
    pub outside: bool,
    over_pane: bool,
}

pub(super) fn tab_pull(
    strip: &ScrollHandle,
    pointer: Point<Pixels>,
    grab: Point<Pixels>,
    width: Pixels,
    vertical: bool,
    detached: bool,
    window: &Window,
) -> TabPull {
    let bounds = strip.bounds();
    let grabbed = pointer - grab;
    let (origin, fully_outside) = if vertical {
        let origin = grabbed;
        let clearance = (bounds.left() - origin.x - width)
            .max(origin.x - bounds.right())
            .max(bounds.top() - origin.y - px(PILL_HEIGHT))
            .max(origin.y - bounds.bottom());
        (
            origin,
            clearance >= px(0.) || (detached && clearance > px(-4.)),
        )
    } else {
        pull::pull(
            bounds,
            strip.offset().x,
            pointer,
            grab,
            width,
            window.viewport_size().width,
            pull::StripState {
                scrollable: strip.max_offset().x > px(0.),
                detached,
            },
        )
    };
    let outside = fully_outside || halfway_outside(bounds, grabbed, width, vertical, detached);
    TabPull {
        origin: window.pixel_snap_point(origin),
        outside,
        over_pane: outside || {
            if vertical {
                grabbed.x < bounds.left() || grabbed.x + width > bounds.right()
            } else {
                grabbed.y < bounds.top() || grabbed.y + px(PILL_HEIGHT) > bounds.bottom()
            }
        },
    }
}

fn halfway_outside(
    bounds: gpui::Bounds<Pixels>,
    grabbed: Point<Pixels>,
    width: Pixels,
    vertical: bool,
    detached: bool,
) -> bool {
    let margin = if detached { px(4.) } else { px(0.) };
    let (center, start, end) = if vertical {
        (grabbed.x + width * 0.5, bounds.left(), bounds.right())
    } else {
        (
            grabbed.y + px(PILL_HEIGHT * 0.5),
            bounds.top(),
            bounds.bottom(),
        )
    };
    center <= start + margin || center >= end - margin
}

impl Workspace {
    pub(in crate::workspace) fn tab_overlay_open(&self) -> bool {
        self.tab_drag
            .map_or_else(|| self.tab_preview.is_some(), |drag| drag.over_pane)
    }

    fn games_behind_overlay(&self) -> bool {
        #[cfg(windows)]
        return false;
        #[cfg(not(windows))]
        self.selection
            .as_ref()
            .is_ok_and(|selection| selection.behind_overlay())
    }

    pub(super) fn prepare_tab_overlay(&self, window: &mut Window, cx: &Context<Self>) {
        if self.games_behind_overlay() {
            return;
        }
        let Some((_, preview)) = &self.tab_preview else {
            return;
        };
        let id = preview.entity_id();
        cx.on_next_frame(window, move |this, _, _| {
            if this.tab_overlay_open()
                && this
                    .tab_preview
                    .as_ref()
                    .is_some_and(|(_, view)| view.entity_id() == id)
                && !this.games_behind_overlay()
                && !this.presented_backdrops.is_empty()
            {
                this.publish_game_layout(false);
            }
        });
    }

    pub(super) fn begin_tab_drag(
        &mut self,
        id: u64,
        grab: Point<Pixels>,
        width: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        cx.set_reduce_motion(platform::reduce_motion());
        self.tab_landing = None;
        let pull = tab_pull(
            &self.tab_scroll_handle,
            window.mouse_position(),
            grab,
            width,
            self.vertical_tab_bar(),
            false,
            window,
        );
        self.tab_drag = Some(TabStripDrag {
            outside: pull.outside,
            ghost_since: pull.outside.then(std::time::Instant::now),
            over_pane: self.games_behind_overlay(),
            width,
            source: id,
            target: id,
            grab,
        });
        if let Some(tab) = self.tabs.tab_by_id(id)
            && tab != self.tabs.selected()
        {
            self.select_tab(tab.clone(), cx);
        }
        if let Some(drag) = &mut self.tab_drag {
            drag.over_pane |= pull.over_pane;
        }
        cx.notify();
    }

    pub(super) fn end_tab_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.tab_drag.take() {
            let destination = self
                .tabs
                .entry_index(drag.source)
                .and_then(|index| self.tab_scroll_handle.bounds_for_item(index))
                .map(|slot| slot.origin + self.tab_scroll_handle.offset());
            if let Some((_, preview)) = &self.tab_preview
                && let Some(destination) = destination
                && preview.update(cx, |pill, cx| {
                    pill.retract(
                        destination,
                        drag.ghost_since.map_or(0., ghost_fade_progress),
                        cx,
                    )
                })
            {
                self.tab_landing = None;
            } else {
                self.tab_preview = None;
            }
            if self.tab_preview.is_none()
                && self.games_behind_overlay()
                && !self.game_overlay_open()
            {
                self.publish_game_layout(false);
            }
            cx.notify();
        }
    }

    pub(super) fn finish_tab_preview(&mut self, id: gpui::EntityId, cx: &mut Context<Self>) {
        if self.tab_drag.is_none()
            && self
                .tab_preview
                .as_ref()
                .is_some_and(|(_, view)| view.entity_id() == id)
        {
            self.tab_preview = None;
            if self.games_behind_overlay() && !self.game_overlay_open() {
                self.publish_game_layout(false);
            }
            cx.notify();
        }
    }

    fn tab_axis(&self, point: Point<Pixels>) -> Pixels {
        if self.vertical_tab_bar() {
            point.y
        } else {
            point.x
        }
    }

    pub(super) fn tab_pitch(&self) -> Pixels {
        let strip = &self.tab_scroll_handle;
        strip
            .bounds_for_item(0)
            .zip(strip.bounds_for_item(1))
            .map_or_else(
                || {
                    px(if self.vertical_tab_bar() {
                        PILL_HEIGHT
                    } else {
                        TAB_WIDTH
                    } + 4.)
                },
                |(first, second)| self.tab_axis(second.origin - first.origin),
            )
    }

    pub(super) fn tab_visual_index(&self, index: usize) -> usize {
        let Some(drag) = self.tab_drag else {
            return index;
        };
        let (Some(source), Some(target)) = (
            self.tabs.entry_index(drag.source),
            self.tabs.entry_index(drag.target),
        ) else {
            return index;
        };
        if index == source {
            target
        } else if source < index && index <= target {
            index - 1
        } else if target <= index && index < source {
            index + 1
        } else {
            index
        }
    }

    fn tab_target(
        &self,
        drag: TabStripDrag,
        position: Point<Pixels>,
        pull: &TabPull,
    ) -> Option<u64> {
        let strip = &self.tab_scroll_handle;
        if pull.outside {
            return None;
        }
        let bounds = strip.bounds();
        if self.tab_axis(position) > self.tab_axis(bounds.bottom_right()) {
            return Some(drag.source);
        }
        let length = if self.vertical_tab_bar() {
            px(PILL_HEIGHT)
        } else {
            drag.width
        };
        let center = self.tab_axis(pull.origin - strip.offset()) + length * 0.5;
        let index = ((center - self.tab_axis(strip.bounds_for_item(0)?.center()))
            / self.tab_pitch())
        .round()
        .max(0.) as usize;
        let entry = self
            .tabs
            .iter()
            .nth(index)
            .or_else(|| self.tabs.iter().last())?;
        self.tabs.tab_id(entry)
    }

    pub(in crate::workspace) fn scroll_dragged_tab(
        &self,
        position: Point<Pixels>,
        window: &mut Window,
    ) {
        let strip = &self.tab_scroll_handle;
        let bounds = strip.bounds();
        if bounds.contains(&position) {
            let pointer = self.tab_axis(position);
            let step = if pointer < self.tab_axis(bounds.origin) + px(20.) {
                px(16.)
            } else if pointer > self.tab_axis(bounds.bottom_right()) - px(20.) {
                px(-16.)
            } else {
                px(0.)
            };
            let mut offset = strip.offset();
            let current = self.tab_axis(offset);
            let next = (current + step).clamp(-self.tab_axis(strip.max_offset()), px(0.));
            if next != current {
                if self.vertical_tab_bar() {
                    offset.y = next;
                } else {
                    offset.x = next;
                }
                strip.set_offset(offset);
                window.refresh();
            }
        }
    }

    pub(in crate::workspace) fn float_tab_position(&self, position: Point<Pixels>) -> usize {
        let strip = &self.tab_scroll_handle;
        let count = self.tabs.iter().count();
        let Some(first) = strip.bounds_for_item(0) else {
            return count;
        };
        let length = if self.vertical_tab_bar() {
            first.size.height
        } else {
            first.size.width
        };
        let pitch = strip
            .bounds_for_item(1)
            .map(|next| self.tab_axis(next.origin - first.origin))
            .unwrap_or(length + px(4.))
            .max(px(1.));
        let begin = self.tab_axis(first.origin + strip.offset());
        let pointer = self.tab_axis(position) - begin - length * 0.5;
        ((pointer / pitch).round() as usize).min(count)
    }

    pub(super) fn track_tab_drag(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.tab_drag else { return };
        self.scroll_dragged_tab(position, window);
        let strip = &self.tab_scroll_handle;
        let pull = tab_pull(
            strip,
            position,
            drag.grab,
            drag.width,
            self.vertical_tab_bar(),
            drag.outside,
            window,
        );
        let target = self
            .tab_target(drag, position, &pull)
            .unwrap_or(drag.source);
        let over_pane = drag.over_pane || pull.over_pane;
        if target != drag.target || pull.outside != drag.outside || over_pane != drag.over_pane {
            self.tab_drag = Some(TabStripDrag {
                target,
                outside: pull.outside,
                ghost_since: pull
                    .outside
                    .then(|| drag.ghost_since.unwrap_or_else(std::time::Instant::now)),
                over_pane,
                ..drag
            });
            cx.notify();
        }
    }

    pub(super) fn drop_tab(&mut self, id: u64, window: &Window, cx: &mut Context<Self>) {
        let position = window.mouse_position();
        let Some(drag) = self.tab_drag.filter(|drag| drag.source == id) else {
            return;
        };
        let strip = &self.tab_scroll_handle;
        let pull = tab_pull(
            strip,
            position,
            drag.grab,
            drag.width,
            self.vertical_tab_bar(),
            drag.outside,
            window,
        );
        if let Some(target) = self.tab_target(drag, position, &pull) {
            if let Some(slot) = self
                .tabs
                .entry_index(target)
                .and_then(|index| strip.bounds_for_item(index))
            {
                let offset = window.pixel_snap_point(window.mouse_position() - drag.grab)
                    - slot.origin
                    - strip.offset();
                self.tab_landing = (offset != Point::default()).then_some((id, offset));
            }
            self.tabs.move_tab(id, target);
        }
        self.end_tab_drag(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, size};

    #[test]
    fn horizontal_tabs_detach_halfway_through_either_edge() {
        let bounds = Bounds::new(point(px(40.), px(100.)), size(px(500.), px(32.)));
        for (inside, halfway) in [(85., 84.), (115., 116.)] {
            assert!(!halfway_outside(
                bounds,
                point(px(130.), px(inside)),
                px(120.),
                false,
                false
            ));
            assert!(halfway_outside(
                bounds,
                point(px(130.), px(halfway)),
                px(120.),
                false,
                false
            ));
        }
    }

    #[test]
    fn side_tabs_detach_halfway_through_the_pane_edge() {
        let left = Bounds::new(point(px(0.), px(38.)), size(px(180.), px(500.)));
        let right = Bounds::new(point(px(620.), px(38.)), size(px(180.), px(500.)));
        for (bounds, inside, halfway) in [(left, 99., 100.), (right, 541., 540.)] {
            assert!(!halfway_outside(
                bounds,
                point(px(inside), px(118.)),
                px(160.),
                true,
                false
            ));
            assert!(halfway_outside(
                bounds,
                point(px(halfway), px(118.)),
                px(160.),
                true,
                false
            ));
        }
    }

    #[test]
    fn detached_tab_has_reattach_clearance_without_affecting_reordering() {
        let bounds = Bounds::new(point(px(0.), px(38.)), size(px(180.), px(500.)));
        let nearly_outside = point(px(97.), px(238.));
        assert!(!halfway_outside(
            bounds,
            nearly_outside,
            px(160.),
            true,
            false
        ));
        assert!(halfway_outside(
            bounds,
            nearly_outside,
            px(160.),
            true,
            true
        ));
        assert!(!halfway_outside(
            bounds,
            point(px(94.), px(238.)),
            px(160.),
            true,
            true
        ));
    }

    #[test]
    fn ghost_and_preview_use_the_same_fade_duration_and_curve() {
        use super::super::reveal::Reveal;
        use std::time::Instant;

        let start = Instant::now();
        let mut preview = Reveal::new(start);
        assert_eq!(preview.step(true, start, false), ease_ghost_fade(0.));
        for quarter in 1..=4 {
            let at = start + GHOST_FADE_DURATION * quarter / 4;
            assert_eq!(
                preview.step(true, at, false),
                ease_ghost_fade(quarter as f32 / 4.)
            );
        }
    }
}

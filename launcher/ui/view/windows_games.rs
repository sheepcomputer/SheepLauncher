use super::{Workspace, color};
use crate::platform::PaneOcclusion;
use gpui::{Context, Div, ObjectFit, Role, Stateful, Window, div, img, prelude::*, px};

impl Workspace {
    pub(super) fn windows_game_layout(
        &mut self,
        [leading, trailing]: [f32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        if !self.games.has_games() {
            return None;
        }
        let panes = self.visible_games();
        let mut cutouts = self.game_occlusions(&panes);
        let [width, height] = self.pane_size;
        let [left, top, _, _] = self.pane_insets;
        if width <= 0. || height <= 0. {
            self.games.hide(cx);
            return None;
        }
        let mut exclude = |x: f32, y: f32, w: f32, h: f32| {
            for &(pid, [gx, gy, gw, gh]) in &panes {
                let x0 = ((x - left - 1.) / width).max(gx);
                let y0 = ((y - top) / height).max(gy);
                let x1 = ((x + w - left - 1.) / width).min(gx + gw);
                let y1 = ((y + h - top) / height).min(gy + gh);
                if x0 < x1 && y0 < y1 {
                    cutouts.push(PaneOcclusion {
                        pid,
                        bounds: [x0, y0, x1 - x0, y1 - y0],
                        pointer_only: false,
                    });
                }
            }
        };
        // Native game windows paint above GPUI. Clip only the occupied corners,
        // keeping the rest of the game at full height even without pane headings.
        if leading > 0. {
            exclude(left, 0., leading + 1., self.pane_chrome_height());
        }
        if trailing > 0. {
            let bottom = 38. + super::top_bar_padding(self.pane_appearance) / 2.;
            exclude(
                f32::from(window.viewport_size().width) - trailing,
                0.,
                trailing,
                bottom,
            );
        }
        if let Some((hovered, _)) = &self.hovered_pane_header {
            for ((pane, _), bounds, _) in self.pane_header_hover_zones.borrow().iter() {
                if pane == hovered {
                    exclude(
                        bounds.origin.x.into(),
                        bounds.origin.y.into(),
                        bounds.size.width.into(),
                        bounds.size.height.into(),
                    );
                }
            }
        }
        let preview = self
            .hovered_game_preview(window, cx)
            .map(|(bounds, preview)| {
                let [x, y, w, h] = bounds;
                exclude(x, y, w, h);
                preview
            });
        self.games.layout(
            window,
            &panes,
            &cutouts,
            self.pane_size,
            self.pane_insets,
            self.game_corner_radius(),
            self.round_game_pane_top(),
            self.requires_game_underlay(),
            cx,
        );
        preview
    }

    fn hovered_game_preview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<([f32; 4], Stateful<Div>)> {
        if self.game_overlay_open() || self.game_only.is_some() || cx.has_active_drag() {
            return None;
        }
        let tab = self.hovered_tab?;
        let index = self
            .tabs
            .iter()
            .position(|entry| self.tabs.tab_id(entry) == Some(tab))?;
        let anchor = self.tab_scroll_handle.bounds_for_item(index)?;
        if !anchor.contains(&window.mouse_position()) {
            return None;
        }
        let pids: Vec<_> = self
            .tabs
            .tab_members(self.tabs.tab_by_id(tab)?)
            .into_iter()
            .filter_map(|pane| self.pane_session(pane)?.game.as_ref().map(|game| game.id()))
            .collect();
        let frames: Vec<_> = pids
            .into_iter()
            .map(|pid| self.games.preview(pid, cx))
            .collect();
        if frames.iter().all(Option::is_none) {
            return None;
        }
        let viewport = window.viewport_size();
        let w = 256_f32.min(f32::from(viewport.width) - 16.);
        let h = 160_f32.min(f32::from(viewport.height) - 16.);
        if w <= 0. || h <= 0. {
            return None;
        }
        let (mut x, mut y) = (f32::from(anchor.origin.x), f32::from(anchor.origin.y));
        if self.vertical_tab_bar() {
            x = if x + f32::from(anchor.size.width) + w + 8. < f32::from(viewport.width) {
                x + f32::from(anchor.size.width) + 8.
            } else {
                x - w - 8.
            };
        } else {
            y = if y + f32::from(anchor.size.height) + h + 8. < f32::from(viewport.height) {
                y + f32::from(anchor.size.height) + 8.
            } else {
                y - h - 8.
            };
        }
        let x = x.clamp(0., f32::from(viewport.width) - w);
        let y = y.clamp(0., f32::from(viewport.height) - h);
        let columns = (frames.len() as f32).sqrt().ceil() as u16;
        let rows = frames.len().div_ceil(columns as usize) as u16;
        let preview = div()
            .id(("game-hover-preview", tab))
            .accessibility_id(format!("game-hover-preview/{tab}"))
            .role(Role::Image)
            .aria_label(format!(
                "Game preview, {} of {} available",
                frames.iter().flatten().count(),
                frames.len()
            ))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .p_1()
            .grid()
            .grid_cols(columns)
            .grid_rows(rows)
            .gap_1()
            .bg(color("window.background"))
            .rounded_md()
            .overflow_hidden()
            .children(frames.into_iter().map(|frame| {
                div().min_w_0().min_h_0().overflow_hidden().children(
                    frame.map(|image| img(image).size_full().object_fit(ObjectFit::Contain)),
                )
            }));
        Some(([x, y, w, h], preview))
    }
}

use super::drag_preview::DragWithGrab;
mod account_manager;
pub(in crate::workspace) mod add;
mod archive_import;
mod backdrop;
pub(in crate::workspace) mod context_menu;
mod copy;
pub(super) mod creation_feedback;
pub(super) mod creation_icon;
mod download_failure;
mod environment_runtime;
mod export;
mod groups;
pub(super) mod instance_icons;
mod instance_sidebar;
use instance_sidebar::SidebarComponentDrag;
mod launch_account;
mod launch_progress;
mod library_keyboard;
mod library_menu;
pub(super) mod loading;
mod profiler;
mod side_toolbar_resize;
pub(super) use library_keyboard::LibraryKeyboard;
pub(super) use library_menu::LibraryMenu;
mod resource_target;
pub(in crate::workspace) mod reveal;
mod shortcut;
mod tab_motion;
mod tab_preview;
mod tab_stack;
#[cfg(windows)]
pub(super) mod window_buttons;
#[cfg(windows)]
mod windows_games;
pub(super) use tab_stack::TITLE_GAP;
use tab_stack::TabLabel;
mod tooltip;
pub(super) use tab_preview::DraggedTabPill;
pub(super) use tooltip::Tooltip;
use tooltip::control_tooltip;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use crate::workspace::theme::{self, color, number};
use gpui::{
    AccessibleAction, Animation, AnimationExt, AnyElement, App, ClickEvent, Context, Div,
    ElementId, FontWeight, ImageSource, IntoElement, KeyDownEvent, MouseButton, PathBuilder,
    Pixels, Point, Render, Role, ScrollHandle, SharedString, SpringAnimation, SpringConfig,
    SpringPlayback, Stateful, Window, WindowBackgroundAppearance, canvas, div, point, prelude::*,
    px, rgba,
};

use crate::{
    client::Instance,
    icons::{
        glyph, icon, inherited_glyph, library_icon, library_icon_source, library_thumbnail,
        rounded_icon,
    },
    keybindings::TabCommand,
    platform::{self, GameShortcut},
};

use super::{
    CloseTab, Dialog, FocusTabBar, NewTab, OpenCommandPalette, TAB_BAR_HEIGHT, Tab,
    WINDOW_CHROME_HEIGHT, WINDOW_CONTROLS_LEFT, Workspace,
    instance_actions::InstanceAction,
    scrollbar::{self, with_scrollbar},
    toolbar::{Behavior, Button as ToolbarButton, Layout},
    version_list,
};

const TAB_SPRING: SpringConfig = SpringConfig::new(520., 44., 1.);
const TAB_WIDTH: f32 = 184.;
const TAB_PADDING: Pixels = px(8.);
pub(super) const SIDE_TAB_PADDING: f32 = if cfg!(windows) {
    INSTANCE_PANEL_INSET
} else {
    5.
};
const SIDE_TAB_OUTER_PADDING: f32 = if cfg!(windows) { 0. } else { 4. };
pub(super) const INSTANCE_PANEL_INSET: f32 = if cfg!(windows) { 4. } else { 7. };
pub(super) const TOOLBAR_EDGE: f32 = INSTANCE_PANEL_INSET + 1.;
pub(super) const INSTANCE_PANEL_TOP_INSET: f32 =
    TOOLBAR_EDGE - (TAB_BAR_HEIGHT - tab_motion::PILL_HEIGHT) / 2.;
pub(super) const SIDE_PANE_TOP_OFFSET: f32 = INSTANCE_PANEL_INSET + 1. - INSTANCE_PANEL_TOP_INSET;
pub(super) const CHROME_OVERLAY_INSET: f32 = 5.;
const WINDOW_CONTROLS_GROUP: &str = "fullscreen-window-controls";

fn pane_units(pixels: f32) -> gpui::Rems {
    gpui::rems(pixels / 16.)
}

const INSTANCE_CORNER_RADIUS: f32 = 8.;
const ICON_PICKER_WIDTH: f32 = 640.;
const ICON_PICKER_TILE_SIZE: f32 = 88.;
const ICON_PICKER_PREVIEW_SIZE: f32 = 64.;
const INSTANCE_TILE_PADDING: f32 = 8.;
fn instance_tile_width(artwork: f32) -> f32 {
    artwork + 2. * INSTANCE_TILE_PADDING
}

fn instance_hover_background() -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        |bounds, hitbox, window, cx| {
            let hovered = hitbox.is_hovered(window);
            let now = std::time::Instant::now();
            let progress = window.with_global_id("instance-hover".into(), |id, window| {
                window.with_element_state(id, |state: Option<reveal::Reveal>, _| {
                    let mut reveal = state.unwrap_or_else(|| reveal::Reveal::new(now));
                    let progress = reveal.step(hovered, now, cx.reduce_motion());
                    (progress, reveal)
                })
            });
            if (hovered && progress < 1.) || (!hovered && progress > 0.) {
                window.request_animation_frame();
            }
            if progress > 0. {
                let scale = 0.84 + 0.16 * progress;
                let rect = gpui::Bounds::centered_at(
                    bounds.center(),
                    bounds.size.map(|length| length * scale),
                );
                let radius =
                    pane_units(INSTANCE_CORNER_RADIUS).to_pixels(window.rem_size()) * scale;
                let hover = color("window.hover").blend(color("window.text").opacity(0.06));
                window.paint_quad(gpui::fill(rect, hover.opacity(progress)).corner_radii(radius));
            }
        },
    )
    .absolute()
    .inset_0()
}

pub(super) fn instance_panel() -> Div {
    theme::sidebar_panel()
        .flex_1()
        .min_w_0()
        .rounded(pane_units(number("sidebar.borderRadius")))
        .border(pane_units(1.))
        .bg(color("sidebar.background").alpha(1.))
        .text_color(theme::override_color("sidebar.text").unwrap_or_else(|| color("window.text")))
}

fn instance_panel_content() -> Div {
    div().p_2().pr(pane_units(12.))
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        self.taskbar.update(
            window,
            self.sessions
                .iter()
                .filter(|s| s.game.is_none() && s.exit.is_none())
                .map(|s| s.progress.as_ref()?.status.range()),
        );
        if self.onboarding.is_some() {
            #[cfg(windows)]
            self.games.hide(cx);
            self.sync_window_controls(window, true);
            return self.render_onboarding(window, cx);
        }
        self.dismiss_unavailable_library_menu(window, cx);
        let menu_blocked = self.toolbar_menu_blocked() || self.tab_drag.is_some();
        if self.toolbar_menu.as_mut().is_some_and(|menu| {
            !menu.focused(window) || menu.lost_activation(window) || menu_blocked
        }) {
            self.dismiss_toolbar_menu(window, cx);
        }
        if self.floating_drag.is_some() && !cx.has_active_drag() {
            self.finish_float_drag(false, cx);
        }
        self.animate_float_preview(window);
        self.animate_rebound(window);
        if self.moving_pane.is_some() && !cx.has_active_drag() {
            self.cancel_pane_move(cx);
        }
        if self.tab_drag.is_some() && !cx.has_active_drag() {
            self.end_tab_drag(cx);
        }
        if self.tab_drag.is_some() || window.last_input_was_keyboard() {
            self.hovered_tab = None;
        }
        theme::sync_appearance(window.appearance());
        platform::dock_icon::sync(theme::light_mode());
        #[cfg(windows)]
        self.taskbar.sync_icon(window, theme::light_mode());
        if let Some(prompt) = self.packwiz_warning(cx) {
            #[cfg(windows)]
            self.games.hide(cx);
            #[cfg(windows)]
            let prompt = prompt
                .child(
                    window_drag_area("prompt-drag")
                        .absolute()
                        .top_0()
                        .left_0()
                        .right(px(144.))
                        .h(px(40.)),
                )
                .child(window_buttons::row(window, false));
            return prompt.text_color(color("window.text")).text_size(px(14.0));
        }
        self.show_memory_prompt(window, cx);
        self.show_next_download_failure(cx);
        self.show_pending_error(cx);
        if std::mem::take(&mut self.focus_dialog) || window.focused(cx).is_none() {
            let focus = self
                .palette_focus(cx)
                .or_else(|| {
                    self.dialog
                        .as_ref()
                        .and_then(|dialog| dialog.input_focus(cx))
                })
                .unwrap_or_else(|| self.focus.clone());
            window.focus(&focus, cx);
        }
        let is_fullscreen = window.is_fullscreen();
        let fullscreen = self.fullscreen_chrome.filter(|_| is_fullscreen);
        let fullscreen_inset = fullscreen.map_or(0., |(_, inset)| inset);
        let game_only = self.game_only.is_some();
        let pane_chrome_height = self.pane_chrome_height();
        let inset = window_controls_inset(self.pane_appearance);
        let left_chrome_width = LEFT_TOOLBAR_COLLAPSED_WIDTH + inset;
        let window_controls_width = TRAFFIC_LIGHTS_SPACE + inset;
        let below_layout = !game_only && self.toolbar.layout == Layout::Below;
        let compact_bottom_bar =
            below_layout && self.pane_appearance.style == super::pane_appearance::Style::Compact;
        #[cfg(not(windows))]
        let active_game = self
            .pane_session(self.tabs.selected())
            .and_then(|session| session.game.as_ref())
            .map(super::RunningGame::id);
        #[cfg(not(windows))]
        platform::set_pane_content_opacity(
            active_game,
            self.pane_appearance.content_alpha(game_only),
        );
        let toolbar_has_focus = self.tab_bar_focus.is_focused(window)
            || self.toolbar_focus.contains_focused(window, cx);
        self.toolbar_keyboard_reveal &= toolbar_has_focus;
        let focus_toolbar = toolbar_has_focus
            && (self.toolbar_keyboard_reveal || window.last_input_was_keyboard())
            && window.is_window_active();
        let toolbar_behavior =
            super::toolbar::effective_behavior(self.toolbar, self.side_toolbar_open);
        let reveal = toolbar_behavior == Behavior::Always
            || (self.toolbar_menu.is_some() && self.toolbar_revealed)
            || focus_toolbar
            || ((!self.vertical_tab_bar() || self.toolbar_revealed)
                && (self.tab_drag.is_some()
                    || self.side_toolbar_resize.is_some()
                    || self.tab_preview.is_some()));
        if reveal && !self.toolbar_revealed {
            self.scroll_to_selected_tab();
        }
        self.toolbar_revealed = reveal;
        let left_layout = !game_only && self.toolbar.layout == Layout::Left;
        let right_layout = !game_only && self.toolbar.layout == Layout::Right;
        let side_layout = left_layout || right_layout;
        let hidden = !game_only && self.toolbar.behavior == Behavior::Hidden;
        let overlay = hidden && !side_layout;
        let visible_toolbar =
            reveal || (hidden && side_layout && self.side_toolbar_open != Some(false));
        let controls_visible = !hidden || reveal;
        let position = self.sync_window_controls(window, controls_visible);
        let show_window_controls =
            !cfg!(windows) && controls_visible && fullscreen.is_some_and(|(reveal, _)| reveal);
        let shared_controls = below_layout || (overlay && self.toolbar.layout == Layout::Above);
        let side_rail_open = side_layout && visible_toolbar;
        let max_side_width = super::toolbar::max_side_width(
            window.viewport_size().width.into(),
            self.toolbar.layout,
        );
        let side_width = self.side_toolbar_width(self.toolbar.layout, max_side_width);
        let mut insets =
            toolbar_insets(self.toolbar.layout, visible_toolbar, game_only, side_width);
        if overlay {
            insets = [0.; 4];
        }
        if shared_controls || side_layout {
            insets[1] = self.pane_chrome_top_inset();
        }
        let right_sidebar_header = !cfg!(windows)
            && right_layout
            && self.sidebar_width_for(
                Self::pane_area(window.viewport_size(), insets, fullscreen_inset)[0],
            ) > 0.;
        let compact_header_fits =
            if cfg!(windows) || (hidden && right_layout) || right_sidebar_header {
                true
            } else if (shared_controls || side_layout) && self.pane_appearance.header_height() == 0.
            {
                false
            } else if shared_controls {
                let area = Self::pane_area(window.viewport_size(), insets, fullscreen_inset);
                self.pane_headers_fit(area, [window_controls_width, WINDOW_BUTTONS_SPACE])
            } else {
                !side_layout
                    || self.compact_side_header_fits(
                        window,
                        fullscreen_inset,
                        right_layout,
                        max_side_width,
                    )
            };
        let compact_header_inset = if compact_header_fits {
            0.
        } else {
            pane_chrome_height
        };
        insets[1] += compact_header_inset;
        if compact_bottom_bar && visible_toolbar && !overlay {
            insets[3] += BELOW_TAB_BAR_OVERLAP;
        }
        let strip = if game_only {
            None
        } else {
            self.environment_strip(cx)
        };
        let strip_height = strip.as_ref().map_or(0., |(_, height)| *height);
        insets[1] += strip_height;
        let overlay_extent = if !overlay || !visible_toolbar {
            0.
        } else if below_layout {
            BELOW_TAB_BAR_HEIGHT
        } else {
            TAB_BAR_HEIGHT
        };
        let coverage = if right_sidebar_header && !side_rail_open {
            let [width, height] = Self::pane_area(window.viewport_size(), insets, fullscreen_inset);
            Some([
                1. - RIGHT_TOOLBAR_COLLAPSED_WIDTH / width,
                0.,
                1.,
                (pane_chrome_height - insets[1] + strip_height) / height,
            ])
        } else if !cfg!(windows) && hidden && right_layout && controls_visible {
            let [width, height] = Self::pane_area(window.viewport_size(), insets, fullscreen_inset);
            Some([
                0.,
                0.,
                window_controls_width / width,
                (pane_chrome_height - insets[1] + strip_height) / height,
            ])
        } else if overlay_extent > 0. {
            let [_, height] = Self::pane_area(window.viewport_size(), insets, fullscreen_inset);
            if below_layout {
                Some([0., 1. - (overlay_extent - insets[3]) / height, 1., 1.])
            } else {
                Some([0., 0., 1., (overlay_extent - insets[1]) / height])
            }
        } else {
            None
        };
        if self.toolbar_overlay != coverage {
            self.toolbar_overlay = coverage;
            self.placement_pending = true;
        }
        self.update_pane_size(window, fullscreen_inset, insets);
        self.advance_sidebar(window);
        if self.placement_pending {
            self.update_game_placement();
        }
        #[cfg(not(windows))]
        if self.live_drag_pid.is_some() {
            self.sync_live_drag();
        }
        if self.sidebar_width() == 0. {
            self.dismiss_sidebar_customization(cx);
        }
        let header_visible = controls_visible || (cfg!(windows) && side_layout && !side_rail_open);
        let header_space = if header_visible && compact_header_inset == 0. {
            [
                if shared_controls && !cfg!(windows) {
                    window_controls_width
                } else if left_layout && !side_rail_open {
                    left_chrome_width - insets[0]
                } else if !cfg!(windows) && right_layout && self.sidebar_width() == 0. {
                    window_controls_width
                } else {
                    0.
                },
                if right_layout && !side_rail_open {
                    self.right_toolbar_header_space() - insets[2]
                } else {
                    0.
                },
            ]
        } else {
            [0., 0.]
        };
        #[cfg(windows)]
        let header_space = if shared_controls || side_layout {
            let trailing = if right_layout && side_rail_open {
                (WINDOW_BUTTONS_SPACE + RIGHT_HEADER_MIN_WIDTH - side_width).max(0.)
            } else if right_layout {
                WINDOW_BUTTONS_SPACE + RIGHT_TOOLBAR_COLLAPSED_WIDTH
            } else {
                (WINDOW_BUTTONS_SPACE - self.sidebar_width()).max(0.)
            };
            [header_space[0], trailing]
        } else {
            header_space
        };
        let keep_library = |pane: &u64| {
            self.tabs.keeps_library_state(
                *pane,
                self.sessions
                    .iter()
                    .filter_map(|session| session.replaced_tab.as_ref()),
            )
        };
        self.selected_instances.retain(|pane, _| keep_library(pane));
        self.library_keyboard
            .get_mut()
            .retain(|pane, _| keep_library(pane));
        let tooltip = self.render_tooltip(window, cx);
        #[cfg(windows)]
        let game_preview = {
            let right_header = if !right_layout {
                0.
            } else if side_rail_open {
                RIGHT_HEADER_MIN_WIDTH
            } else {
                RIGHT_TOOLBAR_COLLAPSED_WIDTH
            };
            self.windows_game_layout(
                [header_space[0], WINDOW_BUTTONS_SPACE + right_header],
                window,
                cx,
            )
        };
        let backdrops = self.game_backdrops();
        let show_game_backdrop = !backdrops.is_empty();
        #[cfg(windows)]
        let game_header_can_overlay = false;
        #[cfg(not(windows))]
        let game_header_can_overlay = !game_only
            && self.pane_appearance.header_behavior
                == super::pane_appearance::HeaderBehavior::Hover
            && self
                .selection
                .as_ref()
                .is_ok_and(|selection| selection.has_visible_games());
        let mut background = theme::launcher_background();
        if (show_game_backdrop || game_header_can_overlay)
            && background == WindowBackgroundAppearance::Opaque
        {
            background = WindowBackgroundAppearance::Transparent;
        }
        if self
            .window_background
            .replace(background)
            .unwrap_or_default()
            != background
        {
            window.set_background_appearance(background);
        }
        #[cfg(not(windows))]
        if let Some(glass) = theme::glass_effect() {
            platform::adjust_glass(glass.blur, glass.saturation, glass.brightness);
        } else if background == WindowBackgroundAppearance::Blurred {
            platform::adjust_glass(1., 1., 0.);
        }
        #[cfg(not(windows))]
        let was_showing_games = !self.presented_backdrops.is_empty();
        self.presented_backdrops = backdrops;
        let openings = self.game_openings();
        let game_radius = self.game_corner_radius();
        let round_game_top = self.round_game_pane_top();
        let dim_chrome = !window.is_window_active() && {
            let frontmost = platform::frontmost_pid();
            !self
                .visible_games()
                .iter()
                .any(|(pid, _)| *pid == frontmost)
        };
        #[cfg(not(windows))]
        if background == WindowBackgroundAppearance::Blurred
            && (was_showing_games || show_game_backdrop)
        {
            let [left, top, _, _] = insets;
            let window_openings: Vec<_> = openings
                .iter()
                .map(|&[x, y, right, bottom]| [x + left, y, right + left, bottom])
                .collect();
            platform::mask_game_blur(
                &window_openings,
                top + fullscreen_inset,
                game_radius,
                round_game_top,
            );
        }
        if show_game_backdrop {
            if self.tab_overlay_open() {
                self.prepare_tab_overlay(window, cx);
            } else if !self.game_overlay_open() {
                window.request_animation_frame();
            }
        }
        div()
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .pt(px(fullscreen_inset))
            .when(fullscreen_inset > 0., |root| {
                root.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top_0()
                        .h(px(fullscreen_inset))
                        .bg(theme::launcher_color()),
                )
            })
            .when_some(theme::font_family(), |root, font| root.font_family(font))
            .text_color(color("window.text"))
            .text_size(px(14.0))
            .when(self.dialog.is_none(), |root| {
                root.key_context("Workspace")
                    .on_action(cx.listener(
                        |this, action: &crate::keybindings::PaneAction, window, cx| {
                            this.handle_pane_action(*action, window, cx);
                        },
                    ))
                    .on_action(cx.listener(
                        |this, action: &crate::keybindings::GroupAction, window, cx| {
                            this.start_group_command(*action, window, cx);
                        },
                    ))
                    .on_action(cx.listener(
                        |this, action: &crate::keybindings::InstanceAction, window, cx| {
                            this.start_instance_command(*action, window, cx);
                        },
                    ))
            })
            .on_action(cx.listener(|this, _: &OpenCommandPalette, window, cx| {
                this.handle_shortcut(GameShortcut::Palette, window, cx);
            }))
            .on_action(cx.listener(|this, _: &super::RenameTab, window, cx| {
                this.handle_shortcut(GameShortcut::RenameTab, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewTab, window, cx| {
                this.handle_shortcut(GameShortcut::NewTab, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                this.handle_shortcut(GameShortcut::CloseTab, window, cx);
            }))
            .on_action(cx.listener(|this, _: &super::NextTab, window, cx| {
                this.handle_shortcut(GameShortcut::NextTab, window, cx);
            }))
            .on_action(cx.listener(|this, _: &super::PreviousTab, window, cx| {
                this.handle_shortcut(GameShortcut::PreviousTab, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusTabBar, window, cx| {
                if this.dialog.is_none() {
                    this.run_command(TabCommand::FocusTabBar, window, cx);
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.cancel_float_resize(cx) {
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.key == "escape" && this.floating_drag.is_some() {
                    cx.stop_active_drag(window);
                    this.finish_float_drag(true, cx);
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.key == "escape" && this.moving_pane.is_some() {
                    cx.stop_active_drag(window);
                    this.cancel_pane_move(cx);
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.key == "escape"
                    && this.dialog.is_none()
                    && this.dismiss_sidebar_customization(cx)
                {
                    cx.stop_active_drag(window);
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.key == "escape" && this.tab_drag.is_some() {
                    cx.stop_active_drag(window);
                    this.end_tab_drag(cx);
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.key == "escape"
                    && matches!(this.dialog, Some(Dialog::Add { .. }))
                    && this.finish_creation_icon(false, window, cx)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if this.palette.is_some() {
                    this.command_palette_key(event, window, cx);
                    return;
                }
                let key = &event.keystroke;
                if key.key == "o"
                    && key.modifiers.platform
                    && key.modifiers.alt
                    && !key.modifiers.shift
                    && !key.modifiers.control
                    && !event.is_held
                    && matches!(this.tabs.selected(), Tab::Library(_))
                    && this.can_open_library_menu()
                    && this.library_menu.is_none()
                    && let Some(id) = this.sidebar_instance().map(|instance| instance.id.clone())
                {
                    this.run_instance_action(
                        &id,
                        super::instance_actions::InstanceAction::LaunchDemo,
                        window,
                        cx,
                    );
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if key.key == "tab"
                    && !key.modifiers.control
                    && !key.modifiers.alt
                    && !key.modifiers.platform
                    && !key.modifiers.function
                    && (matches!(this.tabs.selected(), Tab::Library(_))
                        || this
                            .selected_session()
                            .is_some_and(|session| session.preparation.environment.is_some()))
                    && this.dialog.is_none()
                    && this.can_open_library_menu()
                    && this.library_menu.is_none()
                {
                    if key.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                let can_cancel_import = this.dialog.is_none()
                    && this.library_menu.is_none()
                    && this.sheep.packwiz_prompt.is_none()
                    && this.creating_in_pane(this.tabs.selected());
                if key.key == "escape" && can_cancel_import && this.cancel_archive_download() {
                    this.restore_creation(None, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if key.key == "escape"
                    && this.dialog.is_none()
                    && (this.sheep.creating.is_none() || can_cancel_import)
                    && this.archive_can_cancel_extraction()
                {
                    this.cancel_archive_extraction(cx);
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if this.dialog.is_none() || (this.busy && event.keystroke.key != "escape") {
                    return;
                }
                if let Some(Dialog::DownloadFailure(failure)) = &mut this.dialog
                    && crate::workspace::input::shortcut(event.keystroke.modifiers)
                    && matches!(event.keystroke.key.as_str(), "c" | "a")
                {
                    if event.keystroke.key == "c" {
                        this.copy_download_failure(false, cx);
                    } else {
                        failure.selected = (0..failure.failures.len()).collect();
                        cx.notify();
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                match event.keystroke.key.as_str() {
                    "escape" | "enter" if matches!(this.dialog, Some(Dialog::Icon(_))) => {
                        window.prevent_default();
                    }
                    "enter" if matches!(this.dialog, Some(Dialog::MemoryPressure(_))) => {
                        this.close_dialog(cx);
                        window.prevent_default();
                    }
                    "escape" => this.close_dialog(cx),
                    "enter"
                        if matches!(
                            this.dialog,
                            Some(
                                Dialog::StopGame { .. }
                                    | Dialog::Remove {
                                        permanent_token: Some(_),
                                        ..
                                    }
                            )
                        ) => {}
                    "enter" => this.submit_dialog(cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_drag_move(
                cx.listener(|this, event: &gpui::DragMoveEvent<Tab>, _, cx| {
                    this.drag_float(event.event.position, cx);
                }),
            )
            .on_drop(
                cx.listener(|this, drag: &SidebarComponentDrag, window, cx| {
                    this.drop_sidebar_component(drag, window, cx);
                }),
            )
            .on_drop(cx.listener(|this, drag: &TabDrag, window, cx| {
                this.drop_tab(drag.id, window, cx);
            }))
            .when(game_only, |root| {
                root.child(theme::dim_chrome(
                    self.game_only_bar(show_window_controls, cx),
                    dim_chrome,
                    theme::launcher_color(),
                    0.,
                ))
            })
            .when(
                !game_only && !overlay && self.toolbar.layout == Layout::Above,
                |root| {
                    root.child(self.toolbar_slot(
                        visible_toolbar,
                        show_window_controls,
                        dim_chrome,
                        side_width,
                        cx,
                    ))
                },
            )
            .children(strip.map(|(strip, _)| strip))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .relative()
                    .when(left_layout, |row| row.flex_row_reverse())
                    .when(side_layout || shared_controls, |row| {
                        row.child(
                            div()
                                .absolute()
                                .top_0()
                                .left(px(insets[0]))
                                .right(px(insets[2]))
                                .h(px(insets[1] - strip_height))
                                .bg(theme::launcher_color()),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .relative()
                            .when(side_layout || shared_controls, |row| {
                                row.mt(px(insets[1] - strip_height))
                            })
                            .when(right_layout, |row| row.flex_row_reverse())
                            .map(|row| {
                                if game_only {
                                    row
                                } else if openings.is_empty() {
                                    row.bg(theme::launcher_color())
                                } else {
                                    row.child(backdrop::chrome(
                                        openings,
                                        game_radius,
                                        round_game_top,
                                    ))
                                }
                            })
                            .when(!game_only, |row| {
                                row.child(self.workspace_panes(
                                    header_space,
                                    dim_chrome,
                                    window,
                                    cx,
                                ))
                                .children(self.instance_sidebar(window, cx))
                            }),
                    )
                    .when(side_layout, |row| {
                        row.child(
                            self.toolbar_slot(
                                visible_toolbar,
                                show_window_controls && left_layout,
                                dim_chrome,
                                side_width,
                                cx,
                            )
                            .when(side_rail_open, |slot| {
                                let [edge, top] = super::panes::frame_insets(self.pane_appearance);
                                let pane_edge = px(if edge == 0. { 0. } else { edge + 2. });
                                slot.relative()
                                    .when(left_layout, |slot| slot.pr(pane_edge).mr(-pane_edge))
                                    .when(right_layout, |slot| slot.pl(pane_edge).ml(-pane_edge))
                                    .child(self.side_toolbar_resize_handle(
                                        side_width,
                                        max_side_width,
                                        insets[1] + top,
                                        cx,
                                    ))
                            }),
                        )
                    })
                    .when(side_layout && !side_rail_open, |row| {
                        row.child(
                            self.side_toolbar_header(
                                false,
                                show_window_controls && left_layout,
                                dim_chrome,
                                if right_layout {
                                    RIGHT_TOOLBAR_COLLAPSED_WIDTH
                                } else {
                                    left_chrome_width
                                },
                                cx,
                            )
                            .capture_any_mouse_down(cx.listener(Self::toolbar_context_click))
                            .absolute()
                            .top_0()
                            .when(left_layout, |header| header.left_0())
                            .when(right_layout, |header| {
                                header.right(px(WINDOW_BUTTONS_SPACE))
                            }),
                        )
                    })
                    .when(below_layout && controls_visible && !cfg!(windows), |row| {
                        row.child(
                            inset_window_chrome(
                                show_window_controls.then_some(position),
                                pane_chrome_height,
                            )
                            .bg(gpui::transparent_black())
                            .when(compact_header_fits, |header| {
                                header.w(px(window_controls_width))
                            })
                            .when(!compact_header_fits, |header| header.right_0())
                            .pl(position.x + px(60.))
                            .pr_0()
                            .child(window_drag_space())
                            .absolute()
                            .top_0()
                            .left_0(),
                        )
                    })
                    .when(!cfg!(windows) && right_layout && controls_visible, |row| {
                        let drag = ToolbarDrag::default();
                        row.child(
                            inset_window_chrome(
                                show_window_controls.then_some(position),
                                pane_chrome_height,
                            )
                            .when(!hidden || right_sidebar_header, |header| {
                                header.bg(gpui::transparent_black())
                            })
                            .w(px(window_controls_width))
                            .px_0()
                            .child(
                                drag.background("right-layout-window-chrome-drag", Some(position)),
                            )
                            .absolute()
                            .top_0()
                            .left_0(),
                        )
                    }),
            )
            .when(below_layout && !overlay, |root| {
                root.child(
                    self.toolbar_slot(visible_toolbar, false, dim_chrome, side_width, cx)
                        .when(visible_toolbar && !compact_bottom_bar, |slot| {
                            slot.mt(px(-BELOW_TAB_BAR_OVERLAP))
                        }),
                )
            })
            .when(overlay, |root| {
                let slot = self.toolbar_slot(
                    visible_toolbar,
                    show_window_controls && !below_layout,
                    dim_chrome,
                    side_width,
                    cx,
                );
                root.child(
                    div()
                        .absolute()
                        .flex()
                        .flex_col()
                        .left_0()
                        .right_0()
                        .h(px(overlay_extent))
                        .when(!below_layout, |layer| layer.top(px(fullscreen_inset)))
                        .when(below_layout, |layer| layer.bottom_0())
                        .child(slot.size_full().occlude().when(visible_toolbar, |slot| {
                            slot.bg(theme::launcher_color().alpha(0.88))
                        })),
                )
            })
            .when(!is_fullscreen, |root| {
                root.child(window_drag_band("window-top-drag", px(5.)))
            })
            .when(self.tab_drag.is_none(), |root| {
                #[cfg(windows)]
                let root = root.children(game_preview);
                root.when_some(self.tab_preview.as_ref(), |root, (_, preview)| {
                    root.child(div().absolute().inset_0().child(preview.clone()))
                })
            })
            .when_some(self.float_tab_grab(), |root, (_, grab)| {
                let origin = window.pixel_snap_point(grab.origin(window.mouse_position()));
                let width = self
                    .tab_scroll_handle
                    .bounds_for_item(0)
                    .map_or(px(TAB_WIDTH), |slot| slot.size.width)
                    .max(grab.offset().x + px(4.));
                root.child(
                    self.float_tab_pill()
                        .absolute()
                        .left(origin.x)
                        .top(origin.y)
                        .w(width),
                )
            })
            .map(|root| {
                #[cfg(windows)]
                let root = root.child(window_buttons::row(
                    window,
                    (shared_controls || left_layout) && self.sidebar_width() > 0.,
                ));
                root
            })
            .children(self.library_context_menu(window, cx))
            .children(self.toolbar_context_menu(window, cx))
            .children(self.instance_sidebar_overlays(window, cx))
            .children(
                self.dialog
                    .as_ref()
                    .filter(|_| !self.has_palette_form())
                    .map(|dialog| self.dialog(dialog, cx)),
            )
            .children(self.custom_icon_menu(cx))
            .children(self.command_palette(window, cx))
            .children(self.standalone_local_import(cx))
            .children(tooltip)
    }
}

#[derive(Clone, Copy)]
enum FullscreenControl {
    Close,
    Minimize,
    ExitFullscreen,
}

impl FullscreenControl {
    fn run(self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Close => {
                if Workspace::should_close_overview(window, cx) {
                    window.remove_window();
                }
            }
            #[cfg(not(windows))]
            Self::Minimize => platform::minimize_fullscreen_window(),
            #[cfg(windows)]
            Self::Minimize => window.minimize_window(),
            Self::ExitFullscreen => window.toggle_fullscreen(),
        }
    }

    fn button(self) -> Stateful<Div> {
        let (id, label, fill) = match self {
            Self::Close => ("fullscreen-close", "Close Window", 0xff5f57),
            Self::Minimize => ("fullscreen-minimize", "Minimize Window", 0xfebc2e),
            Self::ExitFullscreen => ("fullscreen-exit", "Exit Full Screen", 0x28c840),
        };
        let button = div()
            .id(id)
            .role(Role::Button)
            .accessibility_id(id)
            .aria_label(label)
            .flex()
            .items_center()
            .justify_center()
            .size(px(14.0))
            .rounded_full()
            .bg(gpui::rgb(fill));
        button
            .focusable()
            .tab_stop(true)
            .active(|style| style.opacity(0.8))
            .focus_visible(|style| style.border_1().border_color(color("window.text")))
            .child(
                div()
                    .id("glyph")
                    .size(px(8.0))
                    .opacity(0.0)
                    .group_hover(WINDOW_CONTROLS_GROUP, |style| style.opacity(1.0))
                    .child(self.glyph()),
            )
            .on_click(move |_, window, cx| self.run(window, cx))
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                self.run(window, cx)
            })
    }

    fn glyph(self) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let at = |x, y| bounds.origin + point(px(x), px(y));
                let mut path = PathBuilder::stroke(px(1.0));
                match self {
                    Self::Close => {
                        path.move_to(at(1.5, 1.5));
                        path.line_to(at(6.5, 6.5));
                        path.move_to(at(6.5, 1.5));
                        path.line_to(at(1.5, 6.5));
                    }
                    Self::Minimize => {
                        path.move_to(at(1.0, 4.0));
                        path.line_to(at(7.0, 4.0));
                    }
                    Self::ExitFullscreen => {
                        path.move_to(at(1.0, 1.0));
                        path.line_to(at(3.0, 3.0));
                        path.move_to(at(1.0, 3.0));
                        path.line_to(at(3.0, 3.0));
                        path.line_to(at(3.0, 1.0));
                        path.move_to(at(7.0, 7.0));
                        path.line_to(at(5.0, 5.0));
                        path.move_to(at(5.0, 7.0));
                        path.line_to(at(5.0, 5.0));
                        path.line_to(at(7.0, 5.0));
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgba(0x00000099));
                }
            },
        )
        .size_full()
    }
}

pub(super) fn top_bar_padding(appearance: super::pane_appearance::Preferences) -> f32 {
    super::panes::frame_insets(appearance)[1]
}

fn controls_center_y(appearance: super::pane_appearance::Preferences, layout: Layout) -> f32 {
    if layout.is_vertical() && appearance.style == super::pane_appearance::Style::Comfortable {
        let outer = INSTANCE_PANEL_INSET + 1.;
        return outer + 1. + appearance.chrome_header_height() / 2.;
    }
    (TAB_BAR_HEIGHT + top_bar_padding(appearance)) / 2.
}

fn window_controls_inset(appearance: super::pane_appearance::Preferences) -> f32 {
    super::panes::frame_insets(appearance)[0]
}

pub(super) fn window_controls_position(
    appearance: super::pane_appearance::Preferences,
    layout: Layout,
) -> Point<Pixels> {
    point(
        px(WINDOW_CONTROLS_LEFT + window_controls_inset(appearance)),
        px(controls_center_y(appearance, layout) - 7.),
    )
}

pub(super) fn fullscreen_window_controls(position: Point<Pixels>) -> Stateful<Div> {
    div()
        .id(WINDOW_CONTROLS_GROUP)
        .group(WINDOW_CONTROLS_GROUP)
        .absolute()
        .top(position.y)
        .left(position.x)
        .flex()
        .gap(px(9.0))
        .children(
            [
                FullscreenControl::Close,
                FullscreenControl::Minimize,
                FullscreenControl::ExitFullscreen,
            ]
            .map(FullscreenControl::button),
        )
}

fn toolbar_insets(layout: Layout, visible: bool, game_only: bool, side_width: f32) -> [f32; 4] {
    if game_only {
        return [0., TAB_BAR_HEIGHT, 0., 0.];
    }
    let horizontal = if visible { TAB_BAR_HEIGHT } else { 0. };
    let vertical = if visible { side_width } else { 0. };
    match layout {
        Layout::Above => [0., horizontal.max(WINDOW_CHROME_HEIGHT), 0., 0.],
        Layout::Left => [
            if visible { side_width } else { 0. },
            SIDE_PANE_TOP_OFFSET,
            0.,
            0.,
        ],
        Layout::Right => [0., SIDE_PANE_TOP_OFFSET, vertical, 0.],
        Layout::Below => [
            0.,
            SIDE_PANE_TOP_OFFSET,
            0.,
            if visible {
                BELOW_TAB_BAR_HEIGHT - BELOW_TAB_BAR_OVERLAP
            } else {
                0.
            },
        ],
    }
}

fn window_chrome(controls: Option<Point<Pixels>>) -> Div {
    div()
        .relative()
        .flex()
        .items_center()
        .flex_none()
        .h(px(WINDOW_CHROME_HEIGHT))
        .pl(px(if cfg!(windows) { TOOLBAR_EDGE } else { 88. }))
        .pr_3()
        .bg(theme::launcher_color())
        .when_some(controls, |bar, position| {
            bar.child(fullscreen_window_controls(position))
        })
}

fn inset_window_chrome(controls: Option<Point<Pixels>>, height: f32) -> Div {
    window_chrome(controls)
        .h(px(height))
        .pt(px((height - LEFT_TOOLBAR_BUTTON_SIZE).max(0.)))
}

fn window_drag_band(id: &'static str, height: Pixels) -> Stateful<Div> {
    window_drag_area(id)
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(height)
}

pub(super) fn window_drag_space() -> Stateful<Div> {
    window_drag_area("window-chrome-drag-space")
        .flex_1()
        .min_w_0()
        .h_full()
}

pub(super) fn window_drag_area(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .on_mouse_down(MouseButton::Left, |event, window, cx| {
            move_launcher_window(window, cx, event.click_count);
        })
}

fn move_launcher_window(window: &mut Window, cx: &mut App, _click_count: usize) {
    if !window.is_fullscreen() {
        cx.stop_propagation();
        #[cfg(not(windows))]
        {
            platform::prepare_window_drag();
            window.start_window_move();
        }
        #[cfg(windows)]
        if _click_count == 2 {
            platform::toggle_zoom(window);
        } else {
            platform::start_window_drag(window);
        }
    }
}

type ToolbarControlBounds = Rc<Cell<gpui::Bounds<Pixels>>>;

#[derive(Clone, Default)]
struct ToolbarDrag {
    controls: Rc<RefCell<Vec<ToolbarControlBounds>>>,
}

impl ToolbarDrag {
    fn is_clear(&self, position: Point<Pixels>) -> bool {
        self.controls
            .borrow()
            .iter()
            .all(|bounds| !bounds.get().contains(&position))
    }

    fn exclude(&self) -> impl IntoElement + use<> {
        let exclusion = Rc::new(Cell::new(gpui::Bounds::default()));
        self.controls.borrow_mut().push(exclusion.clone());
        canvas(
            |bounds, _, _| bounds,
            move |bounds, _, _, _| exclusion.set(bounds),
        )
        .absolute()
        .inset_0()
    }

    fn background(&self, id: &'static str, traffic_lights: Option<Point<Pixels>>) -> Stateful<Div> {
        let exclusions = self.clone();
        div().id(id).absolute().inset_0().on_mouse_down(
            MouseButton::Left,
            move |event, window, cx| {
                let p = event.position;
                if exclusions.is_clear(p) && !on_traffic_light(p, traffic_lights) {
                    move_launcher_window(window, cx, event.click_count);
                }
            },
        )
    }
}

fn on_traffic_light(position: Point<Pixels>, origin: Option<Point<Pixels>>) -> bool {
    if cfg!(windows) {
        return false;
    }
    origin.is_some_and(|origin| {
        [0., 23., 46.].into_iter().any(|offset| {
            gpui::Bounds::new(
                origin + point(px(offset), px(0.)),
                gpui::size(px(14.), px(14.)),
            )
            .contains(&position)
        })
    })
}

const LEFT_TOOLBAR_BUTTON_SIZE: f32 = 22.;
const LEFT_TOOLBAR_NAVIGATION_WIDTH: f32 = 26.;
const TRAFFIC_LIGHTS_SPACE: f32 = if cfg!(windows) { 6. } else { 82. };
pub(super) const WINDOW_BUTTONS_SPACE: f32 = if cfg!(windows) { 144. } else { 0. };
const LEFT_TOOLBAR_END_PADDING: f32 = 6.;
const LEFT_TOOLBAR_DRAG_SPACE: f32 = 12.;
const BELOW_WINDOW_CHROME_WIDTH: f32 = TRAFFIC_LIGHTS_SPACE;
pub(super) const BELOW_TAB_BAR_OVERLAP: f32 = TOOLBAR_EDGE;
pub(super) const BELOW_TAB_BAR_HEIGHT: f32 = tab_motion::PILL_HEIGHT + 2. * BELOW_TAB_BAR_OVERLAP;
const LEFT_TOOLBAR_COLLAPSED_WIDTH: f32 = TRAFFIC_LIGHTS_SPACE
    + LEFT_TOOLBAR_BUTTON_SIZE
    + LEFT_TOOLBAR_DRAG_SPACE
    + LEFT_TOOLBAR_END_PADDING;

#[derive(Clone, Copy)]
pub(super) enum ToolbarAction {
    Shortcut(&'static str, &'static str, &'static str, GameShortcut),
    RightSidebar,
    RightRail(bool),
}

impl ToolbarAction {
    fn width(self) -> f32 {
        match self {
            Self::Shortcut(_, _, _, GameShortcut::PreviousTab | GameShortcut::NextTab) => {
                LEFT_TOOLBAR_NAVIGATION_WIDTH
            }
            _ => LEFT_TOOLBAR_BUTTON_SIZE,
        }
    }
}

const PALETTE_ACTION: ToolbarAction = ToolbarAction::Shortcut(
    "open-command-palette",
    "Open Command Palette",
    "command-palette",
    GameShortcut::Palette,
);
const SETTINGS_ACTION: ToolbarAction = ToolbarAction::Shortcut(
    "open-launcher-settings",
    "Launcher Settings",
    "settings",
    GameShortcut::Settings,
);
const PREVIOUS_ACTION: ToolbarAction = ToolbarAction::Shortcut(
    "previous-tab",
    "Previous Tab",
    "chevron-left",
    GameShortcut::PreviousTab,
);
const NEXT_ACTION: ToolbarAction = ToolbarAction::Shortcut(
    "next-tab",
    "Next Tab",
    "chevron-right",
    GameShortcut::NextTab,
);

const LEFT_TOOLBAR_ACTIONS: [ToolbarAction; 4] = [
    PALETTE_ACTION,
    ToolbarAction::RightSidebar,
    PREVIOUS_ACTION,
    NEXT_ACTION,
];
const RIGHT_TOOLBAR_EDGE_PADDING: f32 = if cfg!(windows) { 0. } else { TOOLBAR_EDGE };
const RIGHT_TOOLBAR_COLLAPSED_INSET: f32 = if cfg!(windows) { 0. } else { 6. };
const RIGHT_TOOLBAR_COLLAPSED_WIDTH: f32 = if cfg!(windows) {
    RIGHT_HEADER_MIN_WIDTH
} else {
    LEFT_TOOLBAR_BUTTON_SIZE + RIGHT_TOOLBAR_EDGE_PADDING + RIGHT_TOOLBAR_COLLAPSED_INSET
};
const RIGHT_DRAG_SPACE: f32 = LEFT_TOOLBAR_DRAG_SPACE + 8.;
const RIGHT_HEADER_MIN_WIDTH: f32 = if cfg!(windows) {
    LEFT_TOOLBAR_BUTTON_SIZE + TOOLBAR_EDGE
} else {
    LEFT_TOOLBAR_BUTTON_SIZE + RIGHT_DRAG_SPACE
};
#[cfg(windows)]
pub(super) const MIN_RAIL_WIDTH: f32 = WINDOW_BUTTONS_SPACE + RIGHT_HEADER_MIN_WIDTH;
#[cfg(windows)]
const RIGHT_TOOLBAR_ACTIONS: [ToolbarAction; 4] = [
    ToolbarAction::RightSidebar,
    PALETTE_ACTION,
    PREVIOUS_ACTION,
    NEXT_ACTION,
];
#[cfg(not(windows))]
const RIGHT_TOOLBAR_ACTIONS: [ToolbarAction; 4] = [
    PALETTE_ACTION,
    ToolbarAction::RightSidebar,
    NEXT_ACTION,
    PREVIOUS_ACTION,
];

fn side_toolbar_inline_count(available: f32, actions: &[ToolbarAction]) -> usize {
    let mut used: f32 = actions.iter().copied().map(ToolbarAction::width).sum();
    if used <= available {
        return actions.len();
    }
    for (count, action) in actions.iter().copied().enumerate().rev() {
        used -= action.width();
        if count != actions.len() - 1 && used + LEFT_TOOLBAR_BUTTON_SIZE <= available {
            return count;
        }
    }
    0
}

impl Workspace {
    fn compact_side_header_fits(
        &self,
        window: &Window,
        fullscreen_inset: f32,
        right: bool,
        max_side_width: f32,
    ) -> bool {
        let left_chrome_width = if right {
            TRAFFIC_LIGHTS_SPACE
        } else {
            LEFT_TOOLBAR_COLLAPSED_WIDTH
        } + window_controls_inset(self.pane_appearance);
        let viewport = window.viewport_size();
        if right {
            let expanded =
                Self::pane_area(viewport, [0., 0., max_side_width, 0.], fullscreen_inset);
            if self.sidebar_width_for(expanded[0]) == 0.
                && !self.pane_headers_fit(expanded, [left_chrome_width, WINDOW_BUTTONS_SPACE])
            {
                return false;
            }
        }
        let collapsed = Self::pane_area(viewport, [0.; 4], fullscreen_inset);
        let leading = if !right || self.sidebar_width_for(collapsed[0]) == 0. {
            left_chrome_width
        } else {
            0.
        };
        let trailing = if right {
            self.right_toolbar_header_space()
        } else {
            0.
        };
        self.pane_headers_fit(collapsed, [leading, trailing + WINDOW_BUTTONS_SPACE])
    }

    fn pane_headers_fit(&self, pane_size: [f32; 2], [leading, trailing]: [f32; 2]) -> bool {
        let [width, height] =
            self.content_size_for(pane_size, self.sidebar_width_for(pane_size[0]));
        let heading_width = f32::from(PANE_BUTTON_SIZE)
            * self.toolbar_buttons.pane_count(self.tabs.is_zoomed()) as f32
            + 48.;
        self.workspace_layout([width, height])
            .split
            .panes
            .iter()
            .all(|(_, rect)| {
                let [left_space, right_space] =
                    super::panes::header_space(*rect, [leading, trailing]);
                (left_space == 0. && right_space == 0.)
                    || rect.width * width >= left_space + heading_width + right_space
            })
    }

    fn side_toolbar_button(&self, visible: bool, dim: bool, cx: &Context<Self>) -> Stateful<Div> {
        let (id, icon, label) = match (self.toolbar.layout, visible) {
            (Layout::Right, true) => (
                "toggle-right-sidebar",
                "sidebar-toggle",
                "Hide Right Sidebar",
            ),
            (Layout::Right, false) => (
                "toggle-right-sidebar",
                "sidebar-toggle",
                "Show Right Sidebar",
            ),
            (_, true) => ("toggle-left-sidebar", "sidebar-left", "Hide Left Sidebar"),
            (_, false) => ("toggle-left-sidebar", "sidebar-left", "Show Left Sidebar"),
        };
        workspace_action(
            icon_button(
                id,
                super::preferences::translate(label),
                inherited_glyph(icon).size(px(15.)),
                IconLocation::TabBar,
                cx,
            )
            .aria_expanded(visible)
            .opacity(if dim { 0.64 } else { 1. }),
            move |this, window, cx| this.toggle_toolbar_rail(visible, window, cx),
            cx,
        )
    }

    pub(in crate::workspace) fn toggle_toolbar_rail(
        &mut self,
        visible: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.side_toolbar_open = visible.then_some(false);
        self.toolbar_keyboard_reveal = false;
        if visible {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    fn right_toolbar_header_space(&self) -> f32 {
        RIGHT_TOOLBAR_COLLAPSED_WIDTH - window_controls_inset(self.pane_appearance) - 2.
    }

    fn chrome_layout(&self) -> Layout {
        if let Some(flow) = &self.onboarding {
            flow.layout()
        } else if self.game_only.is_some() {
            Layout::Above
        } else {
            self.toolbar.layout
        }
    }

    fn sync_window_controls(&mut self, _window: &mut Window, _visible: bool) -> Point<Pixels> {
        #[cfg(target_os = "macos")]
        let hide_native_controls = !_visible || _window.is_fullscreen();
        #[cfg(target_os = "macos")]
        if hide_native_controls != self.native_titlebar_hidden {
            _window.set_native_titlebar_visibility(!hide_native_controls);
            self.native_titlebar_hidden = hide_native_controls;
        }
        let position = window_controls_position(self.pane_appearance, self.chrome_layout());
        if self.native_controls_position != Some(position) {
            #[cfg(target_os = "macos")]
            _window.set_traffic_light_position(position);
            self.native_controls_position = Some(position);
        }
        position
    }

    pub(super) fn side_toolbar_width(&self, layout: Layout, max_width: f32) -> f32 {
        let width = if layout == Layout::Right {
            self.right_toolbar_width
        } else {
            self.left_toolbar_width
        };
        width.min(max_width)
    }

    pub(super) fn pane_chrome_top_inset(&self) -> f32 {
        if cfg!(windows) && self.pane_appearance.style == super::pane_appearance::Style::Comfortable
        {
            return SIDE_PANE_TOP_OFFSET;
        }
        let [_, top] = super::panes::frame_insets(self.pane_appearance);
        controls_center_y(self.pane_appearance, self.chrome_layout())
            - top
            - 1.
            - self.pane_appearance.chrome_header_height() / 2.
    }

    pub(super) fn compact_frame_extension(&self) -> f32 {
        if self.pane_appearance.style == super::pane_appearance::Style::Compact
            && (self.toolbar.layout != Layout::Above || self.toolbar.behavior != Behavior::Always)
            && self.pane_insets[1] == self.pane_chrome_top_inset()
        {
            self.pane_insets[1]
        } else {
            0.
        }
    }

    fn pane_chrome_height(&self) -> f32 {
        controls_center_y(self.pane_appearance, self.chrome_layout())
            + LEFT_TOOLBAR_BUTTON_SIZE / 2.
    }

    pub(super) fn onboarding_window_chrome(&self, controls: Option<Point<Pixels>>) -> Div {
        inset_window_chrome(controls, self.pane_chrome_height())
            .bg(gpui::transparent_black())
            .w(px(
                LEFT_TOOLBAR_COLLAPSED_WIDTH + window_controls_inset(self.pane_appearance)
            ))
            .pl(px(
                TRAFFIC_LIGHTS_SPACE + window_controls_inset(self.pane_appearance)
            ))
            .pr(px(LEFT_TOOLBAR_END_PADDING))
            .child(window_drag_space())
            .absolute()
            .top_0()
            .left_0()
    }

    pub(super) fn onboarding_side_header(
        &self,
        right: bool,
        width: f32,
        controls: Option<Point<Pixels>>,
    ) -> Div {
        inset_window_chrome(
            if right { None } else { controls },
            self.pane_chrome_height(),
        )
        .w(px(width))
        .when(right, |bar| {
            bar.pl_0()
                .when(cfg!(windows), |bar| bar.h(px(TAB_BAR_HEIGHT)))
        })
        .child(window_drag_space())
    }

    fn side_toolbar_header(
        &self,
        expanded: bool,
        show_window_controls: bool,
        dim: bool,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let right = self.toolbar.layout == Layout::Right;
        let (actions, collapsed_width): (&[_], _) = if right {
            (
                &RIGHT_TOOLBAR_ACTIONS,
                LEFT_TOOLBAR_BUTTON_SIZE + RIGHT_TOOLBAR_EDGE_PADDING + LEFT_TOOLBAR_DRAG_SPACE,
            )
        } else {
            (
                &LEFT_TOOLBAR_ACTIONS,
                LEFT_TOOLBAR_COLLAPSED_WIDTH + window_controls_inset(self.pane_appearance),
            )
        };
        let responsive = cfg!(windows) && right;
        let mut actions = actions.to_vec();
        if responsive {
            let index = if expanded { 2 } else { 0 };
            actions.insert(index, ToolbarAction::RightRail(expanded));
        }
        actions.retain(|action| match action {
            ToolbarAction::Shortcut(_, _, _, GameShortcut::Palette) => {
                self.toolbar_buttons.visible(ToolbarButton::Palette)
            }
            ToolbarAction::Shortcut(_, _, _, GameShortcut::PreviousTab | GameShortcut::NextTab) => {
                self.toolbar_buttons.visible(ToolbarButton::Navigation)
            }
            _ => true,
        });
        let rail_width = width;
        let beside_caption = responsive && expanded;
        let width = if beside_caption {
            (rail_width - WINDOW_BUTTONS_SPACE).max(RIGHT_HEADER_MIN_WIDTH)
        } else {
            rail_width
        };
        let count = if beside_caption {
            side_toolbar_inline_count(width - RIGHT_DRAG_SPACE, &actions)
        } else if expanded {
            side_toolbar_inline_count(width - collapsed_width, &actions)
        } else {
            0
        };
        let (inline, overflow) = actions.split_at(count);
        let size = px(LEFT_TOOLBAR_BUTTON_SIZE);
        let (shortcuts, navigation) = inline.split_at(inline.partition_point(|action| {
            responsive
                || !matches!(
                    action,
                    ToolbarAction::Shortcut(
                        _,
                        _,
                        _,
                        GameShortcut::PreviousTab | GameShortcut::NextTab
                    )
                )
        }));
        let overlay = expanded && self.toolbar.behavior != Behavior::Always;
        let drag = ToolbarDrag::default();
        let button = |action: &ToolbarAction| {
            self.toolbar_action(*action, cx)
                .w(px(action.width()))
                .h(size)
                .relative()
                .child(drag.exclude())
                .when(dim, |button| button.opacity(0.64))
        };
        inset_window_chrome(
            show_window_controls
                .then(|| window_controls_position(self.pane_appearance, self.toolbar.layout)),
            self.pane_chrome_height(),
        )
        .w(px(width))
        .when(beside_caption, |header| {
            header
                .left(px((rail_width - width) / 2. - WINDOW_BUTTONS_SPACE))
                .bg(gpui::transparent_black())
        })
        .when(overlay, |header| {
            header
                .bg(gpui::transparent_black())
                .when(!right && !cfg!(windows), |header| {
                    header.child(
                        div()
                            .absolute()
                            .left(px(3.))
                            .top(px(controls_center_y(
                                self.pane_appearance,
                                self.toolbar.layout,
                            ) - 14.))
                            .w(px(74. + window_controls_inset(self.pane_appearance)))
                            .h(px(28.))
                            .rounded_full()
                            .bg(color("controls.button")),
                    )
                })
        })
        .when(!expanded, |header| header.bg(gpui::transparent_black()))
        .when(right, |header| {
            header
                .when(!responsive, |header| header.flex_row_reverse())
                .pl_0()
                .pr(px(RIGHT_TOOLBAR_EDGE_PADDING))
                .when(!expanded, |header| {
                    header.pr(px(
                        RIGHT_TOOLBAR_EDGE_PADDING + RIGHT_TOOLBAR_COLLAPSED_INSET
                    ))
                })
        })
        .when(!right, |header| {
            header
                .pl(px(
                    TRAFFIC_LIGHTS_SPACE + window_controls_inset(self.pane_appearance)
                ))
                .pr(px(LEFT_TOOLBAR_END_PADDING))
        })
        .child(
            drag.background(
                "side-toolbar-header-window-drag",
                (!right && !cfg!(windows))
                    .then(|| window_controls_position(self.pane_appearance, self.toolbar.layout)),
            ),
        )
        .map(|header| {
            if responsive {
                return header.child(div().flex_1().min_w_0().h_full());
            }
            header.child(
                self.side_toolbar_button(expanded, dim, cx)
                    .when(overlay, |b| b.rounded_full().bg(color("controls.button")))
                    .size(size)
                    .relative()
                    .child(drag.exclude()),
            )
        })
        .children(shortcuts.iter().map(button))
        .when(!responsive, |header| {
            header.child(div().flex_1().min_w_0().h_full())
        })
        .when((expanded || responsive) && !overflow.is_empty(), |header| {
            header.child(
                self.side_toolbar_overflow(right, overflow, dim, cx)
                    .relative()
                    .child(drag.exclude()),
            )
        })
        .when(!overlay, |header| {
            header.children(navigation.iter().map(button))
        })
        .when(overlay && !navigation.is_empty(), |header| {
            header.child(
                div()
                    .flex()
                    .rounded_full()
                    .bg(color("controls.button"))
                    .when(right, |group| group.flex_row_reverse())
                    .children(navigation.iter().map(button)),
            )
        })
    }

    fn side_toolbar_overflow(
        &self,
        right: bool,
        actions: &[ToolbarAction],
        dim: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id = if right {
            "right-toolbar-overflow"
        } else {
            "left-toolbar-overflow"
        };
        let actions = actions.to_vec();
        let anchor = Rc::new(Cell::new(Point::default()));
        let bounds_anchor = anchor.clone();
        workspace_action(
            icon_button(
                id,
                super::preferences::translate("More"),
                inherited_glyph("more").size(px(14.)),
                IconLocation::TabBar,
                cx,
            )
            .aria_label(super::preferences::translate("More Toolbar Actions"))
            .aria_expanded(
                self.toolbar_menu
                    .as_ref()
                    .is_some_and(|menu| menu.is_overflow(id)),
            )
            .relative()
            .size(px(LEFT_TOOLBAR_BUTTON_SIZE))
            .opacity(if dim { 0.64 } else { 1. })
            .child(
                canvas(
                    move |bounds, _, _| bounds_anchor.set(bounds.bottom_left()),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            ),
            move |this, window, cx| {
                this.show_side_toolbar_overflow(id, &actions, anchor.get(), window, cx);
            },
            cx,
        )
    }

    fn toolbar_context_click(
        &mut self,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Right
            || (event.button == MouseButton::Left && event.modifiers.control)
        {
            window.prevent_default();
            cx.stop_propagation();
            self.show_toolbar_menu(event.position, window, cx);
        }
    }

    fn toolbar_slot(
        &self,
        visible: bool,
        show_window_controls: bool,
        dim: bool,
        side_width: f32,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let vertical = self.vertical_tab_bar();
        let workspace = cx.weak_entity();
        let anchor = Rc::new(Cell::new(Point::default()));
        let bounds_anchor = anchor.clone();
        div()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(bounds) = bounds.first() {
                    bounds_anchor.set(bounds.origin);
                }
            })
            .id("workspace-toolbar-slot")
            .accessibility_id("workspace-toolbar")
            .aria_expanded(self.toolbar_menu.is_some())
            .role(Role::Toolbar)
            .aria_label(super::preferences::translate("Toolbar"))
            .capture_any_mouse_down(cx.listener(Self::toolbar_context_click))
            .on_a11y_action(AccessibleAction::ShowContextMenu, move |_, window, cx| {
                let _ = workspace.update(cx, |this, cx| {
                    this.show_toolbar_menu(anchor.get(), window, cx)
                });
            })
            .flex()
            .flex_none()
            .when(!vertical, |slot| slot.flex_col())
            .map(|slot| {
                if visible {
                    slot.track_focus(&self.toolbar_focus)
                        .tab_stop(false)
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "escape"
                                && !event.keystroke.modifiers.modified()
                                && this.tab_drag.is_none()
                                && this.toolbar_focus.contains_focused(window, cx)
                            {
                                window.focus(&this.focus, cx);
                                if this.selected_session().is_some() {
                                    this.publish_selection();
                                }
                                cx.stop_propagation();
                            }
                        }))
                        .child(self.tab_bar(show_window_controls, dim, side_width, cx))
                } else {
                    slot
                }
            })
            .when(visible && self.floating_drag.is_some(), |slot| {
                slot.relative().child(
                    div()
                        .id("float-new-tab-drop")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_drag_move(cx.listener(Self::hover_float_toolbar))
                        .on_drop(cx.listener(Self::drop_float_on_toolbar)),
                )
            })
    }

    fn float_tab_pill(&self) -> Stateful<Div> {
        let pane = self.tabs.selected();
        let mut label = self.tab_label(pane);
        label.title = self.tab_title(pane).to_owned().into();
        label.behind.clear();
        label.animate_appearance = false;
        tab_pill(true, 1.)
            .id("float-tab-preview")
            .accessibility_id("float-tab-preview")
            .role(Role::Status)
            .aria_label(format!("New tab: {}", label.title))
            .overflow_hidden()
            .opacity(self.float_preview(pane))
            .child(label)
    }

    fn game_only_bar(&self, show_window_controls: bool, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("game-only-presentation")
            .accessibility_id("game-only-presentation")
            .role(Role::Group)
            .aria_label(super::preferences::translate("Game-only view"))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .h(px(TAB_BAR_HEIGHT))
            .pl(px(if cfg!(windows) { TOOLBAR_EDGE } else { 88. }))
            .pr_3()
            .when(cfg!(windows), |bar| {
                bar.pr(px(WINDOW_BUTTONS_SPACE)).child(window_drag_space())
            })
            .bg(theme::launcher_color())
            .when(show_window_controls, |bar| {
                bar.child(fullscreen_window_controls(window_controls_position(
                    self.pane_appearance,
                    Layout::Above,
                )))
            })
            .child(
                control("game-only-show-launcher", "Show Launcher", true)
                    .on_workspace_action(cx, Workspace::focus_tab_bar),
            )
    }

    fn toolbar_action(&self, action: ToolbarAction, cx: &Context<Self>) -> Stateful<Div> {
        match action {
            ToolbarAction::Shortcut(id, label, icon, shortcut) => {
                self.tab_bar_action(id, label, icon, shortcut, cx)
            }
            ToolbarAction::RightSidebar => self.sidebar_toggle(cx),
            ToolbarAction::RightRail(visible) => self.side_toolbar_button(visible, false, cx),
        }
    }

    fn tab_bar_action(
        &self,
        id: &'static str,
        label: &'static str,
        icon: &'static str,
        shortcut: GameShortcut,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let navigation = matches!(shortcut, GameShortcut::PreviousTab | GameShortcut::NextTab);
        let glyph_size = if self.vertical_tab_bar() && navigation {
            16.
        } else {
            14.
        };
        let button = icon_button(
            id,
            label,
            inherited_glyph(icon).size(px(glyph_size)),
            IconLocation::TabBar,
            cx,
        );
        if navigation && self.tabs.iter().nth(1).is_none() {
            return disabled_control(button.cursor_default().opacity(theme::DISABLED_OPACITY));
        }
        workspace_action(
            button,
            move |this, window, cx| this.handle_shortcut(shortcut, window, cx),
            cx,
        )
    }

    fn tab_navigation(&self, dim: bool, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .opacity(if dim { 0.64 } else { 1. })
            .child(self.tab_bar_action(
                "previous-tab",
                "Previous Tab",
                "chevron-left",
                GameShortcut::PreviousTab,
                cx,
            ))
            .child(self.tab_bar_action(
                "next-tab",
                "Next Tab",
                "chevron-right",
                GameShortcut::NextTab,
                cx,
            ))
    }

    fn tab_bar(
        &self,
        show_window_controls: bool,
        dim: bool,
        side_width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let controls_opacity = if dim { 0.64 } else { 1. };
        let vertical = self.vertical_tab_bar();
        let above = self.toolbar.layout == Layout::Above;
        let left = self.toolbar.layout == Layout::Left;
        let reserve_scrollbar = self.tab_scroll_handle.max_offset().y > px(0.);
        let tab_padding = if reserve_scrollbar {
            scrollbar::TRACK_WIDTH
        } else {
            SIDE_TAB_PADDING
        };
        let axis = if vertical {
            scrollbar::Axis::Vertical
        } else {
            scrollbar::Axis::Horizontal
        };
        let drag = ToolbarDrag::default();
        let is_top_bar = above && !vertical;
        let overlay = !vertical && self.toolbar.behavior == Behavior::Hidden;
        let pill = |group: Div| {
            group
                .h(px(tab_motion::PILL_HEIGHT))
                .rounded_full()
                .bg(color("controls.button"))
                .border_1()
                .border_color(color("tabs.activeBorder"))
        };
        let show_new = self.toolbar_buttons.visible(ToolbarButton::NewTab);
        let new_tab_slot = || {
            div()
                .h(TAB_BUTTON_SIZE)
                .flex_none()
                .opacity(controls_opacity)
                .map(|slot| {
                    if vertical {
                        slot.w_full()
                    } else {
                        slot.w(TAB_BUTTON_SIZE)
                            .ml_1()
                            .when(is_top_bar, |slot| slot.relative().child(drag.exclude()))
                    }
                })
                .when(self.tab_drag.is_none(), |slot| {
                    if vertical {
                        slot.child(self.side_new_tab_button(cx))
                    } else {
                        slot.child(self.tab_bar_action(
                            "new-tab",
                            "New Tab",
                            "new-tab",
                            GameShortcut::NewTab,
                            cx,
                        ))
                    }
                })
        };
        let insertion = self
            .float_toolbar_pointer()
            .map(|pointer| self.float_tab_position(pointer));
        let tabs =
            axis.region("workspace-tabs", &self.tab_scroll_handle)
                .accessibility_id("workspace-tabs")
                .role(Role::TabList)
                .aria_orientation(if vertical {
                    accesskit::Orientation::Vertical
                } else {
                    accesskit::Orientation::Horizontal
                })
                .track_focus(&self.tab_bar_focus)
                .border_1()
                .border_color(gpui::transparent_black())
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.modifiers.modified() || this.tab_drag.is_some() {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "left" | "up" if vertical || event.keystroke.key == "left" => {
                            this.previous_tab(cx)
                        }
                        "right" | "down" if vertical || event.keystroke.key == "right" => {
                            this.next_tab(cx)
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .flex()
                .min_w_0()
                .min_h_0()
                .h_full()
                .items_center()
                .gap_1()
                .when(vertical, |tabs| tabs.flex_col().px(px(tab_padding)))
                .when(!vertical, |tabs| {
                    let scroll = self.tab_scroll_handle.clone();
                    tabs.on_scroll(move |event, window, cx| {
                        if event.delta.precise() {
                            return;
                        }
                        let delta = event.delta.pixel_delta(window.line_height());
                        if delta.x != px(0.) || delta.y == px(0.) {
                            return;
                        }
                        let mut offset = scroll.offset();
                        let next = (offset.x + delta.y).clamp(-scroll.max_offset().x, px(0.));
                        if next != offset.x {
                            offset.x = next;
                            scroll.set_offset(offset);
                            window.refresh();
                            cx.stop_propagation();
                        }
                    })
                })
                .on_drag_move(cx.listener(
                    |this, event: &gpui::DragMoveEvent<TabDrag>, window, cx| {
                        this.track_tab_drag(event.event.position, window, cx);
                    },
                ))
                .children(self.tabs.iter().enumerate().map(|(index, entry)| {
                    self.tab_item(index, entry, controls_opacity, insertion, cx)
                }))
                .when(insertion.is_some(), |tabs| {
                    let progress = self.float_preview(self.tabs.selected());
                    tabs.child(
                        div()
                            .when(vertical, |slot| {
                                slot.flex_none()
                                    .w_full()
                                    .h(px(tab_motion::PILL_HEIGHT * progress))
                            })
                            .when(!vertical, |slot| {
                                slot.flex_initial()
                                    .ml(px(-4. * (1. - progress)))
                                    .w(px(TAB_WIDTH * progress))
                                    .min_w(px(96. * progress))
                                    .h(px(tab_motion::PILL_HEIGHT))
                            }),
                    )
                });
        let tabs = if vertical {
            let scroll = self.tab_scroll_handle.clone();
            scrollbar::with_side_scrollbar(
                "workspace-tab-scrollbar",
                &self.tab_scroll_handle,
                tabs.when(show_new, |tabs| tabs.child(new_tab_slot())).when(
                    self.tab_drag.is_none(),
                    |tabs| {
                        tabs.child(
                            window_drag_area("side-toolbar-window-drag")
                                .flex_1()
                                .min_h_0()
                                .w_full(),
                        )
                    },
                ),
                !left,
                controls_opacity,
            )
            .on_children_prepainted(move |_, window, _| {
                if (scroll.max_offset().y > px(0.)) != reserve_scrollbar {
                    window.request_animation_frame();
                }
            })
        } else {
            scrollbar::horizontal_viewport(&self.tab_scroll_handle, tabs)
                .h_full()
                .overflow_hidden()
                .when_some(self.float_toolbar_pointer(), |viewport, pointer| {
                    let strip = &self.tab_scroll_handle;
                    let width = strip
                        .bounds_for_item(0)
                        .map_or(px(TAB_WIDTH), |slot| slot.size.width);
                    let left = (pointer.x - strip.bounds().left() - width * 0.5).max(px(0.));
                    let reserved =
                        if insertion.is_some_and(|index| index < self.tabs.iter().count()) {
                            px(0.)
                        } else {
                            left + width
                        };
                    viewport.child(div().h_0().w(reserved))
                })
                .child(tab_motion::overflow_edges(&self.tab_scroll_handle))
        };
        div()
            .relative()
            .flex()
            .items_center()
            .flex_none()
            .gap_2()
            .map(|bar| {
                if vertical {
                    bar.flex_col()
                        .h_full()
                        .w(px(side_width))
                        .pb(px(INSTANCE_PANEL_INSET + 1.))
                } else if above {
                    bar.h(px(TAB_BAR_HEIGHT))
                        .pt(px(top_bar_padding(self.pane_appearance)))
                        .pr_3()
                        .pl(px(88. + window_controls_inset(self.pane_appearance)))
                        .when(cfg!(windows), |bar| {
                            bar.pl(px(TOOLBAR_EDGE)).pr(px(WINDOW_BUTTONS_SPACE))
                        })
                } else {
                    bar.h(px(BELOW_TAB_BAR_HEIGHT))
                        .px(px(INSTANCE_PANEL_INSET + 1.))
                }
            })
            .when(
                cfg!(windows)
                    && !vertical
                    && !self.toolbar_buttons.visible(ToolbarButton::Navigation),
                |bar| bar.pl(px(TOOLBAR_EDGE - 1.)),
            )
            .when(!overlay && (above || vertical), |bar| {
                bar.bg(theme::launcher_color())
            })
            .when(overlay && above && !cfg!(windows), |bar| {
                bar.child(pill(
                    div()
                        .absolute()
                        .left(px(3.))
                        .w(px(76. + window_controls_inset(self.pane_appearance)))
                        .top(px(controls_center_y(
                            self.pane_appearance,
                            self.toolbar.layout,
                        ) - tab_motion::PILL_HEIGHT / 2.)),
                ))
            })
            .when(is_top_bar, |bar| {
                let slots = self.tab_scroll_handle.clone();
                let tab_count = self.tabs.iter().count();
                let traffic_lights = (!cfg!(windows))
                    .then(|| window_controls_position(self.pane_appearance, self.toolbar.layout));
                let exclusions = drag.clone();
                let surface = div()
                    .id("top-toolbar-window-drag")
                    .absolute()
                    .inset_0()
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        let p = event.position;
                        let on_tab = slots.bounds().contains(&p)
                            && (0..tab_count).any(|index| {
                                slots
                                    .bounds_for_item(index)
                                    .is_some_and(|tab| tab.contains(&(p - slots.offset())))
                            });
                        if !on_tab && !on_traffic_light(p, traffic_lights) && exclusions.is_clear(p)
                        {
                            move_launcher_window(window, cx, event.click_count);
                        }
                    });
                bar.child(surface)
            })
            .when(!overlay && !above && !vertical, |bar| {
                bar.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(
                            if self.pane_appearance.style == super::pane_appearance::Style::Compact
                            {
                                0.
                            } else {
                                BELOW_TAB_BAR_OVERLAP
                            },
                        ))
                        .bottom_0()
                        .bg(theme::launcher_color()),
                )
            })
            .when(show_window_controls && !vertical, |bar| {
                bar.child(
                    fullscreen_window_controls(window_controls_position(
                        self.pane_appearance,
                        self.toolbar.layout,
                    ))
                    .opacity(controls_opacity),
                )
            })
            .when(vertical, |bar| {
                if self.toolbar.behavior == Behavior::Hidden
                    && !self.toolbar_revealed
                    && (!cfg!(windows) || left)
                {
                    bar.pt(px(if cfg!(windows) {
                        TOOLBAR_EDGE - 1.
                    } else {
                        TOOLBAR_EDGE
                    }))
                } else {
                    bar.child(self.side_toolbar_header(
                        true,
                        show_window_controls,
                        dim,
                        side_width,
                        cx,
                    ))
                }
            })
            .when(
                !vertical && self.toolbar_buttons.visible(ToolbarButton::Navigation),
                |bar| {
                    bar.child(
                        self.tab_navigation(dim, cx)
                            .when(overlay, pill)
                            .when(is_top_bar, |navigation| {
                                navigation.relative().child(drag.exclude())
                            }),
                    )
                },
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .map(|row| {
                        if vertical {
                            self.side_tab_strip(side_width, !left)
                        } else {
                            row.h_full()
                        }
                    })
                    .items_center()
                    .child(tabs)
                    .when(!vertical && !overlay && show_new, |row| {
                        row.child(new_tab_slot())
                    })
                    .when(!vertical, |row| {
                        row.child(if is_top_bar {
                            div().flex_1().min_w(px(16.)).h_full().into_any_element()
                        } else {
                            window_drag_space().min_w(px(16.)).into_any_element()
                        })
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_none()
                    .opacity(controls_opacity)
                    .when(overlay && !vertical, pill)
                    .when(overlay && !vertical && show_new, |controls| {
                        controls.child(new_tab_slot())
                    })
                    .when(is_top_bar, |controls| {
                        controls.relative().child(drag.exclude())
                    })
                    .when(vertical, |controls| {
                        controls
                            .w_full()
                            .px(px(SIDE_TAB_OUTER_PADDING + tab_padding + 1.))
                            .when(!left, |row| row.justify_end())
                    })
                    .when(!vertical || left, |controls| {
                        controls.child(self.toolbar_action(SETTINGS_ACTION, cx))
                    })
                    .when(
                        !vertical && self.toolbar_buttons.visible(ToolbarButton::Palette),
                        |controls| controls.child(self.toolbar_action(PALETTE_ACTION, cx)),
                    )
                    .child(self.account_manager_button(cx))
                    .when(vertical && !left, |controls| {
                        controls.child(self.toolbar_action(SETTINGS_ACTION, cx))
                    })
                    .when(!vertical, |controls| {
                        controls.child(self.sidebar_toggle(cx))
                    }),
            )
    }

    pub(super) fn side_tab_strip(&self, width: f32, right: bool) -> Div {
        let [edge, _] = super::panes::frame_insets(self.pane_appearance);
        let inset = if edge > 0. { edge + 1. } else { 0. };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .self_start()
            .w(px(width + inset))
            .when(right, |row| row.ml(px(-inset)))
            .px(px(SIDE_TAB_OUTER_PADDING))
    }

    fn side_new_tab_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let label = super::preferences::translate("New Tab");
        workspace_action(
            tab_pill(false, 1.)
                .gap(px(tab_stack::TITLE_GAP))
                .id("new-tab")
                .accessibility_id("new-tab")
                .role(Role::Button)
                .aria_label(label.clone())
                .w_full()
                .cursor_pointer()
                .hover(|style| {
                    style
                        .bg(color("tabs.hoverBackground"))
                        .text_color(color("tabs.activeText"))
                })
                .active(|style| style.bg(color("window.selection")))
                .focus_visible(|style| style.border_color(color("window.accent")))
                .child(
                    div()
                        .size(px(super::tab_icons::SIDE as f32))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(inherited_glyph("new-tab").size(px(14.))),
                )
                .child(div().min_w_0().truncate().child(label)),
            |this, window, cx| this.handle_shortcut(GameShortcut::NewTab, window, cx),
            cx,
        )
    }

    fn tab_item(
        &self,
        index: usize,
        entry: &Tab,
        chrome_opacity: f32,
        insertion: Option<usize>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id = self.tabs.tab_id(entry).expect("tab in strip");
        let vertical = self.vertical_tab_bar();
        let slot = div()
            .id(("tab-slot", id))
            .h(px(tab_motion::PILL_HEIGHT))
            .map(|slot| {
                if vertical {
                    slot.w_full().flex_none()
                } else {
                    slot.w(px(TAB_WIDTH)).min_w(px(96.)).flex_initial()
                }
            });
        let owns_preview = self
            .tab_preview
            .as_ref()
            .is_some_and(|(source, _)| *source == id);
        let landing_ghost = if self.tab_drag.is_none() {
            self.tab_preview
                .as_ref()
                .filter(|(source, _)| *source == id)
                .and_then(|(_, preview)| preview.read(cx).landing_ghost_fade())
        } else {
            None
        };
        if self
            .tab_drag
            .is_some_and(|drag| drag.source == id && drag.ghost_since.is_none())
            || (owns_preview && self.tab_drag.is_none() && landing_ghost.is_none())
        {
            return slot;
        }
        let entering_ghost = self
            .tab_drag
            .is_some_and(|drag| owns_preview && drag.source == id && drag.ghost_since.is_some())
            && !cx.reduce_motion();
        let chrome_opacity = if owns_preview {
            chrome_opacity * tab_stack::GHOST_OPACITY
        } else {
            chrome_opacity
        };
        let mut label = self.tab_label(entry);
        let active = self.tabs.selected() == entry;
        let strip = self.tab_scroll_handle.clone();
        let drag_owner = cx.weak_entity();
        let tab = tab_pill(active, chrome_opacity)
            .when(active && theme::shadows(), |tab| {
                let mut tab = tab.shadow_sm();
                for shadow in tab.style().box_shadow.iter_mut().flatten() {
                    shadow.color = shadow.color.opacity(chrome_opacity);
                }
                tab
            })
            .id(("workspace-tab", id))
            .accessibility_id(format!("workspace-tab/{id}"))
            .group("launcher-tab")
            .map(|tab| self.tab_pane_drop_target(tab, id, cx))
            .role(Role::Tab)
            .aria_label(label.title.clone())
            .aria_selected(active)
            .when(active && self.toolbar_keyboard_reveal, |tab| {
                tab.underline()
            })
            .w_full()
            .cursor_pointer()
            .when(
                (!active || cfg!(windows)) && self.tab_drag.is_none(),
                |tab| {
                    tab.when(self.hovered_tab == Some(id), |tab| {
                        tab.text_color(color("tabs.activeText").opacity(chrome_opacity))
                    })
                    .on_mouse_move(
                        cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                            if event.pressed_button.is_none() && this.hovered_tab != Some(id) {
                                this.hovered_tab = Some(id);
                                cx.notify();
                            }
                        }),
                    )
                    .on_hover(cx.listener(
                        move |this, hovered: &bool, _, cx| {
                            if !hovered && this.hovered_tab == Some(id) {
                                this.hovered_tab = None;
                                cx.notify();
                            }
                        },
                    ))
                },
            )
            .focus_visible(move |tab| {
                let key = if active {
                    "window.accent"
                } else {
                    "tabs.inactiveText"
                };
                tab.underline()
                    .text_color(color(key).opacity(chrome_opacity))
            })
            .on_grab_drag(
                TabDrag {
                    id,
                    label: label.clone(),
                },
                move |drag, grab, window, cx| {
                    let width = strip
                        .bounds_for_item(index)
                        .map_or(px(TAB_WIDTH), |bounds| bounds.size.width);
                    let preview = tab_preview::TabPreview::new(drag_owner.clone(), id, vertical);
                    let pill = cx.new(|cx| {
                        DraggedTabPill::new(
                            drag.label.clone(),
                            width,
                            grab,
                            strip.clone(),
                            preview,
                            cx,
                        )
                    });
                    let _ = drag_owner.update(cx, |this, cx| {
                        this.begin_tab_drag(id, grab.offset(), width, window, cx);
                        this.tab_preview = Some((id, pill.clone()));
                    });
                    pill
                },
            )
            .child({
                label.ghost = owns_preview;
                label.animate_appearance = self.tab_drag.is_none()
                    && self.tab_preview.is_none()
                    && self.tab_landing.is_none();
                label
            });
        let tab = if self.tab_drag.is_some() || self.moving_pane.is_some() {
            tab.child(div().size(PANE_BUTTON_SIZE).flex_none())
        } else {
            let enabled = self.can_close_tab(id);
            let opacity = if enabled {
                chrome_opacity
            } else {
                chrome_opacity * theme::DISABLED_OPACITY
            };
            let close = icon_button(
                "close-tab",
                "Close Tab",
                inherited_glyph("close-tab").size(px(14.)),
                IconLocation::CloseTab,
                cx,
            )
            .opacity(0.)
            .group_hover("launcher-tab", move |button| button.opacity(opacity));
            tab.child(if enabled {
                workspace_action(
                    close,
                    move |this, window, cx| {
                        cx.stop_propagation();
                        this.request_close_tab(id, window, cx);
                    },
                    cx,
                )
            } else {
                disabled_control(
                    close
                        .cursor_default()
                        .on_click(|_, _, cx| cx.stop_propagation()),
                )
            })
        };
        let entry = entry.clone();
        let tab = workspace_action(
            tab,
            move |this, _, cx| this.select_tab(entry.clone(), cx),
            cx,
        );
        let target =
            self.tab_visual_index(index) + usize::from(insertion.is_some_and(|slot| index >= slot));
        let pitch = self.tab_pitch();
        let horizontal_preview = !vertical && insertion.is_some();
        let progress = self.float_preview(self.tabs.selected());
        let slide = SpringAnimation::new(TAB_SPRING).to(target as f32);
        let slide = if !vertical && insertion.is_none() && self.tab_drag.is_none() {
            slide.playback(SpringPlayback::Completed)
        } else {
            slide
        };
        let tab = div().size_full().child(tab).with_spring(
            ("tab-slide", id),
            slide,
            move |tab, position| {
                if horizontal_preview {
                    let shift = (position - index as f32).clamp(0., 1.) * progress;
                    return tab
                        .relative()
                        .left(gpui::relative(shift))
                        .ml(px(4. * shift));
                }
                let offset = pitch * (position - index as f32);
                if vertical {
                    tab.relative().top(offset)
                } else {
                    tab.relative().left(offset)
                }
            },
        );
        let landing = self.tab_landing.filter(|(landed, _)| *landed == id);
        let tab = if let Some((_, offset)) = landing {
            div()
                .size_full()
                .with_spring(
                    ("tab-landing", id),
                    SpringAnimation::new(TAB_SPRING).to(0.).from(1.),
                    move |pill, remaining| {
                        if remaining == 0. {
                            pill.child(tab)
                        } else {
                            pill.relative()
                                .left(offset.x * remaining)
                                .top(offset.y * remaining)
                                .child(gpui::deferred(tab))
                        }
                    },
                )
                .into_any_element()
        } else {
            tab.into_any_element()
        };
        let layer = div().size_full().child(tab);
        if let Some(fade) = landing_ghost {
            slot.child(layer.with_animation(
                ("tab-ghost-exit", id),
                Animation::new(fade.duration),
                move |layer, progress| layer.opacity(fade.opacity * (1. - progress)),
            ))
        } else if entering_ghost {
            slot.child(layer.with_animation(
                ("tab-ghost-entrance", id),
                Animation::new(tab_motion::GHOST_FADE_DURATION),
                |layer, progress| layer.opacity(tab_motion::ease_ghost_fade(progress)),
            ))
        } else {
            slot.child(layer)
        }
    }

    pub(super) fn pane_icon(&self, pane: &Tab, size: Pixels) -> Div {
        if matches!(pane, Tab::Library(_)) {
            return crate::icons::launcher_pane_icon(size);
        }
        div()
            .flex_none()
            .size(size)
            .child(rounded_icon(self.pane_artwork(pane), px(3.)).size_full())
    }

    pub(super) fn tab_artwork(&self, pane: &Tab) -> ImageSource {
        if let Some(identity) = self.tab_identity(pane)
            && let Some(face) = self
                .profiles()
                .iter()
                .find(|profile| profile.id == identity.profile_id)
                .and_then(|profile| profile.face())
        {
            return ImageSource::Render(face);
        }
        self.pane_artwork(pane)
    }

    fn pane_artwork(&self, pane: &Tab) -> ImageSource {
        if matches!(pane, Tab::Console(_)) {
            return crate::icons::CONSOLE_TAB_ARTWORK.into();
        }
        if matches!(pane, Tab::Library(_)) {
            return ImageSource::Custom(Arc::new(|window, _| {
                let side = (super::tab_icons::SIDE as f32 * window.scale_factor()).round() as u32;
                Some(Ok(platform::dock_icon::trimmed_preview(side)))
            }));
        }
        if let Tab::Game(path) = pane {
            let player = self
                .pane_session(pane)
                .filter(|session| session.preparation.environment.is_some());
            let instance = self.instances.iter().find(|instance| match player {
                Some(session) => instance.uuid == session.uuid,
                None => &instance.path == path,
            });
            if let Some(instance) = instance {
                return library_icon_source(
                    self.launcher.as_ref(),
                    self.displayed_icon_key(instance),
                );
            }
        }
        library_icon_source(None, "grass")
    }

    fn tab_label(&self, pane: &Tab) -> TabLabel {
        let prefs = &self.tab_icon_preferences;
        let active = self.tabs.selected() == pane;
        let members = self.tabs.tab_members(pane);
        let launching = members.iter().any(|member| {
            self.pane_session(member).is_some_and(|session| {
                session.game.is_none()
                    && !session.canceling_preparation
                    && session.profiler_wait.is_none()
            })
        });
        let behind = if prefs.count > 1 {
            members
                .into_iter()
                .filter(|member| *member != pane)
                .take(prefs.count - 1)
                .map(|member| self.tab_artwork(member))
                .collect()
        } else {
            Vec::new()
        };
        TabLabel {
            title: self.display_tab_title(pane).into(),
            pane: pane.clone(),
            front: (prefs.count > 0).then(|| self.tab_artwork(pane)),
            front_grayscale: prefs.color.grayscale(active, true),
            rear_grayscale: prefs.color.grayscale(active, false),
            behind,
            stack_upward: self.vertical_tab_bar(),
            animate_appearance: true,
            ghost: false,
            launching,
        }
    }

    pub(super) fn session_body(&self, tab: &Tab, cx: Option<&Context<Self>>) -> AnyElement {
        let Some(session) = self.pane_session(tab) else {
            return div().into_any_element();
        };
        if let Some(wait) = &session.profiler_wait {
            return self
                .profiler_wait_body(tab, &session.backend_id, wait, cx)
                .into_any_element();
        }
        let members = self.tabs.tab_members(tab);
        let pane_index = (members.len() > 1)
            .then(|| members.iter().position(|member| *member == tab))
            .flatten();
        let label = if !matches!(session.restart, super::Restart::None) {
            format!("Restarting {}…", session.name)
        } else if session.canceling_preparation {
            format!("Canceling {}…", session.name)
        } else if session.game.is_none() {
            format!("Starting {}…", session.name)
        } else {
            format!("Waiting for {}’s game window…", session.name)
        };
        let accessible_id = |base: &'static str| {
            if let Some(client) = &session.preparation.environment {
                format!("{base}/environment/{}", client.player_id)
            } else {
                match pane_index {
                    Some(index) => format!("{base}/pane/{index}"),
                    None => base.to_owned(),
                }
            }
        };
        #[cfg(windows)]
        if let Some(game) = &session.game
            && matches!(session.restart, super::Restart::None)
            && let Some(embedded) = self.games.status(game.id())
        {
            let id = accessible_id("launch-status");
            let label = if embedded {
                format!("{} is running in this pane.", session.name)
            } else {
                format!("{} is running in a separate window.", session.name)
            };
            return div()
                .size_full()
                .flex()
                .justify_center()
                .items_center()
                .id(id.clone())
                .accessibility_id(id)
                .role(Role::Status)
                .aria_label(label.clone())
                .text_color(color("window.mutedText"))
                .when(!embedded, |status| status.child(label))
                .into_any_element();
        }
        div()
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .text_center()
            .text_color(color("window.mutedText"))
            .child(
                loading::artwork(
                    accessible_id("launch-status").into(),
                    px(80.),
                    cx.is_some_and(|cx| !cx.reduce_motion()),
                )
                .when(cx.is_some(), |status| {
                    status
                        .accessibility_id(accessible_id("launch-status"))
                        .role(Role::Status)
                        .aria_label(label)
                }),
            )
            .when_some(cx.and(session.progress.as_ref()), |pane, progress| {
                pane.child(launch_progress::accessibility(
                    &session.backend_id,
                    progress,
                ))
            })
            .when_some(cx.filter(|_| session.game.is_none()), |pane, cx| {
                let instance = self.instances.iter().find(|i| i.id == session.id);
                let buttons = [
                    (InstanceAction::Restart, "restart-launch", "Restart Launch"),
                    (InstanceAction::Stop, "cancel-launch", "Cancel Launch"),
                ]
                .map(|(action, key, label)| {
                    let id = session.id.clone();
                    let launch_id = session.backend_id.clone();
                    let environment = session.preparation.environment.is_some();
                    let enabled = if environment {
                        !session.launch_stop_pending() && !self.busy && self.dialog.is_none()
                    } else {
                        instance
                            .is_some_and(|instance| self.instance_action_enabled(instance, action))
                    };
                    button(key, label, enabled, Style::LaunchAction)
                        .on_workspace_action(cx, move |workspace, window, cx| {
                            if environment {
                                if workspace
                                    .sessions
                                    .iter()
                                    .any(|s| s.backend_id == launch_id && s.game.is_none())
                                {
                                    if action == InstanceAction::Restart {
                                        workspace.restart_game(
                                            launch_id.clone(),
                                            window.viewport_size(),
                                            cx,
                                        );
                                    } else {
                                        workspace.cancel_launch(launch_id.clone(), cx);
                                    }
                                }
                            } else if workspace.session_for(&id).is_some_and(|session| {
                                session.backend_id == launch_id && session.game.is_none()
                            }) {
                                workspace.request_game_stop(&id, action, window, cx);
                            }
                        })
                        .accessibility_id(accessible_id(key))
                });
                pane.child(div().flex().gap_2().children(buttons))
            })
            .into_any_element()
    }

    pub(super) fn library(&self, pane: u64, width: f32, cx: &Context<Self>) -> Stateful<Div> {
        let scroll = self
            .library_scrolls
            .borrow_mut()
            .entry(pane)
            .or_default()
            .clone();
        let grid = super::scrollbar::with_scrollbar(
            "library-scrollbar",
            &scroll,
            self.library_contents(pane, width, Some(cx))
                .overflow_y_scroll()
                .track_scroll(&scroll),
        );
        self.library_menu_target(pane, grid.size_full(), cx)
    }

    pub(super) fn library_preview(&self, pane: u64, width: f32, scale: f32) -> Div {
        let scroll = ScrollHandle::new();
        if let Some(source) = self.library_scrolls.borrow().get(&pane) {
            scroll.set_offset(source.offset() * scale);
        }
        let grid = super::scrollbar::with_preview_scrollbar(
            &scroll,
            scale,
            self.library_contents(pane, width, None)
                .overflow_hidden()
                .track_scroll(&scroll),
        );
        grid.size_full()
    }

    fn library_contents(&self, pane: u64, width: f32, cx: Option<&Context<Self>>) -> Stateful<Div> {
        let ready = self.library_ready();
        div()
            .id("instance-picker")
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .children(self.library_groups(pane, width, ready, cx))
    }

    fn instance_title_color(selected: bool) -> gpui::Rgba {
        color(if selected {
            "window.accentText"
        } else {
            "window.text"
        })
    }

    fn instance_title(name: SharedString) -> Div {
        div()
            .w_full()
            .min_w_0()
            .text_sm()
            .overflow_hidden()
            .whitespace_normal()
            .line_clamp(2)
            .map(|mut title| {
                title.text_style().text_overflow = Some(gpui::TextOverflow::Truncate("...".into()));
                title
            })
            .child(name)
    }

    fn card_title(name: SharedString, environment: bool) -> Div {
        if !environment {
            return Self::instance_title(name);
        }
        div()
            .w_full()
            .min_w_0()
            .flex()
            .items_start()
            .gap_1()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(pane_units(24.))
                    .child(
                        glyph("workflow", color("window.mutedText").into()).size(pane_units(14.)),
                    ),
            )
            .child(Self::instance_title(name).flex_1())
    }

    fn instance_card(
        &self,
        tile: Stateful<Div>,
        icon: Div,
        title: Div,
        selected: bool,
        ready: bool,
    ) -> Stateful<Div> {
        let artwork = self.instance_card_size.artwork();
        tile.w_full()
            .max_w(pane_units(instance_tile_width(artwork)))
            .self_start()
            .min_w_0()
            .flex_none()
            .flex()
            .flex_col()
            .items_start()
            .gap_1()
            .p(pane_units(INSTANCE_TILE_PADDING))
            .when(ready, |tile| tile.child(instance_hover_background()))
            .child(
                icon.w_full()
                    .max_w(pane_units(artwork))
                    .max_h(pane_units(artwork))
                    .aspect_square()
                    .flex_none()
                    .rounded(pane_units(INSTANCE_CORNER_RADIUS)),
            )
            .child(
                title
                    .max_w(pane_units(artwork))
                    .flex_none()
                    .when(selected, |label| {
                        label.text_color(Self::instance_title_color(selected))
                    }),
            )
    }

    fn instance_tile(
        &self,
        instance: &Instance,
        pane: u64,
        ready: bool,
        cx: Option<&Context<Self>>,
        keyboard_rows: &library_keyboard::CardRows,
    ) -> Stateful<Div> {
        let id = instance.id.clone();
        let tile_id = if self.tabs.has_split() {
            format!("pane/{pane}/instance/{id}")
        } else {
            format!("instance/{id}")
        };
        let name = SharedString::from(self.displayed_instance_name(instance).to_owned());
        let status = self.session_for(&id).map(|session| {
            if session.game.is_some() {
                "Running"
            } else {
                "Starting…"
            }
        });
        let anchor = Rc::new(Cell::new(Point::default()));
        let keyboard_anchor = anchor.clone();
        let selected = self.library_selection(pane) == Some(id.as_str());
        let icon = div().when(cx.is_some(), |icon| {
            icon.on_children_prepainted(move |bounds, _, _| {
                keyboard_anchor.set(bounds[0].bottom_left());
            })
        });
        let tile = self
            .instance_card(
                div().id(tile_id.clone()),
                icon.child(
                    library_thumbnail(
                        self.launcher.as_ref(),
                        self.displayed_icon_key(instance),
                        pane_units(INSTANCE_CORNER_RADIUS),
                    )
                    .size_full(),
                ),
                Self::instance_title(name.clone()),
                selected,
                cx.is_some() && ready,
            )
            .when_some(status, |tile, status| {
                tile.child(
                    div()
                        .text_xs()
                        .text_color(color("window.accentText"))
                        .child(status),
                )
            });
        let Some(cx) = cx else {
            return tile.when(!ready, |tile| {
                tile.opacity(crate::workspace::theme::DISABLED_OPACITY)
            });
        };
        let tile = tile
            .role(Role::Button)
            .accessibility_id(tile_id)
            .aria_selected(selected)
            .aria_label(name.clone())
            .when_some(status, |tile, status| tile.aria_description(status));
        if !ready {
            return disabled_control(tile.opacity(crate::workspace::theme::DISABLED_OPACITY));
        }
        let menu_id = id.clone();
        let keyboard_id = id.clone();
        let keyboard_anchor = anchor.clone();
        let a11y_id = id.clone();
        let workspace = cx.weak_entity();
        let card_id = library_keyboard::CardId::Instance(id.clone());
        let tile = groups::draggable_tile(
            tile,
            card_id.clone(),
            name.to_string(),
            self.displayed_icon_key(instance).to_owned(),
            selected,
            workspace.clone(),
        );
        self.keyboard_card(tile, pane, card_id, keyboard_rows, cx)
            .cursor_pointer()
            .on_hover(cx.listener(|_, _: &bool, _, cx| cx.notify()))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if matches!(
                    event,
                    ClickEvent::Mouse(mouse)
                        if mouse.down.modifiers.control || mouse.up.modifiers.control
                ) {
                    this.show_instance_menu(pane, &id, event.position(), window, cx);
                } else if event.click_count() == 2 && this.edit_instance_on_double_click {
                    if this.select_library_instance(pane, &id, cx) {
                        this.run_instance_action(
                            &id,
                            super::instance_actions::InstanceAction::Edit,
                            window,
                            cx,
                        );
                    }
                } else if event.is_keyboard() || event.click_count() == 2 {
                    this.activate_instance(pane, &id, window, cx);
                } else {
                    this.select_library_instance(pane, &id, cx);
                }
            }))
            .on_aux_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.is_right_click() {
                    cx.stop_propagation();
                    this.show_instance_menu(pane, &menu_id, event.position(), window, cx);
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if !event.is_held
                    && key.key == "f10"
                    && key.modifiers.shift
                    && !key.modifiers.control
                    && !key.modifiers.alt
                    && !key.modifiers.platform
                {
                    this.show_instance_menu(pane, &keyboard_id, keyboard_anchor.get(), window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_a11y_action(AccessibleAction::Click, {
                let workspace = workspace.clone();
                let id = a11y_id.clone();
                move |_, _, cx| {
                    let _ = workspace
                        .update(cx, |this, cx| this.select_library_instance(pane, &id, cx));
                }
            })
            .on_a11y_action(AccessibleAction::ShowContextMenu, move |_, window, cx| {
                let _ = workspace.update(cx, |this, cx| {
                    this.show_instance_menu(pane, &a11y_id, anchor.get(), window, cx);
                });
            })
    }

    fn keyboard_card(
        &self,
        tile: Stateful<Div>,
        pane: u64,
        card_id: library_keyboard::CardId,
        keyboard_rows: &library_keyboard::CardRows,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let focus = self.library_card_focus(pane, &card_id, cx);
        let keyboard_rows = keyboard_rows.clone();
        tile.track_focus(&focus)
            .aria_keyshortcuts("ArrowLeft ArrowRight ArrowUp ArrowDown Home End Shift+F10")
            .focus_visible(|tile| tile.underline().text_color(color("window.accentText")))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if !key.modifiers.modified()
                    && matches!(
                        key.key.as_str(),
                        "left" | "right" | "up" | "down" | "home" | "end"
                    )
                    && this.dialog.is_none()
                    && this.palette.is_none()
                    && !this.busy
                {
                    this.move_library_selection(
                        pane,
                        &card_id,
                        &key.key,
                        &keyboard_rows,
                        window,
                        cx,
                    );
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
    }

    fn activate_instance(&mut self, pane: u64, id: &str, window: &Window, cx: &mut Context<Self>) {
        if self.select_library_instance(pane, id, cx) {
            self.launch_target(id, None, Some(pane), window.viewport_size(), cx);
        }
    }

    fn show_instance_menu(
        &mut self,
        pane: u64,
        id: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.dialog.is_some() || self.palette.is_some() {
            return;
        }
        if !self.select_library_instance(pane, id, cx) {
            return;
        }
        self.show_instance_context_menu(pane, id, at, window, cx);
    }

    fn icon_strip(
        &self,
        current_icon: &str,
        enabled: bool,
        cx: &Context<Self>,
        activate: impl Fn(&mut Self, &str, &mut Context<Self>) + Clone + 'static,
    ) -> Div {
        let prefix = match self.dialog {
            Some(Dialog::Copy(_)) => "copy-icon-built-in",
            Some(Dialog::Shortcut(_)) => "shortcut-icon-built-in",
            _ => "instance-icon-built-in",
        };
        let has_custom = self
            .launcher
            .as_ref()
            .is_some_and(|store| store.custom_icons.contains_key(current_icon));
        let selected_key = if !has_custom && crate::icons::gradient_label(current_icon).is_none() {
            "grass"
        } else {
            current_icon
        };
        let choices = std::iter::once(("grass", super::preferences::translate("Sheep · Default")))
            .chain(
                crate::icons::GRADIENTS
                    .iter()
                    .map(|(key, label, _)| (*key, SharedString::from(*label))),
            );
        let tiles = choices.enumerate().map(|(index, (key, label))| {
            if let Some(Dialog::Icon(picker)) = &self.dialog
                && selected_key == key
            {
                instance_icons::reveal_initial_icon(&picker.built_in_scroll, index);
            }
            let id = format!("{prefix}/{key}");
            let selected = selected_key == key;
            let can_apply = enabled && current_icon != key;
            let tile = div()
                .id(id.clone())
                .accessibility_id(id)
                .role(Role::Button)
                .aria_label(if selected {
                    format!("{label}, selected").into()
                } else {
                    label
                })
                .aria_selected(selected)
                .flex_none()
                .flex()
                .size(px(ICON_PICKER_TILE_SIZE))
                .items_center()
                .justify_center()
                .rounded(px(10.))
                .border_1()
                .border_color(if selected {
                    color("window.accent")
                } else {
                    gpui::transparent_black().into()
                })
                .when(selected, |tile| tile.bg(color("sidebar.selection")))
                .when(can_apply, |tile| {
                    tile.hover(|style| style.bg(color("window.hover")))
                })
                .child(library_icon(None, key).size(px(ICON_PICKER_PREVIEW_SIZE)));
            if !can_apply {
                return disabled_control(tile);
            }
            let activate = activate.clone();
            workspace_button_action(tile, cx, move |this, _, cx| activate(this, key, cx))
        });
        if let Some(Dialog::Icon(picker)) = &self.dialog {
            return instance_icons::icon_picker_row(
                &picker.built_in_scroll,
                "general-instance-icon-strip",
                "instance-icon-built-in-scrollbar",
                "Default instance icons",
                tiles.collect(),
                enabled,
            );
        }
        general_group().child(
            div()
                .id("general-instance-icon-strip")
                .w_full()
                .min_w_0()
                .flex()
                .flex_wrap()
                .gap_2()
                .p_2()
                .children(tiles),
        )
    }

    pub(in crate::workspace) fn deletion_failure_notice(name: &str) -> Stateful<Div> {
        let message = format!(
            "The system Trash could not accept “{name}”. Permanently deleting the instance and its worlds, mods, and settings cannot be undone."
        );
        div()
            .id("delete-fallback-status")
            .accessibility_id("delete-fallback-status")
            .role(Role::Alert)
            .aria_label(message.clone())
            .a11y_synthetic_children(|tree| tree.parent_node().set_live(accesskit::Live::Assertive))
            .child(message)
    }

    pub(in crate::workspace) fn quick_memory_field(
        &self,
        input: &gpui::Entity<super::TextInput>,
        (id, label): (&'static str, &'static str),
        cx: &Context<Self>,
    ) -> AnyElement {
        if !self.busy {
            return input.clone().into_any_element();
        }
        let value = input.read(cx).value().to_owned();
        disabled_control(
            div()
                .id(id)
                .accessibility_id(id)
                .role(Role::TextInput)
                .aria_label(label)
                .aria_value(value.clone())
                .truncate()
                .child(value),
        )
        .into_any_element()
    }

    pub(in crate::workspace) fn quick_memory_toggle(
        &self,
        row: Stateful<Div>,
        checked: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let row = row
            .accessibility_id("quick-memory-override")
            .role(Role::CheckBox)
            .aria_label(super::preferences::translate("Override Java memory"))
            .aria_toggled(if checked {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            });
        if self.busy {
            return disabled_control(row);
        }
        workspace_button_action(row, cx, |this, window, cx| {
            if !this.busy
                && let Some(Dialog::Edit {
                    minimum,
                    override_memory,
                    ..
                }) = &mut this.dialog
            {
                *override_memory = !*override_memory;
                this.dialog_error = None;
                if *override_memory {
                    window.focus(&minimum.read(cx).focus_handle(), cx);
                } else if let Some(focus) = this.palette_focus(cx) {
                    window.focus(&focus, cx);
                } else {
                    window.focus(&this.focus, cx);
                }
                cx.notify();
            }
        })
    }

    pub(super) fn dialog(&self, dialog: &Dialog, cx: &Context<Self>) -> AnyElement {
        let ready = !self.busy;
        let shortcut_dialog = matches!(dialog, Dialog::Shortcut(_));
        let quick_memory = matches!(dialog, Dialog::Edit { .. });
        let resource_target_dialog = matches!(dialog, Dialog::ResourceTarget(_));
        let destructive_dialog = matches!(dialog, Dialog::Remove { .. } | Dialog::StopGame { .. });
        let fallback_dialog = matches!(
            dialog,
            Dialog::Remove {
                permanent_token: Some(_),
                ..
            }
        );
        let download_failure = matches!(dialog, Dialog::DownloadFailure(_));
        let profiler_dialog = matches!(dialog, Dialog::Profiler(_));
        let demo_dialog = matches!(dialog, Dialog::DemoLaunch { .. });
        let flat_launch_dialog =
            profiler_dialog || demo_dialog || matches!(dialog, Dialog::OfflineLaunch { .. });
        let account_dialog = matches!(
            dialog,
            Dialog::LaunchAccount(_) | Dialog::OfflineLaunch { .. } | Dialog::LaunchRecovery { .. }
        );
        let icon_dialog = matches!(dialog, Dialog::Icon(_));
        let export_dialog = matches!(dialog, Dialog::Export(_));
        let create_group = matches!(dialog, Dialog::CreateGroup { .. });
        let memory_warning = matches!(dialog, Dialog::MemoryPressure(_));
        let show_footer_border = !memory_warning
            && !create_group
            && !flat_launch_dialog
            && !download_failure
            && !export_dialog
            && !icon_dialog
            && !matches!(dialog, Dialog::RemoveGroup { .. });
        let form_dialog = match dialog {
            Dialog::DeleteEnvironment { .. } => {
                Some(("environment-delete-error", "environment-delete-working"))
            }
            Dialog::RenameEnvironment { .. } => {
                Some(("environment-rename-error", "environment-rename-working"))
            }
            Dialog::Copy(_) => Some(("copy-instance-error", "copy-instance-working")),
            Dialog::CreateGroup { .. } => Some(("new-group-error", "new-group-working")),
            Dialog::RenameGroup { .. } => Some(("rename-group-error", "rename-group-working")),
            Dialog::RemoveGroup { .. } => Some(("remove-group-error", "remove-group-working")),
            _ => None,
        };
        let use_accessible_actions = form_dialog.is_some()
            || quick_memory
            || matches!(
                dialog,
                Dialog::LauncherError { .. } | Dialog::MemoryPressure(_)
            )
            || shortcut_dialog
            || destructive_dialog
            || account_dialog
            || demo_dialog
            || profiler_dialog
            || icon_dialog
            || resource_target_dialog
            || export_dialog
            || download_failure;
        let (title, body, confirm): (&str, AnyElement, Option<(&str, bool, bool)>) = match dialog {
            Dialog::LauncherError { message, retry, .. } => (
                "Launcher Error",
                div().id("launcher-error").accessibility_id("launcher-error")
                    .role(Role::Alert).aria_label(message.clone())
                    .a11y_synthetic_children(|tree| tree.parent_node().set_live(accesskit::Live::Assertive))
                    .min_h_0().overflow_y_scroll().p_4().child(message.clone()).into_any_element(),
                retry.then_some(("Retry", ready, false)),
            ),
            Dialog::MemoryPressure(prompt) => (
                "High memory pressure",
                div().id("launch-memory-message").accessibility_id("launch-memory-message")
                    .role(Role::Alert).aria_label(prompt.message.clone())
                    .a11y_synthetic_children(|tree| tree.parent_node().set_live(accesskit::Live::Assertive))
                    .min_h_0().overflow_y_scroll().p_4().child(prompt.message.clone()).into_any_element(),
                Some(("Continue", ready, false)),
            ),
            Dialog::DownloadFailure(failure) => (
                "Network Error",
                self.download_failure_body(failure, cx).into_any_element(),
                failure.prompt.as_ref().map(|_| ("Retry", ready, false)),
            ),
            Dialog::RenameTab { .. } => unreachable!("tab names are edited inside the palette"),
            Dialog::Add { .. } => unreachable!("creation uses its own window or the palette"),
            Dialog::Icon(picker) => (
                "Change Icon",
                form()
                    .child(section_title("Instance icon"))
                    .child(self.icon_strip(
                        &picker.selected,
                        ready && !picker.loading && !picker.instance.locked && self.session_for(&picker.instance.id).is_none(),
                        cx,
                        Self::select_instance_icon,
                    ))
                    .child(self.custom_instance_icons(picker, cx))
                    .into_any_element(),
                None,
            ),
            Dialog::Edit { instance, minimum, maximum, override_memory } => {
                (
                    "Java Memory",
                    form()
                        .child(section_title(instance.name.clone()))
                        .child(self.quick_memory_toggle(
                            toggle("quick-memory-override","Override Java memory",*override_memory,ready).visual(),
                            *override_memory, cx))
                        .when(*override_memory, |form| form.child(
                            div().flex().gap_3()
                                .child(field("Minimum (MiB)", self.quick_memory_field(minimum,super::QUICK_MEMORY_MIN,cx)))
                                .child(field("Maximum (MiB)", self.quick_memory_field(maximum,super::QUICK_MEMORY_MAX,cx))),
                        ))
                        .into_any_element(),
                    Some(("Save Memory", ready, false)),
                )
            }
            Dialog::Copy(copy) => (
                "Copy Instance",
                form()
                    .child(field("Name", copy.name.clone()))
                    .child(self.copy_body(copy, cx))
                    .into_any_element(),
                Some(("Copy Instance", ready && copy.ready(cx), false)),
            ),
            Dialog::Export(export) => (
                "Export Instance",
                self.export_body(export, cx).into_any_element(),
                Some((if export.format == "modrinth" { "Save .mrpack…" } else { "Save ZIP…" }, ready, false)),
            ),
            Dialog::Shortcut(shortcut) => (
                "Create Shortcut",
                form()
                    .when(shortcut.created.is_none(), |body| {
                        body.child(field("Shortcut name", shortcut.name.clone()))
                    })
                    .child(self.shortcut_body(shortcut, cx))
                    .into_any_element(),
                shortcut.created.is_none().then(|| ("Create Shortcut", ready && shortcut.ready(cx), false)),
            ),
            Dialog::OfflineLaunch { name, allow_invalid, rejected_name, .. }
            | Dialog::DemoLaunch { name, allow_invalid, rejected_name, .. } => {
                let (title, id) = if demo_dialog {
                    ("Launch Demo", "launch-demo-allow-invalid")
                } else {
                    ("Launch Offline", "launch-offline-allow-invalid")
                };
                let value = name.read(cx).value();
                let warn = !*allow_invalid && rejected_name.as_deref() == Some(value);
                let hint = super::preferences::translate("Invalid usernames may prevent you from joining servers or opening singleplayer worlds.");
                (
                    title,
                    form()
                        .child(field_with_status("Player name", name.clone(), warn.then_some((
                            if demo_dialog { "launch-demo-invalid-name" } else { "launch-offline-invalid-name" },
                            "Invalid username",
                        ))))
                        .child(copy::option_row(
                            id,
                            super::preferences::translate("Allow invalid usernames"),
                            *allow_invalid,
                            false,
                        ).map(|row| {
                            if !ready {
                                return disabled_control(row);
                            }
                            let row = super::account_window::hint_below(row.aria_description(hint.clone()), hint);
                            workspace_button_action(row, cx, |this, _, cx| {
                                if let Some(Dialog::OfflineLaunch { allow_invalid, rejected_name, .. }
                                    | Dialog::DemoLaunch { allow_invalid, rejected_name, .. }) = &mut this.dialog {
                                    *allow_invalid = !*allow_invalid;
                                    *rejected_name = None;
                                    cx.notify();
                                }
                            })
                        }))
                        .into_any_element(),
                    Some((title, ready && !value.is_empty(), false)),
                )
            }
            Dialog::LaunchRecovery { recovery, reason, .. } => {
                let reauth = matches!(recovery, crate::backend::AccountRecovery::Reauthenticate { .. });
                (if reauth { "Sign in again" } else { "Microsoft sign-in required" },
                 form().child(reason.clone()).child(super::preferences::translate(if reauth {
                     "Sign in with the same Microsoft account, then launch again."
                 } else { "Sign in with an account that owns Minecraft: Java Edition, then launch again." })).into_any_element(),
                 Some((if reauth { "Reauthenticate" } else { "Sign In" }, ready, false)))
            }
            Dialog::LaunchAccount(account) => (
                "Choose Minecraft Account",
                self.launch_account_body(account, cx).into_any_element(),
                Some(("Launch", ready && account.ready(self), false)),
            ),
            Dialog::ResourceTarget(target) => (
                if !target.installed && matches!(target.result, Some(Ok(_))) {
                    "Choose an instance"
                } else {
                    "Import Resource"
                },
                self.resource_target_body(target, cx).into_any_element(),
                (!target.installed && !matches!(target.result, Some(Err(_))))
                    .then(|| ("Import", ready && target.chosen(cx).is_some(), false)),
            ),
            Dialog::Profiler(profiler) => (
                "Launch Profiler",
                self.profiler_choice_body(profiler, cx).into_any_element(),
                Some(("Apply", ready && profiler.ready(), false)),
            ),
            Dialog::StopGame { name, restart: Some(_), .. } => (
                "Force Restart Minecraft?",
                form()
                    .child(format!("Force stopping “{name}” can corrupt world data and lose unsaved progress. Sheep will launch the instance again after it stops."))
                    .into_any_element(),
                Some(("Force Restart", ready, true)),
            ),
            Dialog::StopGame { name, .. } => (
                "Force Stop Minecraft?",
                form()
                    .child(format!("Force stopping “{name}” can corrupt world data and lose unsaved progress. Only do this if Minecraft is unresponsive."))
                    .into_any_element(),
                Some(("Force Stop", ready, true)),
            ),
            Dialog::Remove { instance, permanent_token: Some(_) } => (
                "Permanently Delete Instance",
                Self::deletion_failure_notice(&instance.name).into_any_element(),
                Some(("Permanently Delete", ready, true)),
            ),
            Dialog::Remove { instance, .. } => (
                "Remove Instance",
                form()
                    .child(format!("Move “{}” and its worlds, mods, and settings to the system Trash?", instance.name))
                    .into_any_element(),
                Some(("Move to Trash", ready, true)),
            ),
            Dialog::CreateGroup { name } => (
                "Create Group",
                form().child(field("Group name", name.clone())).into_any_element(),
                Some(("Create Group", ready && !name.read(cx).value().trim().is_empty(), false)),
            ),
            Dialog::RenameEnvironment { name, .. } => (
                "Rename Environment",
                form().child(field("Environment name", name.clone())).into_any_element(),
                Some(("Rename", ready && !name.read(cx).value().trim().is_empty(), false)),
            ),
            Dialog::DeleteEnvironment{target}=>(
                "Delete Environment",
                form().child(format!("Delete “{}”?", target.environment().name)).child(super::preferences::translate("Player files will be kept.")).into_any_element(),
                Some(("Delete",ready,true)),
            ),
            Dialog::RenameGroup { name, .. } => (
                "Rename Group",
                form().child(field("Group name", name.clone())).into_any_element(),
                Some(("Rename Group", ready && !name.read(cx).value().trim().is_empty(), false)),
            ),
            Dialog::RemoveGroup { name } => (
                "Remove Group",
                form()
                    .child(format!("Remove the group “{name}”?"))
                    .child(super::preferences::translate("Instances and environments in this group will move to Ungrouped. Their files and settings will be kept."))
                    .into_any_element(),
                Some(("Remove Group", ready, true)),
            ),
        };

        let (body_error, footer_error) = if form_dialog.is_some()
            || quick_memory
            || shortcut_dialog
            || account_dialog
            || demo_dialog
            || profiler_dialog
            || icon_dialog
            || matches!(dialog, Dialog::Remove { .. })
            || resource_target_dialog
            || export_dialog
        {
            (
                None,
                self.dialog_error.as_deref().or_else(|| match dialog {
                    Dialog::LaunchAccount(account) => account.issue(self),
                    _ => None,
                }),
            )
        } else {
            (self.dialog_error.as_deref(), None)
        };
        let (close_id, submit_id) = match dialog {
            Dialog::DeleteEnvironment { .. } => {
                ("environment-delete-cancel", "environment-delete-confirm")
            }
            Dialog::RenameEnvironment { .. } => {
                ("environment-rename-cancel", "environment-rename-confirm")
            }
            Dialog::Edit { .. } => ("quick-memory-cancel", "quick-memory-submit"),
            Dialog::MemoryPressure(_) => ("launch-memory-cancel", "launch-memory-continue"),
            Dialog::LauncherError { .. } => ("launcher-error-close", "refresh-library"),
            Dialog::Copy(_) => ("copy-instance-cancel", "copy-instance-submit"),
            Dialog::CreateGroup { .. } => ("new-group-cancel", "new-group-submit"),
            Dialog::RenameGroup { .. } => ("rename-group-cancel", "rename-group-submit"),
            Dialog::RemoveGroup { .. } => ("remove-group-cancel", "remove-group-submit"),
            Dialog::Shortcut(_) => ("shortcut-close", "shortcut-submit"),
            Dialog::ResourceTarget(_) => ("resource-target-cancel", "resource-target-submit"),
            Dialog::Export(_) => ("export-instance-cancel", "export-instance-confirm"),
            Dialog::DownloadFailure(_) => {
                ("launch-download-failure-close", "launch-download-retry")
            }
            Dialog::Icon(_) => ("instance-icon-done", "confirm-dialog"),
            Dialog::OfflineLaunch { .. } => ("launch-offline-cancel", "launch-offline-submit"),
            Dialog::DemoLaunch { .. } => ("launch-demo-cancel", "launch-demo-submit"),
            Dialog::LaunchRecovery { .. } => ("launch-recovery-cancel", "launch-recovery-submit"),
            Dialog::LaunchAccount(_) => ("launch-account-cancel", "launch-account-submit"),
            Dialog::Profiler(_) => ("instance-profiler-cancel", "instance-profiler-apply"),
            Dialog::StopGame {
                restart: Some(_), ..
            } => ("restart-game-cancel", "restart-game-confirm"),
            Dialog::StopGame { .. } => ("stop-game-cancel", "stop-game-confirm"),
            Dialog::Remove {
                permanent_token: Some(_),
                ..
            } => ("delete-fallback-cancel", "delete-fallback-confirm"),
            Dialog::Remove { .. } => ("delete-instance-cancel", "delete-instance-confirm"),
            _ => ("close-dialog", "confirm-dialog"),
        };
        let accessible_dialog = match dialog {
            Dialog::DeleteEnvironment { .. } => {
                Some(("environment-delete-dialog", title.to_owned()))
            }
            Dialog::RenameEnvironment { .. } => {
                Some(("environment-rename-dialog", title.to_owned()))
            }
            Dialog::Edit { instance, .. } => {
                Some(("quick-memory-dialog", format!("{title}: {}", instance.name)))
            }
            Dialog::MemoryPressure(_) => Some(("launch-memory-dialog", title.to_owned())),
            Dialog::LauncherError { .. } => Some(("launcher-error-dialog", title.to_owned())),
            Dialog::Copy(copy) => Some((
                "copy-instance-dialog",
                format!("{title}: {}", copy.source.name),
            )),
            Dialog::CreateGroup { .. } => Some(("new-group-dialog", title.to_owned())),
            Dialog::RenameGroup { .. } => Some(("rename-group-dialog", title.to_owned())),
            Dialog::RemoveGroup { .. } => Some(("remove-group-dialog", title.to_owned())),
            Dialog::Shortcut(_) => Some(("shortcut-dialog", title.to_owned())),
            Dialog::ResourceTarget(_) => Some(("resource-target-dialog", title.to_owned())),
            Dialog::DownloadFailure(_) => Some((
                "launch-download-failure-dialog",
                super::preferences::translate(title).to_string(),
            )),
            Dialog::Export(export) => Some((
                "export-instance-dialog",
                format!("{title}: {}", export.name),
            )),
            Dialog::Icon(_) => Some(("instance-icon-dialog", title.to_owned())),
            Dialog::Profiler(_) => Some(("instance-profiler-dialog", title.to_owned())),
            Dialog::OfflineLaunch { .. } => Some(("launch-offline-dialog", title.to_owned())),
            Dialog::DemoLaunch { .. } => Some(("launch-demo-dialog", title.to_owned())),
            Dialog::LaunchRecovery { reason, .. } => {
                Some(("launch-recovery-dialog", format!("{title}: {reason}")))
            }
            Dialog::LaunchAccount(account) => Some((
                "launch-account-dialog",
                format!("{title}: {}", account.instance_name),
            )),
            Dialog::StopGame { name, restart, .. } => Some((
                if restart.is_some() {
                    "restart-game-dialog"
                } else {
                    "stop-game-dialog"
                },
                format!("{title} {name}. Unsaved progress and world data may be lost."),
            )),
            Dialog::Remove {
                instance,
                permanent_token,
            } => Some((
                if permanent_token.is_some() {
                    "delete-fallback-dialog"
                } else {
                    "delete-instance-dialog"
                },
                format!("{title}: {}", instance.name),
            )),
            _ => None,
        };
        let footer_button_width = if export_dialog {
            Some(px(144.))
        } else if resource_target_dialog {
            Some(px(96.))
        } else {
            None
        };
        let body = div()
            .id("dialog-body")
            .flex_1()
            .min_h_0()
            .px_4()
            .py_3()
            .overflow_y_scroll()
            .child(body)
            .when_some(body_error, |body, error| body.child(error_box(error)))
            .into_any_element();

        div()
            .absolute()
            .size_full()
            .top_0()
            .left_0()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .occlude()
            .child(
                div()
                    .id(if demo_dialog {
                        "launch-demo-dialog"
                    } else {
                        "workspace-dialog-card"
                    })
                    .when_some(accessible_dialog, |card, (id, label)| {
                        card.accessibility_id(id)
                            .role(Role::Dialog)
                            .aria_label(label)
                            .a11y_synthetic_children(|tree| tree.parent_node().set_modal())
                    })
                    .when_some(
                        match dialog {
                            Dialog::LaunchAccount(account) => Some(&account.focus),
                            Dialog::Profiler(profiler) => Some(&profiler.focus),
                            Dialog::LaunchRecovery { focus, .. }
                            | Dialog::LauncherError { focus, .. } => Some(focus),
                            Dialog::Icon(picker) => Some(&picker.focus),
                            Dialog::Export(export) => Some(&export.focus),
                            Dialog::MemoryPressure(prompt) => Some(&prompt.focus),
                            Dialog::DownloadFailure(failure) => Some(&failure.focus),
                            _ => None,
                        },
                        |card, focus| card.track_focus(focus),
                    )
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .max_h_full()
                    .w_full()
                    .max_w(px(match dialog {
                        Dialog::ResourceTarget(_) => 600.,
                        Dialog::DownloadFailure(_) => 720.,
                        Dialog::Icon(_) => ICON_PICKER_WIDTH,
                        Dialog::Export(_) => 640.,
                        _ if flat_launch_dialog => 360.,
                        _ => 480.,
                    }))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(color("window.border"))
                    .bg(color("window.surface"))
                    .when(!flat_launch_dialog && theme::shadows(), |dialog| {
                        dialog.shadow_lg()
                    })
                    .child(
                        div()
                            .flex_none()
                            .px_4()
                            .py_3()
                            .border_b_1()
                            .border_color(color("window.border"))
                            .child(match dialog {
                                Dialog::Export(export) => {
                                    section_title(format!("{title} — {}", export.name)).truncate()
                                }
                                _ => section_title(title),
                            }),
                    )
                    .child(body)
                    .when_some(
                        footer_error.filter(|_| form_dialog.is_none()),
                        |card, error| {
                            let id = if quick_memory {
                                "quick-memory-error"
                            } else if fallback_dialog {
                                "delete-fallback-error"
                            } else if matches!(dialog, Dialog::Remove { .. }) {
                                "delete-instance-error"
                            } else if icon_dialog {
                                "instance-icon-error"
                            } else if account_dialog {
                                "launch-account-error"
                            } else if profiler_dialog {
                                "instance-profiler-error"
                            } else if demo_dialog {
                                "launch-demo-error"
                            } else if resource_target_dialog {
                                "resource-target-error"
                            } else if export_dialog {
                                "export-instance-error"
                            } else {
                                "shortcut-error"
                            };
                            card.child(dialog_alert(error_box(error), id, error))
                        },
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .px_4()
                            .py_3()
                            .when(show_footer_border, |footer| {
                                footer.border_t_1().border_color(color("window.border"))
                            })
                            .when_some(form_dialog.zip(footer_error), |footer, ((id, _), error)| {
                                footer.child(
                                    dialog_alert(div().child(error.to_owned()), id, error)
                                        .flex_1()
                                        .min_w_0()
                                        .max_h(pane_units(30.))
                                        .overflow_y_scroll()
                                        .text_size(pane_units(12.))
                                        .line_height(pane_units(15.))
                                        .text_color(color("window.danger")),
                                )
                            })
                            .when(!ready, |footer| {
                                let status = match dialog {
                                    Dialog::Export(export) => export.status(),
                                    _ => "Working…",
                                };
                                let status = super::preferences::translate(status);
                                footer.child(
                                    div()
                                        .mr_auto()
                                        .text_color(color("window.mutedText"))
                                        .id("dialog-working-status")
                                        .when_some(form_dialog, |status, (_, id)| {
                                            status
                                                .accessibility_id(id)
                                                .role(Role::Status)
                                                .aria_label(super::preferences::translate(
                                                    "Working…",
                                                ))
                                        })
                                        .when(quick_memory, |status| {
                                            status
                                                .accessibility_id("quick-memory-working")
                                                .role(Role::Status)
                                                .aria_label(super::preferences::translate(
                                                    "Working…",
                                                ))
                                        })
                                        .when(fallback_dialog, |status| {
                                            status
                                                .accessibility_id("delete-fallback-working")
                                                .role(Role::Status)
                                                .aria_label(super::preferences::translate(
                                                    "Working…",
                                                ))
                                        })
                                        .when(resource_target_dialog, |status| {
                                            status
                                                .accessibility_id("resource-target-progress")
                                                .role(Role::Status)
                                                .aria_label("Importing resource…")
                                        })
                                        .when(export_dialog, |element| {
                                            element
                                                .accessibility_id("export-instance-status")
                                                .role(Role::Status)
                                                .aria_label(status.clone())
                                        })
                                        .child(status),
                                )
                            })
                            .when_some(
                                match dialog {
                                    Dialog::DownloadFailure(failure) => Some(failure),
                                    _ => None,
                                },
                                |footer, failure| {
                                    footer.child(self.download_failure_actions(failure, cx))
                                },
                            )
                            .child({
                                let label = if download_failure && confirm.is_some() {
                                    "Abort"
                                } else if confirm.is_some() {
                                    "Cancel"
                                } else {
                                    "Done"
                                };
                                let can_close = ready
                                    && !matches!(dialog, Dialog::Icon(picker) if picker.loading);
                                let mut close = control(close_id, label, can_close);
                                if let Some(width) = footer_button_width
                                    && confirm.is_some()
                                {
                                    close.element = close.element.w(width);
                                }
                                if icon_dialog {
                                    close.on_workspace_action(cx, |this, _, cx| {
                                        this.finish_instance_icons(cx)
                                    })
                                } else if use_accessible_actions {
                                    close.on_workspace_action(cx, |this, _, cx| {
                                        this.close_dialog(cx)
                                    })
                                } else {
                                    close.on_click(
                                        cx.listener(|this, _, _, cx| this.close_dialog(cx)),
                                    )
                                }
                            })
                            .when_some(confirm, |footer, (label, enabled, danger)| {
                                let style = if danger {
                                    Style::Danger
                                } else {
                                    Style::Primary
                                };
                                let mut submit = button(submit_id, label, enabled, style);
                                if let Some(width) = footer_button_width {
                                    submit.element = submit.element.w(width);
                                }
                                footer.child(if flat_launch_dialog && !enabled {
                                    disabled_control(submit.element)
                                } else if fallback_dialog && enabled {
                                    permanent_delete_action(submit.element, cx)
                                } else if use_accessible_actions {
                                    submit.on_workspace_action(cx, |this, _, cx| {
                                        this.submit_dialog(cx)
                                    })
                                } else {
                                    submit.on_click(
                                        cx.listener(|this, _, _, cx| this.submit_dialog(cx)),
                                    )
                                })
                            }),
                    ),
            )
            .into_any_element()
    }
}

struct TabDrag {
    id: u64,
    label: TabLabel,
}

pub(super) fn tab_icon_preview(prefs: super::tab_icons::Preferences, layout: Layout) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .p_2()
        .rounded_md()
        .border_1()
        .border_color(color("controls.divider"))
        .bg(color("window.background"))
        .children(
            ["Library and game", "Game workspace"]
                .into_iter()
                .enumerate()
                .map(|(index, title)| {
                    let active = index == 0;
                    let library_art = || {
                        ImageSource::Custom(Arc::new(|window, _| {
                            let side = (super::tab_icons::SIDE as f32 * window.scale_factor())
                                .round() as u32;
                            Some(Ok(platform::dock_icon::trimmed_preview(side)))
                        }))
                    };
                    tab_pill(active, 1.)
                        .max_w_full()
                        .pr(TAB_PADDING)
                        .id(("tab-icon-preview", index))
                        .child(TabLabel {
                            title: super::preferences::translate(title),
                            pane: Tab::Library(index as u64),
                            front: (prefs.count > 0).then(|| {
                                if active {
                                    library_art()
                                } else {
                                    library_icon_source(None, "grass")
                                }
                            }),
                            front_grayscale: prefs.color.grayscale(active, true),
                            rear_grayscale: prefs.color.grayscale(active, false),
                            behind: [library_icon_source(None, "grass"), library_art()]
                                .into_iter()
                                .take(prefs.count.saturating_sub(1))
                                .collect(),
                            stack_upward: layout.is_vertical(),
                            animate_appearance: true,
                            ghost: false,
                            launching: false,
                        })
                }),
        )
}

pub(super) fn tab_pill(active: bool, chrome_opacity: f32) -> Div {
    div()
        .h(px(tab_motion::PILL_HEIGHT))
        .flex()
        .items_center()
        .gap_1()
        .pl(TAB_PADDING)
        .pr((TAB_BUTTON_SIZE - PANE_BUTTON_SIZE) / 2.)
        .rounded(px(number("tabs.borderRadius")))
        .border_1()
        .border_color(gpui::transparent_black())
        .when(active, |pill| {
            pill.bg(color("tabs.activeBackground").opacity(chrome_opacity))
                .border_color(color("tabs.activeBorder").opacity(chrome_opacity))
        })
        .text_color(
            color(if active {
                "tabs.activeText"
            } else {
                "tabs.inactiveText"
            })
            .opacity(chrome_opacity),
        )
        .text_size(px(number("typography.tabSize")))
}

const TAB_BUTTON_SIZE: Pixels = px(tab_motion::PILL_HEIGHT);
pub(super) const PANE_BUTTON_SIZE: Pixels = px(24.);

#[derive(Clone, Copy)]
pub(super) enum IconLocation {
    TabBar,
    CloseTab,
    Pane,
}

pub(super) fn icon_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: impl IntoElement,
    location: IconLocation,
    cx: &Context<Workspace>,
) -> Stateful<Div> {
    let id = id.into();
    let label = label.into();
    let bounds = Rc::new(Cell::new(gpui::Bounds::default()));
    let anchor = bounds.clone();
    div()
        .on_children_prepainted(move |children, _, _| anchor.set(children[0]))
        .id(id.clone())
        .role(Role::Button)
        .accessibility_id(id)
        .aria_label(label.clone())
        .cursor_pointer()
        .flex_none()
        .size(match location {
            IconLocation::TabBar => TAB_BUTTON_SIZE,
            IconLocation::CloseTab | IconLocation::Pane => PANE_BUTTON_SIZE,
        })
        .rounded_full()
        .text_color(color("window.mutedText"))
        .hover(|style| {
            style
                .bg(color("tabs.hoverBackground"))
                .text_color(color("tabs.activeText"))
        })
        .active(|style| style.bg(color("window.selection")))
        .focus_visible(|style| style.border_1().border_color(color("window.accent")))
        .tooltip(control_tooltip(label, bounds, location, cx))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.dismiss_control_tooltip();
                cx.stop_propagation();
            }),
        )
        .child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(glyph),
        )
}

pub(super) fn workspace_action(
    element: Stateful<Div>,
    activate: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + Clone + 'static,
    cx: &Context<Workspace>,
) -> Stateful<Div> {
    let click = activate.clone();
    let workspace = cx.entity().downgrade();
    element
        .focusable()
        .tab_stop(true)
        .on_click(cx.listener(move |this, _, window, cx| click(this, window, cx)))
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            let _ = workspace.update(cx, |this, cx| activate(this, window, cx));
        })
}

pub(in crate::workspace) fn permanent_delete_action(
    element: Stateful<Div>,
    cx: &Context<Workspace>,
) -> Stateful<Div> {
    let workspace = cx.weak_entity();
    element
        .focusable()
        .tab_stop(true)
        .focus_visible(|button| button.border_color(color("window.accent")))
        .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
            if !event.is_keyboard() && event.click_count() == 1 {
                this.submit_dialog(cx);
            }
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "space" && !event.keystroke.modifiers.modified() {
                if !event.is_held {
                    this.submit_dialog(cx);
                }
                window.prevent_default();
                cx.stop_propagation();
            }
        }))
        .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
            let _ = workspace.update(cx, |this, cx| this.submit_dialog(cx));
        })
}

pub(super) fn workspace_button_action(
    element: Stateful<Div>,
    cx: &Context<Workspace>,
    activate: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + Clone + 'static,
) -> Stateful<Div> {
    let keyboard = activate.clone();
    workspace_action(
        element
            .cursor_pointer()
            .focus_visible(|button| button.border_color(color("window.accent")))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if matches!(event.keystroke.key.as_str(), "space" | "enter")
                    && !event.keystroke.modifiers.modified()
                {
                    if !event.is_held {
                        keyboard(this, window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })),
        activate,
        cx,
    )
}

pub(in crate::workspace) fn disabled_control(element: Stateful<Div>) -> Stateful<Div> {
    element.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
}

fn icon_navigation(
    tile: Stateful<Div>,
    scroll: &ScrollHandle,
    index: usize,
    count: usize,
    first: usize,
    enabled: bool,
) -> Stateful<Div> {
    let scroll = scroll.clone();
    tile.on_key_down(move |event: &KeyDownEvent, window, cx| {
        if !enabled {
            return;
        }
        if event.keystroke.key == "tab" {
            if event.keystroke.modifiers.shift && index > 0 {
                scroll.scroll_to_item(first + index - 1);
            } else if !event.keystroke.modifiers.shift && index + 1 < count {
                scroll.scroll_to_item(first + index + 1);
            }
            return;
        }
        if event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "left" if index > 0 => {
                scroll.scroll_to_item(first + index - 1);
                window.focus_prev(cx);
            }
            "right" if index + 1 < count => {
                scroll.scroll_to_item(first + index + 1);
                window.focus_next(cx);
            }
            _ => return,
        }
        window.refresh();
        cx.stop_propagation();
    })
}

fn general_group() -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .rounded(px(12.0))
        .bg(color("controls.card"))
}

fn section_title(label: impl Into<SharedString>) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(pane_units(14.))
        .child(label.into())
}

fn form() -> Div {
    div().flex().flex_col().gap_3()
}

fn field(label: &'static str, element: impl IntoElement) -> Div {
    field_with_status(label, element, None)
}

fn field_with_status(
    label: &'static str,
    element: impl IntoElement,
    status: Option<(&'static str, &'static str)>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(super::preferences::translate(label))
                .when_some(status, |title, (id, message)| {
                    let message = super::preferences::translate(message);
                    title.flex().items_center().gap_2().child(
                        div()
                            .id(id)
                            .accessibility_id(id)
                            .role(Role::Status)
                            .aria_label(message.clone())
                            .text_xs()
                            .text_color(color("window.danger"))
                            .child(message),
                    )
                }),
        )
        .child(element)
}

fn error_box(error: &str) -> Div {
    div()
        .mx_2()
        .my_2()
        .p_2()
        .rounded(px(5.0))
        .border_1()
        .border_color(color("controls.dangerBorder"))
        .bg(color("controls.deletionBackground"))
        .text_color(color("window.danger"))
        .child(error.to_owned())
}

fn dialog_alert(container: Div, id: &'static str, error: &str) -> Stateful<Div> {
    container
        .id(id)
        .accessibility_id(id)
        .role(Role::Alert)
        .aria_label(error.to_owned())
        .a11y_synthetic_children(|tree| {
            tree.parent_node().set_live(accesskit::Live::Assertive);
        })
}

struct Button {
    element: Stateful<Div>,
    enabled: bool,
}

impl Button {
    fn new(element: Stateful<Div>, enabled: bool) -> Self {
        Self { element, enabled }
    }

    fn on_click(
        self,
        listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        if self.enabled {
            self.element.cursor_pointer().on_click(listener)
        } else {
            self.element
                .opacity(crate::workspace::theme::DISABLED_OPACITY)
        }
    }

    fn on_workspace_action(
        self,
        cx: &Context<Workspace>,
        activate: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + Clone + 'static,
    ) -> Stateful<Div> {
        if self.enabled {
            workspace_button_action(self.element, cx, activate)
        } else {
            self.visual()
        }
    }

    fn visual(self) -> Stateful<Div> {
        self.element.when(!self.enabled, |button| {
            button.opacity(crate::workspace::theme::DISABLED_OPACITY)
        })
    }
}

fn toggle(id: &'static str, label: &'static str, checked: bool, enabled: bool) -> Button {
    let element = div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .size(px(15.0))
                .rounded(px(3.0))
                .border_1()
                .border_color(color(if checked {
                    "window.accent"
                } else {
                    "window.border"
                }))
                .bg(color(if checked {
                    "window.accent"
                } else {
                    "window.surface"
                }))
                .when(checked, |toggle| {
                    toggle.child(glyph("check", color("controls.primaryText").into()).size(px(12.)))
                }),
        )
        .child(super::preferences::translate(label));
    Button::new(element, enabled)
}

use super::theme::ButtonStyle as Style;

fn control(id: impl Into<SharedString>, label: &'static str, enabled: bool) -> Button {
    button(id, label, enabled, Style::Control)
}

fn button(id: impl Into<SharedString>, label: &'static str, enabled: bool, style: Style) -> Button {
    let id = id.into();
    let element = match style {
        Style::Control | Style::LaunchAction => {
            super::editor::styled_button(id.clone(), label, enabled, style)
        }
        Style::Primary => super::editor::primary(id.clone(), label, enabled),
        Style::Danger => super::editor::styled_button(id.clone(), label, enabled, style)
            .bg(color("controls.dangerButton"))
            .text_color(color("window.danger"))
            .border_color(color("controls.dangerBorder")),
    }
    .accessibility_id(id)
    .when(!enabled, disabled_control);
    Button::new(element, enabled)
}

#[test]
fn launch_actions_register_hover_once() {
    for enabled in [true, false] {
        for (id, label) in [
            ("restart-launch", "Restart Launch"),
            ("cancel-launch", "Cancel Launch"),
        ] {
            let _ = button(id, label, enabled, Style::LaunchAction).visual();
        }
    }
}

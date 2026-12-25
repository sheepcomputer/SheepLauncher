use super::{
    creation_icon::{editable_icon_hover, editable_icon_marker},
    *,
};
use crate::workspace::editor::Page;
use crate::workspace::panes::{SidebarEdge, sidebar_seam_color};
use crate::workspace::{instance_actions::InstanceAction, preferences::translate, theme};
use InstanceAction::*;
use gpui::{Rgba, linear_color_stop, linear_gradient, relative};

mod customize;
use customize::SidebarComponent;
pub(super) use customize::SidebarComponentDrag;

const MIN_INSTANCE_SIDEBAR_WIDTH: f32 = 196.;
const LAUNCH_ARTWORK_OVERLAP: f32 = 0.10;
const SIDEBAR_ROW_GAP: f32 = 1.;
const SIDEBAR_DIVIDER_HEIGHT: f32 = 7.;

fn sidebar_background() -> Rgba {
    theme::preset_color("workspace.sidebar", "sidebar.background").alpha(1.)
}

fn library_sidebar_panel(compact: bool, seam: Option<Rgba>) -> Div {
    instance_panel()
        .when(compact, |panel| {
            panel.rounded_none().border_0().border_t(pane_units(1.))
        })
        .bg(theme::workspace_panel_color(sidebar_background()))
        .border_color(if compact {
            seam.unwrap_or(gpui::rgba(0))
        } else {
            theme::preset_color("workspace.sidebarBorder", "sidebar.border")
        })
}

impl Workspace {
    pub(in crate::workspace) fn sidebar_extent(width: f32) -> f32 {
        (width * 0.25)
            .round()
            .clamp(MIN_INSTANCE_SIDEBAR_WIDTH, 240.)
            .min((width - 160.).max(0.))
    }

    fn has_game_tab(&self) -> bool {
        self.tabs
            .tab_members(self.tabs.selected())
            .iter()
            .any(|tab| matches!(tab, Tab::Game(_)))
    }

    pub(in crate::workspace) fn sidebar_width(&self) -> f32 {
        self.pane_motion
            .sidebar_width()
            .unwrap_or_else(|| self.sidebar_width_for(self.pane_size[0]))
    }

    pub(super) fn advance_sidebar(&mut self, window: &Window) {
        let Some(previous) = self.pane_motion.sidebar_width() else {
            return;
        };
        let target = self.sidebar_width_for(self.pane_size[0]);
        let tab_id = self.tabs.tab_id(self.tabs.selected());
        self.pane_motion.advance_sidebar(
            tab_id,
            target,
            !self.instance_sidebar_fits(self.pane_size[0]) || macos::reduce_motion(),
        );
        if self.pane_motion.sidebar_width().is_some() {
            window.request_animation_frame();
        }
        if self.sidebar_width() != previous && self.has_game_tab() {
            self.update_game_placement();
        }
    }

    pub(in crate::workspace) fn instance_sidebar_on_left(&self) -> bool {
        self.toolbar.layout == Layout::Right
    }

    fn wants_instance_sidebar(&self) -> bool {
        if self.has_game_tab() {
            self.game_sidebar_open
        } else {
            !self.settings.instance_sidebar_hidden
        }
    }

    pub(in crate::workspace) fn instance_sidebar_fits(&self, width: f32) -> bool {
        !self.instance_sidebar_on_left() || right_instance_sidebar_fits(width)
    }

    pub(super) fn sidebar_width_for(&self, width: f32) -> f32 {
        if self.wants_instance_sidebar() && self.instance_sidebar_fits(width) {
            Self::sidebar_extent(width)
        } else {
            0.
        }
    }

    pub(in crate::workspace) fn content_size(&self) -> [f32; 2] {
        self.content_size_for(self.pane_size, self.sidebar_width())
    }

    pub(super) fn content_size_for(&self, [width, height]: [f32; 2], sidebar: f32) -> [f32; 2] {
        crate::workspace::panes::layout_size([width - sidebar, height], self.pane_appearance)
    }

    fn environment_selected(&self, pane: u64) -> bool {
        self.library_keyboard
            .borrow()
            .get(&pane)
            .is_some_and(|state| state.selected_environment.is_some())
    }

    pub(super) fn library_selection(&self, pane: u64) -> Option<&str> {
        if self.environment_selected(pane) {
            return None;
        }
        self.selected_instances
            .get(&pane)
            .map(String::as_str)
            .or_else(|| self.instances.first().map(|instance| instance.id.as_str()))
    }

    fn sidebar_player(&self) -> Option<&crate::workspace::Session> {
        self.selected_session()
            .filter(|session| session.preparation.environment.is_some())
    }

    pub(in crate::workspace) fn sidebar_instance(&self) -> Option<&Instance> {
        if let Some(player) = self.sidebar_player() {
            return self
                .instances
                .iter()
                .find(|instance| instance.uuid == player.uuid);
        }
        let id = match self.tabs.selected() {
            Tab::Library(pane) => self.library_selection(*pane)?,
            game => &self.pane_session(game)?.id,
        };
        self.instances.iter().find(|instance| instance.id == id)
    }

    pub(in crate::workspace) fn select_library_instance(
        &mut self,
        pane: u64,
        id: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.busy
            || self.dialog.is_some()
            || self.palette.is_some()
            || !self.instances.iter().any(|instance| instance.id == id)
            || !self.tabs.select(Tab::Library(pane))
        {
            return false;
        }
        if let Some(pending) = &mut self.sheep.creating
            && pending.preview.pane == pane
        {
            pending.auto_select = false;
        }
        if self.library_selection(pane) != Some(id) {
            self.sidebar_scroll.set_offset(Point::default());
        }
        if let Some(navigation) = self.library_keyboard.borrow_mut().get_mut(&pane) {
            navigation.preferred_column = None;
            navigation.selected_environment = None;
            navigation.reveal_environment = None;
        }
        self.selected_instances.insert(pane, id.to_owned());
        self.remember_instance(Some(id), cx);
        cx.notify();
        true
    }

    pub(in crate::workspace) fn remember_instance(
        &mut self,
        id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if self.settings.selected_instance.as_deref() != id {
            self.settings.selected_instance = id.map(str::to_owned);
            self.sheep.selection_dirty = true;
        }
        if self.sheep.selection_dirty {
            self.save_selection(cx);
        }
    }

    pub(in crate::workspace) fn save_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(store) = self.workspace_store() {
            match store.save_selected_instance(self.settings.selected_instance.as_deref()) {
                Ok(()) => self.sheep.selection_dirty = false,
                Err(error) => {
                    self.report_error(format!("Couldn’t save instance selection: {error}"), cx)
                }
            }
        }
    }

    pub(in crate::workspace) fn toggle_instance_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.dialog.is_some()
            || self.palette.is_some()
            || !self.instance_sidebar_fits(self.pane_size[0])
        {
            return;
        }
        self.dismiss_sidebar_customization(cx);
        if self.pane_motion.enabled(macos::reduce_motion())
            && let Some(tab_id) = self.tabs.tab_id(self.tabs.selected())
        {
            self.pane_motion.begin_sidebar(tab_id, self.sidebar_width());
        }
        if self.has_game_tab() {
            self.game_sidebar_open = !self.game_sidebar_open;
            self.publish_game_layout(false);
        } else {
            let hidden = !self.settings.instance_sidebar_hidden;
            self.settings.instance_sidebar_hidden = hidden;
            if let Some(launcher) = self.workspace_store()
                && let Err(error) = launcher.save_sidebar_hidden(hidden)
            {
                self.report_error(format!("Couldn’t save sidebar visibility: {error}"), cx);
            }
        }
        cx.notify();
    }

    pub(in crate::workspace) fn sidebar_toggle_info(&self) -> (&'static str, &'static str, bool) {
        let open = self.sidebar_width_for(self.pane_size[0]) > 0.;
        let fits = self.instance_sidebar_fits(self.pane_size[0]);
        let label = if !fits {
            "Instance Sidebar Needs More Space"
        } else if open {
            "Hide Instance Sidebar"
        } else {
            "Show Instance Sidebar"
        };
        let icon = if self.instance_sidebar_on_left() {
            "sidebar-left"
        } else {
            "sidebar-toggle"
        };
        (label, icon, fits)
    }

    pub(super) fn sidebar_toggle(&self, cx: &Context<Self>) -> Stateful<Div> {
        let (label, icon, fits) = self.sidebar_toggle_info();
        let open = self.sidebar_width_for(self.pane_size[0]) > 0.;
        let button = icon_button(
            "toggle-instance-sidebar",
            translate(label),
            inherited_glyph(icon).size(px(16.)),
            IconLocation::TabBar,
            cx,
        )
        .aria_expanded(open)
        .when(open, |button| button.text_color(color("window.accent")));
        if !fits {
            return disabled_control(button.cursor_default().opacity(theme::DISABLED_OPACITY));
        }
        workspace_action(button, |this, _, cx| this.toggle_instance_sidebar(cx), cx)
    }

    pub(super) fn instance_sidebar(
        &self,
        leading_chrome: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let width = self.sidebar_width();
        if width == 0. {
            return None;
        }
        let compact =
            self.pane_appearance.style == crate::workspace::pane_appearance::Style::Compact;
        let [edge, top] = crate::workspace::panes::frame_insets(self.pane_appearance);
        let sidebar_on_left = self.instance_sidebar_on_left();
        let (top_seam, bottom_seam) = if compact {
            let [width, height] = self.content_size();
            let layout = self.tabs.layout(width, height);
            let seam = |edge| {
                sidebar_seam_color(
                    edge,
                    &layout,
                    self.tabs.selected(),
                    sidebar_on_left,
                    self.pane_appearance,
                )
            };
            let bottom = if self.toolbar.layout == Layout::Below {
                seam(SidebarEdge::Bottom)
            } else {
                None
            };
            (seam(SidebarEdge::Top), bottom)
        } else {
            (None, None)
        };
        let seam_line = |color: Rgba| {
            div()
                .absolute()
                .left(px(if sidebar_on_left { 0. } else { -1. }))
                .right(px(if sidebar_on_left { -1. } else { 0. }))
                .h(pane_units(1.))
                .bg(color)
        };
        let extension = self.compact_frame_extension();
        let sliding = self.pane_motion.sidebar_width().is_some();
        let panel = library_sidebar_panel(compact, None)
            .map(|panel| {
                let inset = pane_units(edge);
                if sidebar_on_left {
                    panel.ml(inset)
                } else {
                    panel.mr(inset)
                }
            })
            .mt(pane_units(top))
            .mb(pane_units(edge + 1.))
            .when(extension > 0., |panel| {
                panel.mt(px(-extension)).pt(px(extension))
            })
            .when(leading_chrome, |panel| {
                panel.pt(px(extension + self.pane_chrome_height()
                    - top
                    - self.pane_chrome_top_inset()))
            });
        let panel = self.sidebar_panel(panel, Some(cx), 1.);
        let bounds = self.sidebar_bounds.clone();
        let anchor = bounds.clone();
        let owner = cx.weak_entity();
        let label = self.sidebar_instance().map_or_else(
            || translate("Instance Sidebar"),
            |instance| {
                let name = self
                    .sidebar_player()
                    .map_or(self.displayed_instance_name(instance), |player| {
                        player.name.as_str()
                    });
                format!("{} {}", translate("Selected instance:"), name).into()
            },
        );
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .h_full()
                .w(px(width))
                .when(sliding, |slot| {
                    slot.overflow_hidden()
                        .mt(px(-extension))
                        .pt(px(extension))
                        .when(sidebar_on_left, |slot| slot.items_end())
                })
                .child(
                    div()
                        .id("instance-sidebar")
                        .accessibility_id("instance-sidebar")
                        .role(Role::Group)
                        .aria_label(label)
                        .aria_expanded(self.sidebar_menu.is_some() || self.customizing_sidebar)
                        .capture_any_mouse_down(cx.listener(
                            |this, event: &gpui::MouseDownEvent, window, cx| {
                                if event.button == MouseButton::Right
                                    || (event.button == MouseButton::Left
                                        && event.modifiers.control)
                                {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    this.open_sidebar_context_menu(event.position, cx);
                                }
                            },
                        ))
                        .on_a11y_action(AccessibleAction::ShowContextMenu, move |_, _, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                this.open_sidebar_context_menu(anchor.get().origin, cx)
                            });
                        })
                        .on_drop(
                            cx.listener(|this, drag: &SidebarComponentDrag, window, cx| {
                                this.drop_sidebar_component(drag, window, cx);
                            }),
                        )
                        .size_full()
                        .when(sliding, |sidebar| {
                            sidebar.w(px(Self::sidebar_extent(self.pane_size[0])))
                        })
                        .relative()
                        .flex()
                        .flex_col()
                        .child(
                            canvas(move |rect, _, _| bounds.set(rect), |_, _, _, _| {})
                                .absolute()
                                .inset_0(),
                        )
                        .child(theme::dim_inactive_chrome(
                            panel,
                            window,
                            theme::preset_color("workspace.sidebar", "sidebar.background"),
                            if compact {
                                0.
                            } else {
                                theme::number("sidebar.borderRadius")
                            },
                        ))
                        .when_some(top_seam, |sidebar, color| {
                            sidebar.child(seam_line(color).top(px(-extension)))
                        })
                        .when_some(bottom_seam, |sidebar, color| {
                            sidebar.child(seam_line(color).bottom(px(1.)))
                        }),
                ),
        )
    }

    pub(super) fn sidebar_preview(&self, scale: f32, seam: Option<Rgba>) -> Div {
        let compact =
            self.pane_appearance.style == crate::workspace::pane_appearance::Style::Compact;
        let [edge, _] = crate::workspace::panes::frame_insets(self.pane_appearance);
        let panel = library_sidebar_panel(compact, seam).map(|panel| {
            let inset = pane_units(if compact { 0. } else { edge + 1. });
            if self.instance_sidebar_on_left() {
                panel.mr(inset)
            } else {
                panel.ml(inset)
            }
        });
        self.sidebar_panel(panel, None, scale)
    }

    fn sidebar_panel(&self, panel: Div, cx: Option<&Context<Self>>, scale: f32) -> Div {
        if let Some(instance) = self.sidebar_instance() {
            let contents = self
                .sidebar_contents(instance, cx)
                .id("instance-sidebar-actions")
                .size_full();
            if cx.is_some() {
                panel.child(with_scrollbar(
                    "instance-sidebar-scrollbar",
                    &self.sidebar_scroll,
                    contents
                        .overflow_y_scroll()
                        .track_scroll(&self.sidebar_scroll),
                ))
            } else {
                let scroll = ScrollHandle::new();
                scroll.set_offset(self.sidebar_scroll.offset() * scale);
                panel.child(crate::workspace::scrollbar::with_preview_scrollbar(
                    &scroll,
                    scale,
                    contents.overflow_hidden().track_scroll(&scroll),
                ))
            }
        } else {
            let show_subtitle = !matches!(self.tabs.selected(), Tab::Library(pane) if self.environment_selected(*pane));
            panel.child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .p_4()
                    .gap_2()
                    .text_center()
                    .child(
                        library_icon(None, "grass")
                            .size(pane_units(44.))
                            .opacity(0.65),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(translate("No instance selected")),
                    )
                    .when(show_subtitle, |panel| {
                        panel.child(
                            div()
                                .text_xs()
                                .text_color(
                                    theme::override_color("sidebar.mutedText")
                                        .unwrap_or_else(|| color("window.mutedText")),
                                )
                                .child(translate("Select an instance to manage it here.")),
                        )
                    }),
            )
        }
    }

    fn sidebar_contents(&self, instance: &Instance, cx: Option<&Context<Self>>) -> Div {
        let id = instance.id.as_str();
        let components = self.sidebar_components();
        let radius =
            if self.pane_appearance.style == crate::workspace::pane_appearance::Style::Compact {
                0.
            } else {
                (number("sidebar.borderRadius") - 1.).max(0.)
            };
        let artwork = crate::icons::sidebar_artwork(
            library_icon_source(self.launcher.as_ref(), self.displayed_icon_key(instance)),
            pane_units(radius).into(),
        );
        let player = self.sidebar_player();
        let session = player.or_else(|| self.session_for(id));
        let session_status = session.and_then(|session| {
            if !matches!(session.restart, crate::workspace::Restart::None) {
                Some("Restarting…")
            } else if session.canceling_preparation {
                Some("Canceling…")
            } else {
                session.game.as_ref().map(|_| "Running")
            }
        });
        let mut status = session_status.map(|label| {
            let label = translate(label);
            div()
                .id("sidebar-session-status")
                .when(cx.is_some(), |row| {
                    row.accessibility_id("sidebar-session-status")
                        .role(Role::Status)
                        .aria_label(label.clone())
                })
                .text_xs()
                .text_color(color("window.accent"))
                .child(label)
        });
        let mut body = instance_panel_content()
            .pt_0()
            .flex_none()
            .flex()
            .flex_col()
            .text_size(pane_units(13.))
            .gap(pane_units(SIDEBAR_ROW_GAP));
        let mut previous = None;
        let mut overlap = 0.;
        for (index, component) in components.iter().copied().enumerate() {
            let space_after_launch = |row: Stateful<Div>| {
                row.when(
                    matches!(previous, Some(SidebarComponent::Action(Launch, _))),
                    |row| row.mt(pane_units(SIDEBAR_DIVIDER_HEIGHT + SIDEBAR_ROW_GAP)),
                )
            };
            if component == SidebarComponent::Divider {
                if self.settings.instance_sidebar_components.is_some()
                    || self.customizing_sidebar
                    || matches!(components.get(index + 1), Some(SidebarComponent::Action(action, _))
                        if self.instance_action_available(instance, *action))
                {
                    previous = Some(component);
                    body = body.child(self.sidebar_divider(index, cx));
                }
                continue;
            }
            if let SidebarComponent::Page(page) = component {
                if page.settings_page_available(instance) {
                    body = body.child(space_after_launch(
                        self.sidebar_page(instance, page, index, cx),
                    ));
                    previous = Some(component);
                }
                continue;
            }
            let SidebarComponent::Action(action, key) = component else {
                continue;
            };
            if player.is_some() && matches!(action, Profiler | LaunchOffline | LaunchDemo) {
                continue;
            }
            if !(player.is_some() && matches!(action, Launch | Stop | Restart))
                && !self.instance_action_available(instance, action)
                && !(matches!(action, Stop | Restart)
                    && session.is_some_and(|session| {
                        session.launch_stop_pending()
                            && (action == Stop || !session.temporary_player_name)
                    }))
            {
                continue;
            }
            let label = translate(Self::session_action_label(session, action));
            let row = div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .h(pane_units(27.))
                .px_2()
                .rounded(pane_units(number("sidebar.rowRadius")));
            if previous.is_none() && action == Launch {
                overlap = LAUNCH_ARTWORK_OVERLAP;
            }
            let row = match action {
                Launch => row
                    .h(pane_units(33.))
                    .justify_center()
                    .bg(color("window.accent"))
                    .text_color(color("sidebar.launchText"))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(glyph("play", color("sidebar.launchText").into()).size(pane_units(14.))),
                Stop | Restart => row.justify_center().bg(color("window.control")),
                _ => row.when_some(sidebar_icon(action), |row, icon| row.child(icon)),
            };
            let row = row.when(action == Delete, |row| {
                row.text_color(color("window.danger"))
            });
            let row = row.child(div().min_w_0().truncate().child(label));
            let row = self.sidebar_action(instance, action, key, row, cx);
            let row = self.sidebar_component_drag(row, component, index, cx);
            body = body.child(space_after_launch(row));
            previous = Some(component);
            if action == Launch
                && let Some(status) = status.take()
            {
                body = body.child(status);
            }
        }
        let hit_area = div()
            .absolute()
            .inset_0()
            .bottom(relative(overlap))
            .rounded_t(pane_units(radius))
            .child(editable_icon_marker(false));
        let icon = self.sidebar_action(instance, ChangeIcon, "sidebar-change-icon", hit_area, cx);
        let background = sidebar_background();
        let header = div()
            .relative()
            .w_full()
            .aspect_square()
            .mb(relative(-overlap))
            .flex_none()
            .child(artwork.absolute().inset_0())
            .child(icon)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(relative(0.55))
                    .bottom_0()
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(background.opacity(0.), 0.),
                        linear_color_stop(background, 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(relative(overlap))
                    .h(relative(0.20))
                    .min_h(pane_units(36.))
                    .px_3()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(pane_units(15.))
                            .line_height(pane_units(19.))
                            .truncate()
                            .child(
                                player
                                    .map_or(self.displayed_instance_name(instance), |player| {
                                        player.name.as_str()
                                    })
                                    .to_owned(),
                            ),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .child(header)
            .when_some(status, |panel, status| panel.child(status.px_3()))
            .child(body.when(self.customizing_sidebar && cx.is_some(), |body| {
                body.child(self.sidebar_end_placement())
            }))
    }

    fn sidebar_action(
        &self,
        instance: &Instance,
        action: InstanceAction,
        key: &'static str,
        content: Div,
        cx: Option<&Context<Self>>,
    ) -> Stateful<Div> {
        let Some(cx) = cx else {
            return content.id(key);
        };
        let id = &instance.id;
        let player = self
            .sidebar_player()
            .filter(|_| matches!(action, Launch | Stop | Restart));
        let enabled = if let Some(player) = player {
            !self.busy
                && self.palette.is_none()
                && self.sheep_backend().is_some()
                && player.can_control(action)
        } else {
            self.instance_action_enabled(instance, action)
        };
        let button = content
            .id(key)
            .accessibility_id(key)
            .role(Role::Button)
            .aria_label(translate(Self::session_action_label(
                player.or_else(|| self.session_for(id)),
                action,
            )));
        if self.customizing_sidebar || self.dialog.is_some() {
            return disabled_control(button);
        }
        if !enabled {
            return disabled_control(button.opacity(theme::DISABLED_OPACITY));
        }
        let id = id.to_owned();
        if action == ChangeIcon {
            return workspace_button_action(
                editable_icon_hover(button, sidebar_background().opacity(0.42)),
                cx,
                move |this, window, cx| {
                    this.run_instance_action(&id, action, window, cx);
                },
            );
        }
        let launch_id = player.map(|player| player.backend_id.clone());
        let button = if action == Launch {
            theme::ButtonStyle::Primary.interactive(button)
        } else {
            button
                .hover(|b| b.bg(color("controls.rowHover")))
                .active(|b| b.bg(color("sidebar.selection")))
        };
        workspace_action(
            button.cursor_pointer().focus_visible(move |button| {
                if action == Launch {
                    return button.underline().bg(color("controls.primaryHover"));
                }
                button
                    .underline()
                    .bg(color("sidebar.selection"))
                    .text_color(if action == Delete {
                        color("window.danger")
                    } else {
                        theme::override_color("sidebar.text")
                            .unwrap_or_else(|| color("window.text"))
                    })
            }),
            move |this, window, cx| {
                if let Some(launch_id) = &launch_id {
                    if !this.sidebar_player().is_some_and(|player| {
                        player.backend_id == *launch_id && player.can_control(action)
                    }) {
                        return;
                    }
                    if action == Launch {
                        this.publish_selection();
                    } else {
                        this.request_session_stop(launch_id.clone(), action, window, cx);
                    }
                } else if this.sidebar_player().is_none()
                    || !matches!(action, Launch | Stop | Restart)
                {
                    this.run_instance_action(&id, action, window, cx);
                }
            },
            cx,
        )
    }
}

fn sidebar_icon(action: InstanceAction) -> Option<AnyElement> {
    let key = match action {
        LaunchOffline | LaunchDemo | Profiler => {
            return Some(
                inherited_glyph("play")
                    .size(pane_units(14.))
                    .into_any_element(),
            );
        }
        Edit => "edit-instance",
        Memory => "memory",
        Notes => "notes",
        Content => "mods",
        Worlds => "viewfolder",
        Screenshots => "screenshots",
        Export => {
            return Some(
                inherited_glyph("export")
                    .size(pane_units(17.))
                    .into_any_element(),
            );
        }
        Rename => "rename",
        ChangeGroup => "change-group",
        Copy => "copy",
        Shortcut => "shortcut",
        Delete => "delete",
        MinecraftFolder | InstanceFolder | ModsFolder | ConfigFolder => {
            return Some(
                inherited_glyph("viewfolder")
                    .size(pane_units(18.))
                    .into_any_element(),
            );
        }
        _ => return None,
    };
    Some(
        crate::icons::settings_icon(key)
            .size(pane_units(20.))
            .into_any_element(),
    )
}

fn right_instance_sidebar_fits(width: f32) -> bool {
    Workspace::sidebar_extent(width) >= MIN_INSTANCE_SIDEBAR_WIDTH
}

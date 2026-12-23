use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SidebarComponent {
    Action(InstanceAction, &'static str),
    Page(Page),
    Divider,
}

pub(super) const CHANGE_ICON: SidebarComponent =
    SidebarComponent::Action(ChangeIcon, "sidebar-change-icon");

const ACTIONS: &[(InstanceAction, &str)] = &[
    (Launch, "sidebar-launch"),
    (Profiler, "sidebar-profiler"),
    (LaunchOffline, "sidebar-launch-offline"),
    (LaunchDemo, "sidebar-launch-demo"),
    (Stop, "sidebar-stop"),
    (Restart, "sidebar-restart"),
    (Edit, "sidebar-overview"),
    (Content, "sidebar-content"),
    (Notes, "sidebar-notes"),
    (Memory, "sidebar-memory"),
    (Worlds, "sidebar-worlds"),
    (Screenshots, "sidebar-screenshots"),
    (MinecraftFolder, "sidebar-minecraft-folder"),
    (InstanceFolder, "sidebar-instance-folder"),
    (ModsFolder, "sidebar-mods-folder"),
    (ConfigFolder, "sidebar-config-folder"),
    (Rename, "sidebar-rename"),
    (ChangeGroup, "sidebar-group"),
    (Copy, "sidebar-copy"),
    (Export, "sidebar-export-instance"),
    (Shortcut, "sidebar-create-shortcut"),
    (Delete, "sidebar-delete"),
];

impl SidebarComponent {
    fn all() -> impl Iterator<Item = Self> {
        std::iter::once(CHANGE_ICON)
            .chain(
                ACTIONS
                    .iter()
                    .map(|&(action, key)| Self::Action(action, key)),
            )
            .chain(Page::settings_pages().iter().copied().map(Self::Page))
            .chain([Self::Divider])
    }

    fn key(self) -> String {
        match self {
            Self::Action(_, key) => key.into(),
            Self::Page(page) => format!(
                "page/{}",
                page.settings_page_key().expect("sidebar settings page")
            ),
            Self::Divider => "divider".into(),
        }
    }

    fn label(self, workspace: &Workspace) -> &'static str {
        match self {
            Self::Action(action, _) => workspace.instance_action_label("", action),
            Self::Page(page) => page.info().0,
            Self::Divider => "Divider",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Action(Launch | LaunchOffline | LaunchDemo | Profiler, _) => "play",
            Self::Action(Stop, _) => "pane-close",
            Self::Action(Restart, _) => "refresh",
            Self::Action(ChangeIcon, _) => "icon-themes",
            Self::Action(Edit, _) => "edit-instance",
            Self::Action(Content, _) => "mods",
            Self::Action(Memory, _) => "memory",
            Self::Action(Notes, _) => "notes",
            Self::Action(Worlds, _) => "viewfolder",
            Self::Action(Screenshots, _) => "screenshots",
            Self::Action(Logs, _) => "logs",
            Self::Action(Rename, _) => "rename",
            Self::Action(ChangeGroup, _) => "change-group",
            Self::Action(Copy, _) => "copy",
            Self::Action(Export, _) => "export",
            Self::Action(Shortcut, _) => "shortcut",
            Self::Action(Delete, _) => "delete",
            Self::Action(_, _) => "viewfolder",
            Self::Page(page) => page.info().1,
            Self::Divider => "minus",
        }
    }

    fn artwork(self, workspace: Option<&Workspace>, size: Pixels) -> Div {
        if matches!(self, CHANGE_ICON | Self::Page(Page::Overview))
            && let Some(workspace) = workspace
            && let Some(instance) = workspace.sidebar_instance()
        {
            return workspace.instance_artwork(instance).size(size).flex_none();
        }
        if self == Self::Divider {
            return div()
                .size(size)
                .flex_none()
                .flex()
                .items_center()
                .child(div().w_full().h(px(1.)).bg(color("window.mutedText")));
        }
        crate::icons::settings_icon(self.icon())
            .size(size)
            .flex_none()
    }
}

#[derive(Clone)]
pub(in crate::workspace::view) struct SidebarComponentDrag {
    component: SidebarComponent,
    index: Option<usize>,
    label: SharedString,
    cursor_offset: Point<Pixels>,
    workspace: gpui::WeakEntity<Workspace>,
}

impl Render for SidebarComponentDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let workspace = self.workspace.upgrade();
        let artwork = self.component.artwork(
            workspace.as_ref().map(|workspace| workspace.read(cx)),
            px(15.),
        );
        div()
            .w(px(166.).max(self.cursor_offset.x + px(8.)))
            .min_h(px(26.).max(self.cursor_offset.y + px(4.)))
            .flex()
            .items_center()
            .gap_2()
            .rounded_md()
            .border_1()
            .border_color(color("window.accent"))
            .bg(color("window.surface"))
            .px_3()
            .py_1()
            .text_size(px(12.))
            .child(artwork)
            .child(div().min_w_0().truncate().child(self.label.clone()))
    }
}

impl Workspace {
    pub(super) fn sidebar_components(&self) -> Vec<SidebarComponent> {
        if let Some(keys) = &self.settings.instance_sidebar_components {
            return keys
                .iter()
                .filter_map(|key| SidebarComponent::all().find(|component| component.key() == *key))
                .collect();
        }
        std::iter::once(CHANGE_ICON)
            .chain(ACTIONS.iter().flat_map(|&(action, key)| {
                matches!(action, Edit | MinecraftFolder | Rename)
                    .then_some(SidebarComponent::Divider)
                    .into_iter()
                    .chain([SidebarComponent::Action(action, key)])
            }))
            .collect()
    }

    fn save_sidebar_components(
        &mut self,
        components: Vec<SidebarComponent>,
        cx: &mut Context<Self>,
    ) {
        let keys: Vec<_> = components.into_iter().map(SidebarComponent::key).collect();
        if let Some(store) = self.workspace_store()
            && let Err(error) = store.save_instance_sidebar_components(&keys)
        {
            self.report_error(
                format!("Could not save the instance sidebar layout. {error}"),
                cx,
            );
            return;
        }
        self.settings.instance_sidebar_components = Some(keys);
        cx.notify();
    }

    pub(in crate::workspace::view) fn drop_sidebar_component(
        &mut self,
        drag: &SidebarComponentDrag,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.customizing_sidebar {
            return;
        }
        let inside = self.sidebar_bounds.get().contains(&window.mouse_position());
        let mut components = self.sidebar_components();
        if let Some(index) = drag.index {
            if components.get(index) != Some(&drag.component)
                || (inside && drag.component == CHANGE_ICON)
            {
                return;
            }
            components.remove(index);
        } else if !inside
            || (drag.component != SidebarComponent::Divider && components.contains(&drag.component))
        {
            return;
        }
        if inside {
            components.push(drag.component);
        }
        self.save_sidebar_components(components, cx);
    }

    pub(super) fn sidebar_component_drag(
        &self,
        row: Stateful<Div>,
        component: SidebarComponent,
        index: usize,
        cx: Option<&Context<Self>>,
    ) -> Stateful<Div> {
        let Some(cx) = cx.filter(|_| self.customizing_sidebar) else {
            return row;
        };
        row.cursor(gpui::CursorStyle::OpenHand)
            .on_drag(
                SidebarComponentDrag {
                    component,
                    index: Some(index),
                    label: translate(component.label(self)),
                    cursor_offset: point(px(0.), px(0.)),
                    workspace: cx.weak_entity(),
                },
                |drag, cursor_offset, _, cx| {
                    cx.new(|_| SidebarComponentDrag {
                        cursor_offset,
                        ..drag.clone()
                    })
                },
            )
            .when(component != CHANGE_ICON, |row| {
                let components = self.sidebar_components();
                row.border_t(px(2.))
                    .border_color(gpui::transparent_black())
                    .drag_over::<SidebarComponentDrag>(move |style, drag, _, _| {
                        if drag.component == CHANGE_ICON
                            || drag.index == Some(index)
                            || (drag.index.is_none()
                                && drag.component != SidebarComponent::Divider
                                && components.contains(&drag.component))
                        {
                            style
                        } else {
                            style.border_color(color("window.accent"))
                        }
                    })
            })
            .on_drop(
                cx.listener(move |this, drag: &SidebarComponentDrag, _, cx| {
                    if drag.component == CHANGE_ICON || component == CHANGE_ICON {
                        return;
                    }
                    let mut components = this.sidebar_components();
                    let mut target = index.min(components.len());
                    if let Some(source) = drag.index {
                        if components.get(source) != Some(&drag.component) || source == target {
                            return;
                        }
                        components.remove(source);
                        if source < target {
                            target -= 1;
                        }
                    } else if drag.component != SidebarComponent::Divider
                        && components.contains(&drag.component)
                    {
                        return;
                    }
                    components.insert(target, drag.component);
                    this.save_sidebar_components(components, cx);
                }),
            )
    }

    pub(super) fn sidebar_end_placement(&self) -> Stateful<Div> {
        let components = self.sidebar_components();
        div()
            .id("sidebar-end-placement")
            .h(px(8.))
            .flex_none()
            .border_t(px(2.))
            .border_color(gpui::transparent_black())
            .drag_over::<SidebarComponentDrag>(move |style, drag, _, _| {
                if (drag.index.is_some() && drag.component == CHANGE_ICON)
                    || (drag.index.is_none()
                        && drag.component != SidebarComponent::Divider
                        && components.contains(&drag.component))
                {
                    style
                } else {
                    style.border_color(color("window.accent"))
                }
            })
    }

    pub(super) fn sidebar_divider(
        &self,
        index: usize,
        cx: Option<&Context<Self>>,
    ) -> Stateful<Div> {
        let line = div()
            .id(("sidebar-divider", index))
            .mx_2()
            .flex_none()
            .h(pane_units(7.))
            .flex()
            .items_center()
            .child(div().w_full().h(pane_units(1.)).bg(color("window.border")));
        if let Some(cx) = cx.filter(|_| self.customizing_sidebar) {
            self.sidebar_component_drag(
                disabled_control(
                    line.accessibility_id(format!("sidebar-divider/{index}"))
                        .role(Role::Button)
                        .aria_label(translate("Divider")),
                ),
                SidebarComponent::Divider,
                index,
                Some(cx),
            )
        } else {
            line
        }
    }

    pub(super) fn sidebar_page(
        &self,
        instance: &Instance,
        page: Page,
        index: usize,
        cx: Option<&Context<Self>>,
    ) -> Stateful<Div> {
        let component = SidebarComponent::Page(page);
        let key = format!("sidebar-{}", component.key());
        let (label, _) = page.info();
        let row = div()
            .id(key.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(pane_units(27.))
            .px_2()
            .rounded(pane_units(number("sidebar.rowRadius")))
            .child(component.artwork(Some(self), px(20.)))
            .child(div().min_w_0().truncate().child(translate(label)));
        let Some(cx) = cx else { return row };
        let row = row
            .accessibility_id(key)
            .role(Role::Button)
            .aria_label(translate(label));
        if self.customizing_sidebar {
            return self.sidebar_component_drag(disabled_control(row), component, index, Some(cx));
        }
        if self.dialog.is_some() {
            return disabled_control(row);
        }
        let id = instance.id.clone();
        if !self.instance_action_enabled(instance, Edit) {
            return disabled_control(row.opacity(theme::DISABLED_OPACITY));
        }
        self.sidebar_component_drag(
            workspace_action(
                row.cursor_pointer()
                    .hover(|row| row.bg(color("controls.rowHover")))
                    .focus_visible(|row| row.bg(color("sidebar.selection"))),
                move |this, _, cx| {
                    if this.sidebar_instance().is_some_and(|instance| {
                        instance.id == id
                            && page.settings_page_available(instance)
                            && this.instance_action_enabled(instance, Edit)
                    }) {
                        this.open_editor(&id, Some(page), cx);
                    }
                },
                cx,
            ),
            component,
            index,
            Some(cx),
        )
    }

    pub(super) fn open_sidebar_context_menu(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.toolbar_menu_blocked() {
            return;
        }
        self.sidebar_menu = Some(position);
        self.publish_launcher_focus();
        cx.notify();
    }

    pub(in crate::workspace::view) fn dismiss_sidebar_customization(
        &mut self,
        cx: &mut Context<Self>,
    ) -> bool {
        let menu_open = self.sidebar_menu.take().is_some();
        let customizing = std::mem::take(&mut self.customizing_sidebar);
        self.sidebar_picker_position = None;
        self.sidebar_picker_drag_offset = None;
        if menu_open || customizing {
            self.publish_launcher_focus();
            cx.notify();
        }
        menu_open || customizing
    }

    pub(in crate::workspace::view) fn instance_sidebar_overlays(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if self.sidebar_width() == 0. || self.dialog.is_some() || self.game_only.is_some() {
            return None;
        }
        if let Some(position) = self.sidebar_menu {
            return Some(
                div()
                    .absolute()
                    .inset_0()
                    .child(div().absolute().inset_0().occlude().capture_any_mouse_down(
                        cx.listener(|this, _, window, cx| {
                            this.dismiss_sidebar_customization(cx);
                            window.prevent_default();
                            cx.stop_propagation();
                        }),
                    ))
                    .child(context_menu::at(
                        position,
                        context_menu::surface(
                            "instance-sidebar-menu",
                            "instance-sidebar-menu",
                            translate("Instance Sidebar"),
                            214.,
                        )
                        .child(workspace_action(
                            context_menu::row(
                                "customize-instance-sidebar",
                                translate("Customize Instance Sidebar"),
                                true,
                            )
                            .accessibility_id("customize-instance-sidebar")
                            .child(translate("Customize Instance Sidebar")),
                            |this, _, cx| {
                                this.sidebar_menu = None;
                                this.customizing_sidebar = true;
                                cx.notify();
                            },
                            cx,
                        )),
                    ))
                    .into_any_element(),
            );
        }
        if !self.customizing_sidebar {
            return None;
        }

        let bounds = self.sidebar_bounds.get();
        let viewport = window.viewport_size();
        let available = if self.instance_sidebar_on_left() {
            viewport.width - bounds.right()
        } else {
            bounds.left()
        } - px(16.);
        let count = SidebarComponent::all().count();
        let max_height = (viewport.height - px(16.)).max(px(1.));
        let two_columns = available >= px(440.)
            || (available >= px(360.) && max_height < px(80. + count as f32 * 24.));
        let columns = if two_columns { 2 } else { 1 };
        let width = if two_columns {
            available.min(px(440.))
        } else {
            px(242.)
        }
        .min((viewport.width - px(16.)).max(px(1.)));
        let rows = count.div_ceil(columns);
        let chrome_height = if width < px(330.) { px(96.) } else { px(80.) };
        let row_height = ((max_height - chrome_height) / rows as f32).clamp(px(20.), px(24.));
        let height = (chrome_height + row_height * rows as f32).min(max_height);
        let x = if self.instance_sidebar_on_left() {
            bounds.right() + px(8.)
        } else {
            bounds.left() - width - px(8.)
        };
        let centered_y = bounds.top() + (bounds.size.height - height) / 2.;
        let position = self
            .sidebar_picker_position
            .unwrap_or_else(|| point(x, centered_y));
        let components = self.sidebar_components();
        let owner = cx.weak_entity();
        let picker_drag_events = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let moving = owner.clone();
                window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture
                        && event.pressed_button == Some(MouseButton::Left)
                    {
                        let _ = moving.update(cx, |this, cx| {
                            if let Some(offset) = this.sidebar_picker_drag_offset {
                                this.sidebar_picker_position = Some(event.position - offset);
                                cx.notify();
                                cx.stop_propagation();
                            }
                        });
                    }
                });
                let releasing = owner.clone();
                window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = releasing.update(cx, |this, cx| {
                            if this.sidebar_picker_drag_offset.take().is_some() {
                                cx.stop_propagation();
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        Some(
            div()
                .id("instance-sidebar-customization")
                .accessibility_id("instance-sidebar-customization")
                .role(Role::Group)
                .aria_label(translate("Customize Instance Sidebar"))
                .absolute()
                .left(
                    position
                        .x
                        .clamp(px(8.), (viewport.width - width - px(8.)).max(px(8.))),
                )
                .top(
                    position
                        .y
                        .clamp(px(8.), (viewport.height - height - px(8.)).max(px(8.))),
                )
                .w(width)
                .h(height)
                .flex()
                .flex_col()
                .p_2()
                .gap_2()
                .rounded_md()
                .border_1()
                .border_color(color("window.border"))
                .bg(color("window.surface"))
                .text_size(px(12.))
                .when(theme::shadows(), |popup| popup.shadow_lg())
                .occlude()
                .child(picker_drag_events)
                .on_drop(
                    cx.listener(|this, drag: &SidebarComponentDrag, window, cx| {
                        this.drop_sidebar_component(drag, window, cx);
                    }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id("instance-sidebar-picker-header")
                                .accessibility_id("instance-sidebar-picker-header")
                                .role(Role::Group)
                                .aria_label(translate("Components"))
                                .flex_1()
                                .cursor(gpui::CursorStyle::OpenHand)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |this, event: &gpui::MouseDownEvent, _, cx| {
                                            let origin = point(
                                                position.x.clamp(
                                                    px(8.),
                                                    (viewport.width - width - px(8.)).max(px(8.)),
                                                ),
                                                position.y.clamp(
                                                    px(8.),
                                                    (viewport.height - height - px(8.)).max(px(8.)),
                                                ),
                                            );
                                            this.sidebar_picker_drag_offset =
                                                Some(event.position - origin);
                                            cx.notify();
                                            cx.stop_propagation();
                                        },
                                    ),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(translate("Components")),
                                ),
                        )
                        .child(workspace_action(
                            div()
                                .id("instance-sidebar-customize-done")
                                .accessibility_id("instance-sidebar-customize-done")
                                .role(Role::Button)
                                .aria_label(translate("Done"))
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .hover(|button| button.bg(color("controls.controlHover")))
                                .child(translate("Done")),
                            |this, _, cx| {
                                this.dismiss_sidebar_customization(cx);
                            },
                            cx,
                        )),
                )
                .child(div().text_color(color("window.mutedText")).child(translate(
                    "Toggle or drag components into the sidebar to display",
                )))
                .child(
                    div()
                        .id("instance-sidebar-components")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .children(SidebarComponent::all().map(|component| {
                                    let label = translate(component.label(self));
                                    let divider = component == SidebarComponent::Divider;
                                    let included = components.contains(&component);
                                    let key = format!("sidebar-component/{}", component.key());
                                    workspace_action(
                                        div()
                                            .id(key.clone())
                                            .accessibility_id(key)
                                            .when(divider, |row| {
                                                row.role(Role::Button)
                                                    .aria_label(translate("Add divider"))
                                            })
                                            .when(!divider, |row| {
                                                row.role(Role::Switch)
                                                    .aria_label(label.clone())
                                                    .aria_toggled(if included {
                                                        gpui::Toggled::True
                                                    } else {
                                                        gpui::Toggled::False
                                                    })
                                            })
                                            .w(gpui::relative(1. / columns as f32))
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .h(row_height)
                                            .px_2()
                                            .rounded_sm()
                                            .hover(|button| {
                                                button.bg(color("controls.controlHover"))
                                            })
                                            .child(component.artwork(Some(self), px(15.)))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .child(label.clone()),
                                            )
                                            .when(divider, |row| {
                                                row.child(
                                                    div()
                                                        .w(px(30.))
                                                        .h(px(16.))
                                                        .flex_none()
                                                        .rounded_full()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .bg(color("controls.switchTrack"))
                                                        .child(
                                                            inherited_glyph("new-tab")
                                                                .size(px(13.)),
                                                        ),
                                                )
                                            })
                                            .when(!divider, |row| {
                                                row.child(
                                                    div()
                                                        .w(px(30.))
                                                        .h(px(16.))
                                                        .flex_none()
                                                        .rounded_full()
                                                        .flex()
                                                        .items_center()
                                                        .px(px(2.))
                                                        .bg(color(if included {
                                                            "window.accent"
                                                        } else {
                                                            "controls.switchTrack"
                                                        }))
                                                        .when(included, |track| track.justify_end())
                                                        .child(
                                                            div()
                                                                .size(px(12.))
                                                                .rounded_full()
                                                                .bg(color("controls.switchKnob")),
                                                        ),
                                                )
                                            }),
                                        move |this, _, cx| {
                                            let mut components = this.sidebar_components();
                                            if !divider && components.contains(&component) {
                                                components.retain(|item| *item != component);
                                            } else {
                                                components.push(component);
                                            }
                                            this.save_sidebar_components(components, cx);
                                        },
                                        cx,
                                    )
                                    .on_drag(
                                        SidebarComponentDrag {
                                            component,
                                            index: None,
                                            label,
                                            cursor_offset: point(px(0.), px(0.)),
                                            workspace: cx.weak_entity(),
                                        },
                                        |drag, cursor_offset, _, cx| {
                                            cx.new(|_| SidebarComponentDrag {
                                                cursor_offset,
                                                ..drag.clone()
                                            })
                                        },
                                    )
                                })),
                        ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_sidebar_component_has_a_unique_saved_key() {
        let mut keys = std::collections::HashSet::new();
        for component in SidebarComponent::all() {
            assert!(keys.insert(component.key()));
        }
    }
}

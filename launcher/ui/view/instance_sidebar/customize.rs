use super::*;
use crate::workspace::drag_preview::{DragWithGrab, Grab};
use std::{f32::consts::TAU, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SidebarComponent {
    Action(InstanceAction, &'static str),
    Page(Page),
    Divider,
}

const DEFAULT_COMPONENTS: &[SidebarComponent] = &[
    SidebarComponent::Action(Launch, "sidebar-launch"),
    SidebarComponent::Action(Edit, "sidebar-overview"),
    SidebarComponent::Action(Screenshots, "sidebar-screenshots"),
    SidebarComponent::Divider,
    SidebarComponent::Action(MinecraftFolder, "sidebar-minecraft-folder"),
    SidebarComponent::Action(InstanceFolder, "sidebar-instance-folder"),
    SidebarComponent::Action(ModsFolder, "sidebar-mods-folder"),
    SidebarComponent::Divider,
    SidebarComponent::Action(Rename, "sidebar-rename"),
    SidebarComponent::Action(Copy, "sidebar-copy"),
    SidebarComponent::Action(Export, "sidebar-export-instance"),
    SidebarComponent::Action(Delete, "sidebar-delete"),
];

const OPTIONAL_COMPONENTS: &[SidebarComponent] = &[
    SidebarComponent::Action(Profiler, "sidebar-profiler"),
    SidebarComponent::Action(LaunchOffline, "sidebar-launch-offline"),
    SidebarComponent::Action(LaunchDemo, "sidebar-launch-demo"),
    SidebarComponent::Action(Stop, "sidebar-stop"),
    SidebarComponent::Action(Restart, "sidebar-restart"),
    SidebarComponent::Action(Memory, "sidebar-memory"),
    SidebarComponent::Action(Worlds, "sidebar-worlds"),
    SidebarComponent::Action(ConfigFolder, "sidebar-config-folder"),
    SidebarComponent::Action(ChangeGroup, "sidebar-group"),
    SidebarComponent::Action(Shortcut, "sidebar-create-shortcut"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum PickerSection {
    Launch,
    Instance,
    Pages,
    Folders,
    Miscellaneous,
}

impl PickerSection {
    const ALL: [(Self, &'static str, &'static str); 5] = [
        (Self::Launch, "launch", "Launch"),
        (Self::Instance, "instance", "Instance"),
        (Self::Pages, "pages", "Instance Settings"),
        (Self::Folders, "folders", "Folders"),
        (Self::Miscellaneous, "miscellaneous", "Miscellaneous"),
    ];
}

impl SidebarComponent {
    fn section(self) -> PickerSection {
        match self {
            Self::Action(
                MinecraftFolder | InstanceFolder | ModsFolder | ConfigFolder | Worlds | Screenshots,
                _,
            ) => PickerSection::Folders,
            Self::Action(Launch | LaunchOffline | LaunchDemo | Profiler | Restart | Stop, _) => {
                PickerSection::Launch
            }
            Self::Action(Shortcut, _) | Self::Divider => PickerSection::Miscellaneous,
            Self::Action(_, _) => PickerSection::Instance,
            Self::Page(_) => PickerSection::Pages,
        }
    }

    fn all() -> impl Iterator<Item = Self> {
        DEFAULT_COMPONENTS
            .iter()
            .chain(OPTIONAL_COMPONENTS)
            .copied()
            .filter(|component| *component != Self::Divider)
            .chain(
                Page::settings_pages()
                    .iter()
                    .copied()
                    .filter(|page| *page != Page::Overview)
                    .map(Self::Page),
            )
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
            Self::Action(Edit, _) => "edit-instance",
            Self::Action(Memory, _) => "memory",
            Self::Action(Worlds, _) => "viewfolder",
            Self::Action(Screenshots, _) => "screenshots",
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

    fn artwork(self, size: Pixels) -> Div {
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

fn sidebar_widget_content(
    row: Div,
    icon: Option<Div>,
    label: SharedString,
    index: usize,
    period: Option<Duration>,
) -> Div {
    let text = div().min_w_0().truncate().child(label);
    let Some(period) = period else {
        return row.children(icon).child(text);
    };
    let wiggle = |part: &'static str, content: Div, direction: f32| {
        content.with_animation(
            (part, index),
            Animation::new(period).repeat_synced().with_max_fps(30.),
            move |content, progress| {
                let phase = TAU * (progress + index as f32 * 0.37);
                content
                    .relative()
                    .left(px(phase.cos() * 0.225))
                    .top(px(phase.sin() * direction))
            },
        )
    };
    // GPUI snaps glyphs vertically to physical pixels. Give the label enough
    // travel to cross a pixel boundary even on a 1× display.
    row.children(icon.map(|icon| wiggle("sidebar-widget-icon", icon, -0.325)))
        .child(wiggle("sidebar-widget-label", text, 0.75))
}

#[derive(Clone)]
pub(in crate::workspace::view) struct SidebarComponentDrag {
    component: SidebarComponent,
    index: Option<usize>,
    label: SharedString,
    wiggle_period: Option<Duration>,
    grab: Grab,
}

impl Render for SidebarComponentDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.grab.preview(sidebar_widget_content(
            div()
                .w(px(166.).max(self.grab.offset().x + px(4.)))
                .h(px(26.).max(self.grab.offset().y + px(4.)))
                .flex()
                .items_center()
                .gap_2()
                .rounded_md()
                .border_1()
                .border_color(color("window.accent"))
                .bg(color("window.surface"))
                .text_color(color("window.text"))
                .px_3()
                .py_1()
                .text_size(px(12.)),
            Some(self.component.artwork(px(15.))),
            self.label.clone(),
            self.index.unwrap_or_default(),
            self.wiggle_period,
        ))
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
        DEFAULT_COMPONENTS.to_vec()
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
            if components.get(index) != Some(&drag.component) {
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

    pub(super) fn sidebar_widget(
        &self,
        row: Div,
        icon: Option<Div>,
        label: SharedString,
        index: usize,
        cx: Option<&Context<Self>>,
    ) -> Div {
        let period = cx.and_then(|_| self.sidebar_wiggle_period());
        sidebar_widget_content(row, icon, label, index, period)
    }

    fn sidebar_wiggle_period(&self) -> Option<Duration> {
        self.pane_motion
            .duration()
            .filter(|_| self.customizing_sidebar && !macos::reduce_motion())
            .map(|duration| duration + Duration::from_millis(160))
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
        let components = self.sidebar_components();
        row.cursor(gpui::CursorStyle::OpenHand)
            .on_grab_drag(
                SidebarComponentDrag {
                    component,
                    index: Some(index),
                    label: translate(component.label(self)),
                    wiggle_period: self.sidebar_wiggle_period(),
                    grab: Grab::default(),
                },
                |drag, grab, _, cx| {
                    cx.new(|_| SidebarComponentDrag {
                        grab,
                        ..drag.clone()
                    })
                },
            )
            .border_t(px(2.))
            .border_color(gpui::transparent_black())
            .drag_over::<SidebarComponentDrag>(move |style, drag, _, _| {
                if drag.index == Some(index)
                    || (drag.index.is_none()
                        && drag.component != SidebarComponent::Divider
                        && components.contains(&drag.component))
                {
                    style
                } else {
                    style.border_color(color("window.accent"))
                }
            })
            .on_drop(
                cx.listener(move |this, drag: &SidebarComponentDrag, _, cx| {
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
                if drag.index.is_none()
                    && drag.component != SidebarComponent::Divider
                    && components.contains(&drag.component)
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
            .h(pane_units(SIDEBAR_DIVIDER_HEIGHT))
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
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(pane_units(27.))
            .px_2()
            .rounded(pane_units(number("sidebar.rowRadius")));
        let row = self.sidebar_widget(
            row,
            Some(component.artwork(px(20.))),
            translate(label),
            index,
            cx,
        );
        let row = row.id(key.clone());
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

    fn picker_row(
        &self,
        component: SidebarComponent,
        label: SharedString,
        included: bool,
        width: gpui::DefiniteLength,
        height: Pixels,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let divider = component == SidebarComponent::Divider;

        let key = format!("sidebar-component/{}", component.key());
        workspace_action(
            div()
                .id(key.clone())
                .accessibility_id(key)
                .when(divider, |row| {
                    row.role(Role::Button).aria_label(translate("Add divider"))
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
                .w(width)
                .flex()
                .items_center()
                .gap_1()
                .h(height)
                .px_1()
                .rounded_sm()
                .hover(|button| button.bg(color("controls.controlHover")))
                .child(component.artwork(px(15.)))
                .child(div().flex_1().min_w_0().truncate().child(label.clone()))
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
                            .child(inherited_glyph("new-tab").size(px(13.))),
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
        .on_grab_drag(
            SidebarComponentDrag {
                component,
                index: None,
                label,
                wiggle_period: self.sidebar_wiggle_period(),
                grab: Grab::default(),
            },
            |drag, grab, _, cx| {
                cx.new(|_| SidebarComponentDrag {
                    grab,
                    ..drag.clone()
                })
            },
        )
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
            let label = translate("Customize Sidebar");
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
                            context_menu::row("customize-instance-sidebar", label.clone(), true)
                                .accessibility_id("customize-instance-sidebar")
                                .child(inherited_glyph("appearance").size(px(14.)))
                                .child(label),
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
        let sections = PickerSection::ALL.map(|(section, key, title)| {
            let mut options: Vec<_> = SidebarComponent::all()
                .filter(|component| component.section() == section)
                .map(|component| (component, translate(component.label(self))))
                .collect();
            options.sort_by_cached_key(|(_, label)| label.to_lowercase());
            (key, title, options)
        });
        let max_height = (viewport.height - px(16.)).max(px(1.));
        let rows = |columns| {
            sections
                .iter()
                .map(|(_, _, options)| options.len().div_ceil(columns))
                .sum::<usize>()
        };
        let section_height = px(24.);
        let section_gap = px(10.);
        let picker_padding_and_border = px(18.);
        let header_and_help = px(20. + 20.);
        let footer = px(29.);
        let chrome_height = picker_padding_and_border
            + header_and_help
            + footer
            + px(3. * 8.)
            + section_height * sections.len() as f32
            + section_gap * (sections.len() - 1) as f32;
        let columns = if available >= px(440.)
            || (available >= px(360.) && max_height < chrome_height + px(24.) * rows(1) as f32)
        {
            2
        } else {
            1
        };
        let width = if columns == 2 {
            available.min(px(440.))
        } else {
            px(242.)
        }
        .min((viewport.width - px(16.)).max(px(1.)));
        let chrome_height = chrome_height + if width < px(330.) { px(20.) } else { px(0.) };
        let rows = rows(columns) as f32;
        let row_height = ((max_height - chrome_height) / rows).clamp(px(20.), px(24.));
        let height = (chrome_height + row_height * rows).min(max_height);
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
                        .id("instance-sidebar-picker-header")
                        .accessibility_id("instance-sidebar-picker-header")
                        .role(Role::Group)
                        .aria_label(translate("Components"))
                        .aria_description(translate("Drag to move the picker"))
                        .flex_none()
                        .self_start()
                        .flex()
                        .items_center()
                        .gap_1()
                        .h(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .group("sidebar-picker-title")
                        .cursor(gpui::CursorStyle::OpenHand)
                        .child(
                            div()
                                .relative()
                                .flex_none()
                                .size(px(15.))
                                .child(
                                    crate::icons::settings_icon("edit-instance")
                                        .size_full()
                                        .group_hover("sidebar-picker-title", |icon| {
                                            icon.opacity(0.)
                                        }),
                                )
                                .child(
                                    inherited_glyph("move")
                                        .absolute()
                                        .inset_0()
                                        .size_full()
                                        .opacity(0.)
                                        .group_hover("sidebar-picker-title", |icon| {
                                            icon.opacity(1.)
                                        }),
                                ),
                        )
                        .child(translate("Components"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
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
                                this.sidebar_picker_drag_offset = Some(event.position - origin);
                                cx.notify();
                                cx.stop_propagation();
                            }),
                        ),
                )
                .child(div().text_color(color("window.mutedText")).child(translate(
                    "Toggle or drag components into the sidebar to display",
                )))
                .child(
                    div()
                        .id("instance-sidebar-components")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap(section_gap)
                        .overflow_y_scroll()
                        .children(sections.into_iter().map(|(key, title, options)| {
                            let id = format!("sidebar-component-section/{key}");
                            div()
                                .flex_none()
                                .child(
                                    div()
                                        .id(id.clone())
                                        .accessibility_id(id)
                                        .role(Role::Heading)
                                        .aria_label(translate(title))
                                        .aria_level(2)
                                        .h(section_height)
                                        .flex()
                                        .items_center()
                                        .px_1()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color("window.mutedText"))
                                        .child(translate(title)),
                                )
                                .child(div().flex().flex_wrap().children(options.into_iter().map(
                                    |(component, label)| {
                                        self.picker_row(
                                            component,
                                            label,
                                            components.contains(&component),
                                            gpui::relative(1. / columns as f32),
                                            row_height,
                                            cx,
                                        )
                                    },
                                )))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .flex_none()
                        .child(workspace_action(
                            crate::workspace::editor::primary(
                                "instance-sidebar-customize-done",
                                "Done",
                                true,
                            )
                            .accessibility_id("instance-sidebar-customize-done"),
                            |this, _, cx| {
                                this.dismiss_sidebar_customization(cx);
                            },
                            cx,
                        )),
                )
                .into_any_element(),
        )
    }
}

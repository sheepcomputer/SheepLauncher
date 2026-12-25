use std::{cell::Cell, collections::BTreeMap, rc::Rc};

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, ImageSource, Pixels, Point, Render, Role,
    Stateful, WeakEntity, Window, div, prelude::*,
};

use super::{
    INSTANCE_ARTWORK_MAX_SIZE, INSTANCE_CORNER_RADIUS, INSTANCE_TILE_PADDING, disabled_control,
    library_keyboard::{CardGeometry, CardRows},
    pane_units, workspace_action,
};
use crate::{
    client::Instance,
    icons::{glyph, instance_thumbnail, library_icon_source},
    workspace::creation::feedback::PendingCreation,
    workspace::{
        Workspace,
        drag_preview::{DragWithGrab, Grab},
        preferences::translate,
        theme::{color, preset_color},
    },
};

struct InstanceDrag {
    id: String,
}

struct InstancePreview {
    name: String,
    icon: ImageSource,
    grab: Grab,
}

impl Render for InstancePreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.grab.preview(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap_1()
                .rounded_md()
                .border_1()
                .border_color(color("window.accent"))
                .bg(preset_color("workspace.tile", "window.surface"))
                .text_color(color("window.accentText"))
                .p(pane_units(INSTANCE_TILE_PADDING))
                .child(
                    instance_thumbnail(
                        self.icon.clone(),
                        pane_units(INSTANCE_CORNER_RADIUS).into(),
                    )
                    .flex_none()
                    .size(pane_units(INSTANCE_ARTWORK_MAX_SIZE)),
                )
                .child(
                    Workspace::instance_title(self.name.clone().into())
                        .max_w(pane_units(INSTANCE_ARTWORK_MAX_SIZE)),
                ),
        )
    }
}

pub(super) fn draggable_tile(
    tile: Stateful<Div>,
    instance: &Instance,
    workspace: WeakEntity<Workspace>,
) -> Stateful<Div> {
    let name = instance.name.clone();
    let key = instance.icon_key.clone();
    tile.on_grab_drag(
        InstanceDrag {
            id: instance.id.clone(),
        },
        move |_, grab, _, cx| {
            let owner = workspace.upgrade();
            let icon = library_icon_source(
                owner
                    .as_ref()
                    .and_then(|owner| owner.read(cx).launcher.as_ref()),
                &key,
            );
            cx.new(|_| InstancePreview {
                name: name.clone(),
                icon,
                grab,
            })
        },
    )
}

enum Card<'a> {
    Instance(&'a Instance),
    Creating(&'a PendingCreation),
}

struct LibraryGrid {
    columns: u16,
    keyboard_rows: CardRows,
}

impl LibraryGrid {
    fn new(pane_width: f32) -> Self {
        let available = pane_width - 2. - 20.;
        let columns = ((available + 8.) / (116. + 8.)).floor().max(1.) as u16;
        Self {
            columns,
            keyboard_rows: CardRows::default(),
        }
    }
}

impl Workspace {
    pub(super) fn library_groups(
        &self,
        pane: u64,
        width: f32,
        ready: bool,
        cx: Option<&Context<Self>>,
    ) -> Vec<AnyElement> {
        let layout = LibraryGrid::new(width);
        if cx.is_some()
            && let Some(navigation) = self.library_keyboard.borrow_mut().get_mut(&pane)
        {
            navigation.retain_cards(&self.instances);
        }
        let mut sections: BTreeMap<&str, Vec<Card<'_>>> = self
            .groups
            .keys()
            .map(|name| (name.as_str(), Vec::new()))
            .collect();
        for instance in &self.instances {
            sections
                .entry(instance.group.as_deref().unwrap_or(""))
                .or_default()
                .push(Card::Instance(instance));
        }
        if let Some(pending) = &self.sheep.creating
            && pending.pane == pane
        {
            let cards = sections.entry(&pending.group).or_default();
            cards.insert(pending.position.min(cards.len()), Card::Creating(pending));
        }
        if sections.keys().all(|name| name.is_empty()) {
            return sections
                .remove("")
                .map(|instances| {
                    self.instance_grid(&instances, pane, ready, cx, &layout)
                        .into_any_element()
                })
                .into_iter()
                .collect();
        }

        sections.entry("").or_default();
        let mut sections: Vec<_> = sections.into_iter().collect();
        sections.sort_by_cached_key(|(name, _)| name.to_lowercase());
        sections
            .into_iter()
            .enumerate()
            .map(|(index, section)| {
                self.library_group(index, section, pane, ready, cx, &layout)
                    .into_any_element()
            })
            .collect()
    }

    fn instance_grid(
        &self,
        instances: &[Card<'_>],
        pane: u64,
        ready: bool,
        cx: Option<&Context<Self>>,
        layout: &LibraryGrid,
    ) -> Div {
        div()
            .grid()
            .grid_cols(layout.columns)
            .w_full()
            .flex_none()
            .gap_2()
            .when(cx.is_some() && ready, |grid| {
                let ids: Vec<_> = instances
                    .iter()
                    .map(|card| match card {
                        Card::Instance(instance) => Some(instance.id.clone()),
                        Card::Creating(_) => None,
                    })
                    .collect();
                let rows = layout.keyboard_rows.clone();
                grid.on_children_prepainted(move |bounds, _, _| {
                    let mut rows = rows.borrow_mut();
                    let cards: Vec<_> = ids
                        .iter()
                        .cloned()
                        .zip(bounds)
                        .filter_map(|(id, bounds)| id.map(|id| CardGeometry { id, bounds }))
                        .collect();
                    rows.extend(
                        cards
                            .chunk_by(|left, right| left.bounds.origin.y == right.bounds.origin.y)
                            .map(<[_]>::to_vec),
                    );
                })
            })
            .children(instances.iter().map(|card| match card {
                Card::Instance(instance) => {
                    self.instance_tile(instance, pane, ready, cx, &layout.keyboard_rows)
                }
                Card::Creating(pending) => self.creating_tile(pending, cx),
            }))
    }

    fn library_group(
        &self,
        index: usize,
        (name, instances): (&str, Vec<Card<'_>>),
        pane: u64,
        ready: bool,
        cx: Option<&Context<Self>>,
        layout: &LibraryGrid,
    ) -> Stateful<Div> {
        let title = if name.is_empty() {
            translate("Ungrouped")
        } else {
            name.to_owned().into()
        };
        let has_pending = instances
            .iter()
            .any(|card| matches!(card, Card::Creating(_)));
        let collapsed = !has_pending
            && if name.is_empty() {
                self.ungrouped_collapsed
            } else {
                self.groups.get(name).copied().unwrap_or(false)
            };
        let chevron = glyph(
            if collapsed {
                "chevron-right"
            } else {
                "chevron-down"
            },
            color("window.mutedText").into(),
        )
        .size(pane_units(10.));
        let disclosure = div()
            .id("disclosure")
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .child(title.clone());
        let menu_anchor = Rc::new(Cell::new(Point::default()));
        let anchor = menu_anchor.clone();
        let options = div()
            .id("group-menu")
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(pane_units(24.))
            .rounded_full()
            .opacity(0.)
            .child(glyph("more", color("window.mutedText").into()).size(pane_units(16.)));
        let (disclosure, options) = if let Some(cx) = cx {
            let toggle_name = name.to_owned();
            let disclosure = disclosure
                .role(Role::Button)
                .accessibility_id(format!("pane/{pane}/group/{name}"))
                .aria_label(title.clone())
                .aria_expanded(!collapsed);
            let options = options
                .role(Role::Button)
                .aria_label(format!("Group options for {title}"))
                .accessibility_id(format!("pane/{pane}/group-options/{index}"));
            let disclosure = if ready && !has_pending {
                workspace_action(
                    disclosure
                        .cursor_pointer()
                        .focus_visible(|row| row.underline()),
                    move |this, _, cx| this.toggle_group(&toggle_name, cx),
                    cx,
                )
            } else {
                disabled_control(disclosure)
            };
            let options = if ready && self.sheep.creating.is_none() {
                let menu_name = name.to_owned();
                workspace_action(
                    options
                        .cursor_pointer()
                        .group_hover("group-name", |style| style.opacity(1.))
                        .hover(|style| style.bg(color("window.hover")))
                        .focus_visible(|style| style.opacity(1.).bg(color("window.hover"))),
                    move |this, window, cx| {
                        this.group_menu(&menu_name, menu_anchor.get(), window, cx)
                    },
                    cx,
                )
            } else {
                disabled_control(options)
            };
            (disclosure, options)
        } else {
            (disclosure, options)
        };
        let toggle_name = name.to_owned();
        let header = div()
            .flex()
            .items_center()
            .h(pane_units(32.))
            .min_w_0()
            .child(
                div()
                    .id("group-caret")
                    .flex_none()
                    .px_2()
                    .child(chevron)
                    .when_some(cx, |button, cx| {
                        let button = button
                            .accessibility_id(format!("pane/{pane}/group-caret/{index}"))
                            .role(Role::Button)
                            .aria_label(format!("Toggle {title}"))
                            .aria_expanded(!collapsed);
                        if ready && !has_pending {
                            workspace_action(
                                button.cursor_pointer(),
                                move |this, _, cx| this.toggle_group(&toggle_name, cx),
                                cx,
                            )
                            .tab_stop(false)
                        } else {
                            disabled_control(button)
                        }
                    }),
            )
            .child(
                div()
                    .group("group-name")
                    .gap(pane_units(6.))
                    .flex()
                    .items_center()
                    .min_w_0()
                    .child(disclosure)
                    .child(
                        div()
                            .flex_none()
                            .on_children_prepainted(move |bounds, _, _| {
                                anchor.set(bounds[0].bottom_left());
                            })
                            .child(options),
                    ),
            );
        let drop_name = name.to_owned();
        let menu_name = name.to_owned();
        div()
            .id(format!("group-section/{name}"))
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .border_1()
            .rounded_md()
            .border_color(gpui::transparent_black())
            .when_some(cx.filter(|_| ready), |section, cx| {
                section
                    .drag_over::<InstanceDrag>(|style, _, _, _| {
                        style
                            .border_color(color("window.accent"))
                            .bg(color("window.hover"))
                    })
                    .on_drop(cx.listener(move |this, drag: &InstanceDrag, _, cx| {
                        this.move_to_group(&drag.id, &drop_name, cx);
                    }))
            })
            .child(
                div()
                    .id("group-header")
                    .flex()
                    .items_center()
                    .rounded_md()
                    .when_some(
                        cx.filter(|_| ready && self.sheep.creating.is_none()),
                        |row, cx| {
                            row.on_aux_click(cx.listener(
                                move |this, click: &ClickEvent, window, cx| {
                                    if click.is_right_click() {
                                        cx.stop_propagation();
                                        this.group_menu(&menu_name, click.position(), window, cx);
                                    }
                                },
                            ))
                        },
                    )
                    .child(header),
            )
            .when(!collapsed && !instances.is_empty(), |section| {
                section.child(self.instance_grid(&instances, pane, ready, cx, layout))
            })
    }

    pub(in crate::workspace) fn toggle_group(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.busy || self.dialog.is_some() || self.palette.is_some() {
            return;
        }
        if name.is_empty() {
            self.ungrouped_collapsed = !self.ungrouped_collapsed;
            cx.notify();
        } else {
            let collapsed = !self.groups.get(name).copied().unwrap_or(false);
            self.groups.insert(name.to_owned(), collapsed);
        }
        let mut collapsed: Vec<_> = self
            .groups
            .iter()
            .filter(|(_, value)| **value)
            .map(|(name, _)| name.clone())
            .collect();
        if self.ungrouped_collapsed {
            collapsed.push(String::new());
        }
        self.settings.collapsed_groups = collapsed.iter().cloned().collect();
        if let Some(preferences) = self.workspace_store()
            && let Err(error) = preferences.save_collapsed_groups(&collapsed)
        {
            self.report_error(error.to_string(), cx);
        }
        cx.notify();
    }

    pub(in crate::workspace) fn move_to_group(
        &mut self,
        id: &str,
        name: &str,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() || self.palette.is_some() {
            return;
        }
        let Some(instance) = self.instances.iter().find(|instance| instance.id == id) else {
            return;
        };
        if instance.group.as_deref().unwrap_or("") == name {
            return;
        }
        if self.session_for(id).is_some() || instance.locked {
            self.report_error(
                "Stop and unlock this instance before changing its group.".into(),
                cx,
            );
            return;
        }
        self.assign_sheep_group(id, name, cx);
    }

    fn group_menu(
        &mut self,
        name: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.palette.is_some() || self.dialog.is_some() {
            return;
        }
        self.show_group_context_menu(name, at, window, cx);
    }
}

use std::{cell::Cell, collections::BTreeMap, rc::Rc};

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, ImageSource, Pixels, Point, Render, Role,
    Stateful, WeakEntity, Window, div, prelude::*,
};

use super::{
    INSTANCE_CORNER_RADIUS, INSTANCE_TILE_PADDING, disabled_control, instance_tile_width,
    library_keyboard::{CardGeometry, CardId, CardRows},
    pane_units, workspace_action,
};
use crate::{
    client::Instance,
    icons::{glyph, instance_thumbnail, library_icon_source},
    workspace::creation::feedback::PendingCreation,
    workspace::{
        Workspace,
        drag_preview::{DragWithGrab, Grab},
        environments::Environment,
        preferences::translate,
        theme::{color, preset_color},
    },
};

enum LibraryCard<'a> {
    Instance(&'a Instance),
    Environment(&'a Environment),
    Creating(&'a PendingCreation),
    CreatingEnvironment(&'a crate::workspace::environments::PendingEnvironment),
}

impl LibraryCard<'_> {
    fn id(&self) -> Option<CardId> {
        match self {
            Self::Instance(instance) => Some(CardId::Instance(instance.id.clone())),
            Self::Environment(env) => Some(CardId::Environment(env.id.clone())),
            Self::Creating(_) | Self::CreatingEnvironment(_) => None,
        }
    }
}

struct CardPreview {
    environment: bool,
    name: String,
    selected: bool,
    icon: ImageSource,
    artwork: f32,
    grab: Grab,
}

impl Render for CardPreview {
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
                .p(pane_units(INSTANCE_TILE_PADDING))
                .child(
                    instance_thumbnail(
                        self.icon.clone(),
                        pane_units(INSTANCE_CORNER_RADIUS).into(),
                    )
                    .flex_none()
                    .size(pane_units(self.artwork)),
                )
                .child(
                    Workspace::card_title(self.name.clone().into(), self.environment)
                        .text_color(Workspace::instance_title_color(self.selected))
                        .max_w(pane_units(self.artwork)),
                ),
        )
    }
}

pub(super) fn draggable_tile(
    tile: Stateful<Div>,
    id: CardId,
    name: String,
    key: String,
    selected: bool,
    workspace: WeakEntity<Workspace>,
) -> Stateful<Div> {
    let environment = matches!(id, CardId::Environment(_));
    tile.on_grab_drag(id, move |_, grab, _, cx| {
        let owner = workspace.upgrade();
        let workspace = owner.as_ref().map(|owner| owner.read(cx));
        let icon = library_icon_source(workspace.and_then(|owner| owner.launcher.as_ref()), &key);
        let artwork = workspace
            .map_or_default(|owner| owner.instance_card_size)
            .artwork();
        cx.new(|_| CardPreview {
            environment,
            selected,
            name: name.clone(),
            icon,
            artwork,
            grab,
        })
    })
}

struct LibraryGrid {
    columns: u16,
    tile_width: f32,
    keyboard_rows: CardRows,
}

const CARD_GAP: f32 = 8.;

impl LibraryGrid {
    fn new(pane_width: f32, tile_width: f32) -> Self {
        let available = pane_width - 2. - crate::workspace::scrollbar::TRACK_WIDTH;
        let columns = ((available + CARD_GAP) / (tile_width + CARD_GAP))
            .floor()
            .max(1.) as u16;
        Self {
            columns,
            tile_width,
            keyboard_rows: CardRows::default(),
        }
    }

    fn width(&self) -> f32 {
        f32::from(self.columns) * (self.tile_width + CARD_GAP) - CARD_GAP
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
        let layout = LibraryGrid::new(
            width,
            instance_tile_width(self.instance_card_size.artwork()),
        );
        if cx.is_some()
            && let Some(navigation) = self.library_keyboard.borrow_mut().get_mut(&pane)
        {
            navigation.retain_cards(&self.instances, &self.environment_cards);
        }
        let mut sections: BTreeMap<&str, Vec<LibraryCard<'_>>> = self
            .groups
            .keys()
            .map(|name| (name.as_str(), Vec::new()))
            .collect();
        for instance in &self.instances {
            sections
                .entry(instance.group.as_deref().unwrap_or(""))
                .or_default()
                .push(LibraryCard::Instance(instance));
        }
        if let Some(pending) = &self.sheep.creating
            && pending.preview.pane == pane
        {
            let cards = sections.entry(&pending.group).or_default();
            cards.insert(
                pending.position.min(cards.len()),
                LibraryCard::Creating(pending),
            );
        }
        if let Some(pending) = &self.creating_environment
            && pending.preview.pane == pane
        {
            sections
                .entry(&pending.group)
                .or_default()
                .push(LibraryCard::CreatingEnvironment(pending));
        }
        for env in &self.environment_cards {
            let group = env
                .group
                .as_deref()
                .filter(|name| self.groups.contains_key(*name))
                .unwrap_or("");
            sections
                .entry(group)
                .or_default()
                .push(LibraryCard::Environment(env));
        }
        if sections.keys().all(|name| name.is_empty()) {
            return sections
                .remove("")
                .map(|cards| {
                    self.library_grid(&cards, pane, ready, cx, &layout)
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

    fn environment_tile(
        &self,
        env: &Environment,
        pane: u64,
        ready: bool,
        cx: Option<&Context<Self>>,
        keyboard_rows: &CardRows,
    ) -> Stateful<Div> {
        let icon = self.environment_icon_key(env);
        let selected = self
            .library_keyboard
            .borrow()
            .get(&pane)
            .is_some_and(|state| state.selected_environment.as_ref() == Some(&env.id));
        let id = format!("pane/{pane}/environment/{}", env.id);
        let anchor = Rc::new(Cell::new(Point::default()));
        let capture = anchor.clone();
        let tile = self
            .instance_card(
                div().id(id.clone()),
                div()
                    .on_children_prepainted(move |bounds, _, _| {
                        if let Some(icon) = bounds.first() {
                            capture.set(icon.bottom_left());
                        }
                    })
                    .child(
                        crate::icons::library_thumbnail(
                            self.launcher.as_ref(),
                            icon,
                            pane_units(INSTANCE_CORNER_RADIUS),
                        )
                        .size_full(),
                    ),
                Self::card_title(env.name.clone().into(), true),
                selected,
                ready && cx.is_some(),
            )
            .when(cx.is_some(), |node| {
                node.role(Role::Button)
                    .aria_label(format!("{} {}", translate("Launch"), env.name))
                    .aria_selected(selected)
                    .accessibility_id(id)
            });
        let Some(cx) = cx.filter(|_| ready) else {
            return tile.when(cx.is_some(), disabled_control);
        };
        let card_id = CardId::Environment(env.id.clone());
        let tile = draggable_tile(
            tile,
            card_id.clone(),
            env.name.clone(),
            icon.to_owned(),
            false,
            cx.weak_entity(),
        );
        let tile = self.keyboard_card(tile, pane, card_id, keyboard_rows, cx);
        self.environment_tile_actions(tile, pane, env, anchor, cx)
    }

    pub(super) fn select_environment_card(
        &mut self,
        pane: u64,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.tabs.select(crate::workspace::Tab::Library(pane)) {
            return;
        }
        let focus = self.library_card_focus(pane, &CardId::Environment(id.to_owned()), cx);
        if let Some(state) = self.library_keyboard.get_mut().get_mut(&pane) {
            state.selected_environment = Some(id.to_owned());
            state.preferred_column = None;
            state.reveal_environment = None;
        }
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(in crate::workspace) fn show_created_environment(
        &mut self,
        env: Environment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let group = env.group.as_deref().unwrap_or_default();
        if self.settings.collapsed_groups.contains(group) {
            self.toggle_group(group, cx);
        }
        if !matches!(self.tabs.selected(), crate::workspace::Tab::Library(_)) {
            self.open_library_tab(cx);
        }
        let crate::workspace::Tab::Library(pane) = *self.tabs.selected() else {
            return;
        };
        let id = env.id.clone();
        self.environment_cards.retain(|item| item.id != id);
        self.environment_cards.push(env);
        self.environment_cards
            .sort_by_cached_key(|item| item.name.to_lowercase());
        self.select_environment_card(pane, &id, window, cx);
        if let Some(state) = self.library_keyboard.get_mut().get_mut(&pane) {
            state.reveal_environment = Some(Rc::new(Cell::new(true)));
        }
        window.activate_window();
    }

    fn activate_environment_card(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(env) = self.environment_cards.iter().find(|e| e.id == id).cloned() {
            self.launch_environment(env, w, cx);
        }
    }

    fn environment_tile_actions(
        &self,
        tile: Stateful<Div>,
        pane: u64,
        env: &Environment,
        anchor: Rc<Cell<Point<Pixels>>>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let keyboard_anchor = anchor.clone();
        let owner = cx.weak_entity();
        let menu_owner = owner.clone();
        let id = env.id.clone();
        let keyboard_id = id.clone();
        let menu_id = id.clone();
        let accessible = id.clone();
        tile.cursor_pointer()
            .focus(|s| s.text_color(color("window.accentText")))
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                if matches!(
                    event,
                    ClickEvent::Mouse(mouse)
                        if mouse.down.modifiers.control || mouse.up.modifiers.control
                ) {
                    cx.stop_propagation();
                    this.environment_menu(pane, &id, event.position(), w, cx);
                } else if event.is_keyboard() || event.click_count() == 2 {
                    this.activate_environment_card(&id, w, cx);
                } else {
                    this.select_environment_card(pane, &id, w, cx);
                }
            }))
            .on_aux_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                if event.is_right_click() {
                    cx.stop_propagation();
                    this.environment_menu(pane, &menu_id, event.position(), w, cx);
                }
            }))
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, w, cx| {
                let key = &event.keystroke;
                if !event.is_held
                    && key.key == "f10"
                    && key.modifiers.shift
                    && !key.modifiers.control
                    && !key.modifiers.alt
                    && !key.modifiers.platform
                {
                    w.prevent_default();
                    cx.stop_propagation();
                    this.environment_menu(pane, &keyboard_id, keyboard_anchor.get(), w, cx);
                }
            }))
            .on_a11y_action(gpui::AccessibleAction::Click, move |_, w, cx| {
                let _ = owner.update(cx, |this, cx| {
                    this.activate_environment_card(&accessible, w, cx)
                });
            })
            .on_a11y_action(gpui::AccessibleAction::ShowContextMenu, {
                let target = env.id.clone();
                move |_, w, cx| {
                    let _ = menu_owner.update(cx, |this, cx| {
                        this.environment_menu(pane, &target, anchor.get(), w, cx)
                    });
                }
            })
    }

    fn library_grid(
        &self,
        cards: &[LibraryCard<'_>],
        pane: u64,
        ready: bool,
        cx: Option<&Context<Self>>,
        layout: &LibraryGrid,
    ) -> Div {
        div()
            .grid()
            .grid_cols(layout.columns)
            .w_full()
            .max_w(pane_units(layout.width()))
            .self_start()
            .flex_none()
            .gap(pane_units(CARD_GAP))
            .when(cx.is_some(), |grid| {
                let ids: Vec<_> = if ready {
                    cards.iter().map(LibraryCard::id).collect()
                } else {
                    Vec::new()
                };
                let rows = layout.keyboard_rows.clone();
                let previews: Vec<_> = cards
                    .iter()
                    .enumerate()
                    .filter_map(|(index, card)| {
                        let preview = match card {
                            LibraryCard::Creating(pending) => &pending.preview,
                            LibraryCard::CreatingEnvironment(pending) => &pending.preview,
                            _ => return None,
                        };
                        let scroll = self.library_scrolls.borrow().get(&pane)?.clone();
                        Some((index, preview.reveal.clone(), scroll))
                    })
                    .collect();
                let reveal = self.library_keyboard.borrow().get(&pane).and_then(|state| {
                    let id = state.selected_environment.as_ref()?;
                    let reveal = state
                        .reveal_environment
                        .as_ref()
                        .filter(|flag| flag.get())?;
                    let scroll = self.library_scrolls.borrow().get(&pane)?.clone();
                    Some((id.clone(), reveal.clone(), scroll))
                });
                grid.on_children_prepainted(move |bounds, window, _| {
                    for (index, reveal, scroll) in &previews {
                        let Some(card) = bounds.get(*index) else {
                            continue;
                        };
                        let mut offset = scroll.offset();
                        let y = reveal.offset(scroll.bounds(), *card, offset.y);
                        if y != offset.y {
                            offset.y = y;
                            scroll.set_offset(offset);
                            window.request_animation_frame();
                        }
                    }
                    if !ready {
                        return;
                    }
                    let mut rows = rows.borrow_mut();
                    let cards: Vec<_> = ids
                        .iter()
                        .cloned()
                        .zip(bounds)
                        .filter_map(|(id, bounds)| id.map(|id| CardGeometry { id, bounds }))
                        .collect();
                    if let Some((id, flag, scroll)) = &reveal
                        && let Some(card) = cards
                            .iter()
                            .find(|card| matches!(&card.id, CardId::Environment(key) if key == id))
                        && flag.replace(false)
                    {
                        super::library_keyboard::reveal_card(scroll, card.bounds);
                        window.request_animation_frame();
                    }
                    rows.extend(
                        cards
                            .chunk_by(|left, right| left.bounds.origin.y == right.bounds.origin.y)
                            .map(<[_]>::to_vec),
                    );
                })
            })
            .children(cards.iter().map(|card| match card {
                LibraryCard::CreatingEnvironment(pending) => self.creation_preview_tile(
                    &pending.preview,
                    format!("pane/{pane}/creating-environment"),
                    translate("Creating environment…"),
                    cx.is_some_and(|cx| !cx.reduce_motion()),
                ),
                LibraryCard::Instance(instance) => {
                    self.instance_tile(instance, pane, ready, cx, &layout.keyboard_rows)
                }
                LibraryCard::Environment(env) => {
                    self.environment_tile(env, pane, ready, cx, &layout.keyboard_rows)
                }
                LibraryCard::Creating(pending) => self.creating_tile(pending, cx),
            }))
    }

    fn library_group(
        &self,
        index: usize,
        (name, cards): (&str, Vec<LibraryCard<'_>>),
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
        let has_pending = cards
            .iter()
            .any(|card| matches!(card, LibraryCard::Creating(_)));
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
            let state = translate(if collapsed { "Collapsed" } else { "Expanded" });
            let disclosure = disclosure
                .role(Role::Button)
                .accessibility_id(format!("pane/{pane}/group/{name}"))
                .aria_label(title.clone())
                .aria_description(state)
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
                            .aria_description(translate(if collapsed {
                                "Collapsed"
                            } else {
                                "Expanded"
                            }))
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
                    .drag_over::<CardId>(|style, _, _, _| {
                        style
                            .border_color(color("window.accent"))
                            .bg(color("window.hover"))
                    })
                    .on_drop(cx.listener(move |this, drag: &CardId, _, cx| match drag {
                        CardId::Instance(id) => this.move_to_group(id, &drop_name, cx),
                        CardId::Environment(id) => this.move_environment(
                            id,
                            (!drop_name.is_empty()).then(|| drop_name.clone()),
                            cx,
                        ),
                    }))
            })
            .child(
                div()
                    .id("group-header")
                    .flex()
                    .items_center()
                    .rounded_md()
                    .on_aux_click(|click, _, cx| {
                        if click.is_right_click() {
                            cx.stop_propagation();
                        }
                    })
                    .child(header),
            )
            .when(!collapsed && !cards.is_empty(), |section| {
                section.child(self.library_grid(&cards, pane, ready, cx, layout))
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
        let mut collapsed: std::collections::BTreeSet<_> = self
            .groups
            .iter()
            .filter(|(_, value)| **value)
            .map(|(name, _)| name.clone())
            .collect();
        if self.ungrouped_collapsed {
            collapsed.insert(String::new());
        }
        self.settings.collapsed_groups = collapsed;
        self.persist_group_state(cx);
        cx.notify();
    }

    pub(in crate::workspace) fn persist_group_state(&mut self, cx: &mut Context<Self>) {
        if let Some(preferences) = self.workspace_store()
            && let Err(error) = preferences.save_collapsed_groups(&self.settings.collapsed_groups)
        {
            self.report_error(error.to_string(), cx);
        }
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
        self.edit_group(
            sheep_engine::GroupChange::Assign {
                instance: id.to_owned(),
                group: name.to_owned(),
            },
            cx,
        );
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

use crate::backend::Backend;
use std::{cell::Cell, rc::Rc};

use gpui::{
    AccessibleAction, AnyElement, Bounds, ClickEvent, Context, Div, FocusHandle, KeyDownEvent,
    Pixels, Point, Role, ScrollHandle, Stateful, Window, deferred, div, prelude::*, px,
};

use super::{Tab, Workspace, color, context_menu, glyph, workspace_action};
use crate::workspace::{instance_actions::InstanceAction, preferences::translate};

const MENU_WIDTH: f32 = 216.;
type MenuAction = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

struct MenuItem {
    key: String,
    label: &'static str,
    icon: Option<&'static str>,
    action: MenuAction,
}

pub(crate) struct LibraryMenu {
    pane: u64,
    position: Point<Pixels>,
    previous_focus: FocusHandle,
    options: Vec<FocusHandle>,
    items: Vec<MenuItem>,
    label: &'static str,
    kind: &'static str,
    scroll: ScrollHandle,
    has_undo: Option<bool>,
}

impl Workspace {
    fn clear_metadata(&mut self, cx: &mut Context<Self>) {
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        self.busy = true;
        cx.spawn(async move |workspace, cx| {
            let result = backend.run(Backend::metadata_clear, ()).await;
            let _ = workspace.update(cx, |this, cx| {
                this.busy = false;
                if let Err(error) = result {
                    this.report_error(error, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn undo_trash(&mut self, cx: &mut Context<Self>) {
        if self.sheep.can_undo_trash {
            self.edit_library(None, Backend::instances_undo_trash, (), |workspace, restored, cx| {
                workspace.sheep.can_undo_trash = false;
                if !restored {
                    workspace.report_error("Some items couldn’t be restored. Check the instance group and look in the Trash for the instance or its shortcuts.".into(), cx);
                }
            }, cx);
        }
    }

    pub(super) fn can_open_library_menu(&self) -> bool {
        self.sheep_backend().is_some()
            && !self.busy
            && self.game_only.is_none()
            && self.tab_drag.is_none()
            && !self.game_overlay_open()
    }

    pub(super) fn library_menu_target(
        &self,
        pane: u64,
        target: Div,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let anchor = bounds.clone();
        let target = target
            .on_children_prepainted(move |children, _, _| anchor.set(children[0]))
            .id(("library-menu-target", pane))
            .accessibility_id(format!("pane/{pane}/library"))
            .role(Role::Group)
            .aria_label(translate("Installed instances"))
            .aria_expanded(
                self.library_menu
                    .as_ref()
                    .is_some_and(|menu| menu.pane == pane && menu.kind == "library-menu"),
            )
            .when(self.can_drop_pack(), |target| {
                target
                    .drag_over(|style, _: &gpui::ExternalPaths, _, _| {
                        style.bg(color("window.hover"))
                    })
                    .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                        this.drop_pack(paths, cx);
                    }))
            });
        if !self.can_open_library_menu() {
            return target;
        }
        let description = if self.can_drop_pack() {
            "Drop a Minecraft resource, modpack archive or modpack URL. Show library actions."
        } else {
            "Show library actions"
        };
        let mouse_bounds = bounds.clone();
        let keyboard_bounds = bounds.clone();
        let mut target = target
            .aria_description(translate(description))
            .focusable()
            .tab_stop(true)
            .aria_keyshortcuts("Shift+F10")
            .on_aux_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.is_right_click() {
                    this.show_library_menu(
                        pane,
                        mouse_bounds.get(),
                        Some(event.position()),
                        window,
                        cx,
                    );
                    cx.stop_propagation();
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
                    this.show_library_menu(pane, keyboard_bounds.get(), None, window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }));
        for action in [AccessibleAction::ShowContextMenu, AccessibleAction::Click] {
            let workspace = cx.weak_entity();
            let anchor = bounds.clone();
            target = target.on_a11y_action(action, move |_, window, cx| {
                let _ = workspace.update(cx, |this, cx| {
                    this.show_library_menu(pane, anchor.get(), None, window, cx);
                });
            });
        }
        target
    }

    fn show_library_menu(
        &mut self,
        pane: u64,
        bounds: Bounds<Pixels>,
        pointer: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_open_library_menu() || self.library_menu.is_some() {
            return;
        }
        self.select_tab(Tab::Library(pane), cx);
        let at = pointer.unwrap_or_else(|| bounds.origin + gpui::point(px(8.), px(32.)));
        let actions = [
            (
                "new-instance",
                "New Instance",
                "new-tab",
                Workspace::open_add as fn(&mut Workspace, &mut Context<Workspace>),
            ),
            (
                "new-environment",
                "New Environment",
                "workflow",
                Workspace::new_environment,
            ),
            (
                "new-group",
                "New Group",
                "new-tab",
                Workspace::open_create_group,
            ),
            (
                "clear-metadata",
                "Clear Metadata Cache",
                "refresh",
                Workspace::clear_metadata,
            ),
            (
                "undo-instance-trash",
                "Undo Move to Trash",
                "chevron-left",
                Workspace::undo_trash,
            ),
        ];
        let has_undo = self.sheep.can_undo_trash;
        let visible = actions.len() - usize::from(!has_undo);
        let mut items: Vec<_> = actions
            .into_iter()
            .take(visible)
            .filter(|(key, ..)| {
                self.sheep.creating.is_none() || !matches!(*key, "new-instance" | "new-group")
            })
            .map(|(key, label, icon, run)| MenuItem {
                key: key.into(),
                label,
                icon: Some(icon),
                action: Rc::new(move |workspace, _, cx| run(workspace, cx)),
            })
            .collect();
        items.insert(
            items.len() - 1 - usize::from(has_undo),
            MenuItem {
                key: "customize-background".into(),
                label: "Customize Background",
                icon: Some("appearance"),
                action: Rc::new(move |workspace, _, cx| {
                    if let Err(error) = workspace.open_background_editor(pane, cx) {
                        workspace.report_error(error.to_string(), cx);
                    }
                }),
            },
        );
        let height = context_menu::ROW_HEIGHT * items.len() as f32 + 10.;
        let position = gpui::point(
            at.x.min((bounds.right() - px(MENU_WIDTH)).max(bounds.origin.x)),
            at.y.min((bounds.bottom() - px(height)).max(bounds.origin.y)),
        );
        self.open_context_menu(
            pane,
            position,
            ("library-menu", "Library actions"),
            items,
            window,
            cx,
        );
        if let Some(menu) = &mut self.library_menu {
            menu.has_undo = Some(has_undo);
        }
    }

    fn open_context_menu(
        &mut self,
        pane: u64,
        position: Point<Pixels>,
        (kind, label): (&'static str, &'static str),
        items: Vec<MenuItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if items.is_empty() {
            return;
        }
        self.dismiss_library_menu(window, cx);
        let options: Vec<_> = items.iter().map(|_| cx.focus_handle()).collect();
        let previous_focus = window.focused(cx).unwrap_or_else(|| self.focus.clone());
        window.focus(&options[0], cx);
        self.library_menu = Some(LibraryMenu {
            pane,
            position,
            previous_focus,
            options,
            items,
            label,
            kind,
            scroll: ScrollHandle::new(),
            has_undo: None,
        });
        cx.notify();
    }

    pub(super) fn show_instance_context_menu(
        &mut self,
        pane: u64,
        id: &str,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use InstanceAction::*;
        let Some(instance) = self.instances.iter().find(|instance| instance.id == id) else {
            return;
        };
        let items = [
            ("launch", Launch),
            ("rename", Rename),
            ("edit", Edit),
            ("change-icon", ChangeIcon),
            ("change-group", ChangeGroup),
            ("delete", Delete),
        ]
        .into_iter()
        .filter(|(_, action)| self.instance_action_enabled(instance, *action))
        .map(|(key, action)| {
            let target = id.to_owned();
            MenuItem {
                key: key.into(),
                label: self.instance_action_label(id, action),
                icon: None,
                action: Rc::new(move |workspace, window, cx| {
                    workspace.run_instance_action(&target, action, window, cx)
                }),
            }
        })
        .collect();
        self.open_context_menu(
            pane,
            position,
            ("instance-context-menu", "Instance actions"),
            items,
            window,
            cx,
        );
    }

    fn rename_environment_dialog(
        &mut self,
        env: &super::super::environments::Environment,
        cx: &mut Context<Self>,
    ) {
        let target = match self.select_environment(env) {
            Ok(target) => Box::new(target),
            Err(error) => return self.report_error(error, cx),
        };
        let title = env.name.clone();
        let (key, label) = ("environment-rename", "Environment name");
        let name = cx.new(|cx| {
            super::super::input::TextInput::new(title, label, cx)
                .accessible_id(key)
                .accessible_label(translate(label))
        });
        cx.observe(&name, |_, _, cx| cx.notify()).detach();
        self.show_dialog(super::super::Dialog::RenameEnvironment { target, name }, cx);
    }

    pub(super) fn environment_menu(
        &mut self,
        pane: u64,
        target: &str,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_open_library_menu() || self.dialog.is_some() || self.palette.is_some() {
            return;
        }
        self.select_tab(Tab::Library(pane), cx);
        let kind = ("environment-menu", "Environment actions");
        let actions = [
            ("launch", "Launch"),
            ("edit", "Edit Environment"),
            ("rename", "Rename"),
            ("duplicate", "Duplicate"),
            ("export", "Export"),
            ("delete", "Delete"),
        ];
        let items = actions
            .iter()
            .map(|&(key, label)| {
                let id = target.to_owned();
                MenuItem {
                    key: key.into(),
                    label,
                    icon: None,
                    action: Rc::new(move |this, w, cx| {
                        let Some(env) = this
                            .environment_cards
                            .iter()
                            .find(|env| env.id == id)
                            .cloned()
                        else {
                            return;
                        };
                        match key {
                            "launch" => this.launch_environment(env, w, cx),
                            "edit" => this.edit_environment(env, cx),
                            "rename" => this.rename_environment_dialog(&env, cx),
                            "duplicate" => {
                                if let Err(error) = this
                                    .save_environment(None, &env.duplicate())
                                    .and_then(|()| this.refresh_environment_cards(cx))
                                {
                                    this.report_error(error, cx);
                                }
                            }
                            "export" => this.export_environment(env, cx),
                            "delete" => match this.select_environment(&env) {
                                Ok(target) => this.show_dialog(
                                    super::super::Dialog::DeleteEnvironment {
                                        target: Box::new(target),
                                    },
                                    cx,
                                ),
                                Err(error) => this.report_error(error, cx),
                            },
                            _ => unreachable!(),
                        }
                    }),
                }
            })
            .collect();
        self.open_context_menu(pane, position, kind, items, window, cx);
    }

    pub(super) fn show_group_context_menu(
        &mut self,
        name: &str,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Tab::Library(pane) = *self.tabs.selected() else {
            return;
        };
        if self.sheep.creating.is_some() {
            return;
        }
        let items = [
            ("add", "Add Instance"),
            ("add-environment", "Add Environment"),
            ("rename", "Rename Group"),
            ("remove", "Remove Group"),
        ]
        .into_iter()
        .take(if name.is_empty() { 2 } else { 4 })
        .map(|(key, label)| {
            let name = name.to_owned();
            MenuItem {
                key: key.into(),
                label,
                icon: None,
                action: Rc::new(move |workspace, _, cx| {
                    if !name.is_empty() && !workspace.groups.contains_key(&name) {
                        return;
                    }
                    match key {
                        "add" => workspace.open_add_in_group(&name, cx),
                        "add-environment" => workspace
                            .new_environment_in_group((!name.is_empty()).then(|| name.clone()), cx),
                        "rename" => workspace.open_rename_group(&name, cx),
                        "remove" => workspace.open_remove_group(&name, cx),
                        _ => {}
                    }
                }),
            }
        })
        .collect();
        self.open_context_menu(
            pane,
            position,
            ("group-context-menu", "Group actions"),
            items,
            window,
            cx,
        );
    }

    pub(super) fn dismiss_unavailable_library_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.library_menu.as_ref().is_some_and(|menu| {
            !self.can_open_library_menu()
                || menu
                    .has_undo
                    .is_some_and(|has_undo| has_undo != self.sheep.can_undo_trash)
                || self.tabs.selected() != &Tab::Library(menu.pane)
        }) {
            self.dismiss_library_menu(window, cx);
        }
    }

    fn dismiss_library_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.library_menu.take() {
            if menu.options.iter().any(|option| option.is_focused(window)) {
                window.focus(&menu.previous_focus, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn library_context_menu(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.library_menu.as_ref()?;
        let id = format!("pane/{}/{}", menu.pane, menu.kind);
        let popup = context_menu::surface(
            (menu.kind, menu.pane),
            id.clone(),
            translate(menu.label),
            MENU_WIDTH,
        )
        .max_h(window.viewport_size().height * 0.90)
        .overflow_y_scroll()
        .track_scroll(&menu.scroll)
        .on_mouse_down_out(cx.listener(|this, _, window, cx| {
            this.dismiss_library_menu(window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            let Some(menu) = this.library_menu.as_ref() else {
                return;
            };
            match event.keystroke.key.as_str() {
                "escape" => this.dismiss_library_menu(window, cx),
                "up" | "down" | "tab" => {
                    let current = menu
                        .options
                        .iter()
                        .position(|item| item.is_focused(window))
                        .unwrap_or(0);
                    let backwards = event.keystroke.key == "up"
                        || (event.keystroke.key == "tab" && event.keystroke.modifiers.shift);
                    let count = menu.options.len();
                    let next = (current + if backwards { count - 1 } else { 1 }) % count;
                    menu.scroll.scroll_to_item(next);
                    window.focus(&menu.options[next], cx);
                }
                "home" | "end" => {
                    let index = if event.keystroke.key == "home" {
                        0
                    } else {
                        menu.options.len() - 1
                    };
                    menu.scroll.scroll_to_item(index);
                    window.focus(&menu.options[index], cx);
                }
                _ => return,
            }
            window.prevent_default();
            cx.stop_propagation();
        }))
        .children(menu.items.iter().zip(&menu.options).map(|(item, focus)| {
            let label = translate(item.label);
            let run = item.action.clone();
            workspace_action(
                context_menu::row(item.key.clone(), label.clone(), true)
                    .accessibility_id(format!("{id}/{}", item.key))
                    .track_focus(focus)
                    .when_some(item.icon, |row, icon| {
                        row.child(glyph(icon, color("window.text").into()).size(px(14.)))
                    })
                    .child(label),
                move |this, window, cx| {
                    this.dismiss_library_menu(window, cx);
                    if this.can_open_library_menu() {
                        run(this, window, cx);
                    }
                },
                cx,
            )
        }));
        Some(
            div()
                .absolute()
                .child(deferred(context_menu::at(menu.position, popup)).with_priority(2))
                .into_any_element(),
        )
    }
}

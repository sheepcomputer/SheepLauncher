use super::*;
use crate::workspace::{
    instance_icons::{IconDialog, IconMenu},
    preferences::{shell, translate},
};

pub(in crate::workspace) fn icon_upload_hint(button: Stateful<Div>) -> Stateful<Div> {
    let hint = translate("Upload icon. Recomended 120x120.");
    crate::workspace::account_window::hint_above(button.aria_description(hint.clone()), hint)
}

pub(super) fn reveal_initial_icon(scroll: &ScrollHandle, index: usize) {
    if scroll.bounds().size.width == px(0.) {
        scroll.scroll_to_item(shell::PICKER_FIRST_ITEM + index);
    }
}

pub(super) fn icon_picker_row(
    scroll: &ScrollHandle,
    id: &'static str,
    track: &'static str,
    label: &'static str,
    cards: Vec<Stateful<Div>>,
    enabled: bool,
) -> Div {
    let region = scrollbar::Axis::Horizontal
        .region(id, scroll)
        .accessibility_id(id)
        .role(Role::Group)
        .aria_label(translate(label));
    let count = cards.len();
    shell::picker_panel(
        scroll,
        track,
        region,
        cards.into_iter().enumerate().map(|(index, tile)| {
            icon_navigation(
                tile,
                scroll,
                index,
                count,
                shell::PICKER_FIRST_ITEM,
                enabled,
            )
        }),
    )
}

pub(in crate::workspace) fn icon_import_tile(
    id: &'static str,
    label: SharedString,
) -> Stateful<Div> {
    div()
        .id(id)
        .accessibility_id(id)
        .role(Role::Button)
        .aria_label(label)
        .size(px(ICON_PICKER_TILE_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.))
        .border_1()
        .border_color(gpui::transparent_black())
        .text_color(color("window.text"))
        .child(
            div()
                .size(px(ICON_PICKER_PREVIEW_SIZE))
                .rounded(px(8.))
                .bg(color("window.text").opacity(0.11))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::icons::monochrome_glyph("new-tab").size(px(24.))),
        )
}

impl Workspace {
    pub(super) fn custom_instance_icons(&self, picker: &IconDialog, cx: &Context<Self>) -> Div {
        let enabled = !self.busy && !picker.loading && self.sheep_backend().is_some();
        let can_use =
            enabled && !picker.instance.locked && self.session_for(&picker.instance.id).is_none();
        let status = picker.status.filter(|_| !picker.loading);
        let upload = icon_import_tile("instance-icon-add", translate("Add Icon…"));
        let upload = if enabled {
            icon_upload_hint(workspace_button_action(
                upload.hover(|style| style.bg(color("window.hover"))),
                cx,
                |this, _, cx| this.choose_instance_icon_files(None, cx),
            ))
        } else {
            disabled_control(upload.opacity(theme::DISABLED_OPACITY))
        };
        let mut cards = vec![upload];
        cards.extend(picker.custom.iter().enumerate().map(|(index, icon)| {
            let id = format!("instance-icon-custom/{index}");
            let key = icon.key.clone();
            let checked = picker.selected == key;
            let expanded = picker.menu.as_ref().is_some_and(|menu| menu.key == key);
            let tile = div()
                .id(id.clone())
                .relative()
                .accessibility_id(id)
                .role(Role::RadioButton)
                .aria_label(key.clone())
                .aria_expanded(expanded)
                .aria_toggled(if checked {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(ICON_PICKER_TILE_SIZE))
                .rounded(px(10.))
                .border_1()
                .border_color(gpui::transparent_black())
                .when(checked, |tile| {
                    tile.bg(color("sidebar.selection"))
                        .border_color(color("window.accent"))
                })
                .when(!checked && can_use, |tile| {
                    tile.hover(|style| style.bg(color("window.hover")))
                })
                .child(
                    crate::icons::instance_thumbnail(icon.path.clone().into(), px(8.).into())
                        .size(px(ICON_PICKER_PREVIEW_SIZE)),
                );
            if !enabled {
                return disabled_control(tile);
            }
            let anchor = std::rc::Rc::new(std::cell::Cell::new(Point::default()));
            let bounds = anchor.clone();
            let keyboard = anchor.clone();
            let pointer_key = key.clone();
            let keyboard_key = key.clone();
            let owner = cx.weak_entity();
            let menu_key = key.clone();
            let tile = tile
                .child(
                    canvas(
                        move |rect, _, _| bounds.set(rect.bottom_left()),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        this.open_custom_icon_menu(&pointer_key, event.position, window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }),
                )
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "f10" && event.keystroke.modifiers.shift {
                        this.open_custom_icon_menu(&keyboard_key, keyboard.get(), window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }))
                .on_a11y_action(AccessibleAction::ShowContextMenu, move |_, window, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.open_custom_icon_menu(&menu_key, anchor.get(), window, cx);
                    });
                });
            if !can_use {
                return tile
                    .role(Role::Group)
                    .aria_description(translate(
                        "Icon selection unavailable. Open the context menu for icon actions.",
                    ))
                    .focusable()
                    .tab_stop(true);
            }
            workspace_button_action(tile, cx, move |this, _, cx| {
                this.select_instance_icon(&key, cx);
            })
        }));
        form()
            .child(
                section_title("Custom icons")
                    .id("instance-custom-icons-title")
                    .accessibility_id("instance-custom-icons-title")
                    .role(Role::Heading)
                    .aria_label(translate("Custom icons"))
                    .when(picker.loading, |title| {
                        title.a11y_synthetic_children(|tree| tree.parent_node().set_busy())
                    }),
            )
            .when_some(status, |body, status| {
                let label = translate(status);
                body.child(
                    div()
                        .id("instance-icon-status")
                        .accessibility_id("instance-icon-status")
                        .role(Role::Status)
                        .aria_label(label.clone())
                        .a11y_synthetic_children(|tree| {
                            tree.parent_node().set_live(accesskit::Live::Polite)
                        })
                        .text_sm()
                        .child(label),
                )
            })
            .child(icon_picker_row(
                &picker.custom_scroll,
                "instance-icon-custom-list",
                "instance-icon-custom-scrollbar",
                "Installed custom icons",
                cards,
                enabled,
            ))
    }

    fn open_custom_icon_menu(
        &mut self,
        key: &str,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Dialog::Icon(picker)) = &mut self.dialog else {
            return;
        };
        if self.busy || picker.loading || !picker.custom.iter().any(|icon| icon.key == key) {
            return;
        }
        let focus = [cx.focus_handle(), cx.focus_handle()];
        let replaceable = picker
            .custom
            .iter()
            .any(|icon| icon.key == key && icon.replaceable);
        let previous = window.focused(cx).unwrap_or_else(|| picker.focus.clone());
        window.focus(&focus[usize::from(!replaceable)], cx);
        picker.menu = Some(IconMenu {
            key: key.to_owned(),
            position,
            focus,
            previous,
        });
        cx.notify();
    }

    fn dismiss_custom_icon_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::Icon(picker)) = &mut self.dialog
            && let Some(menu) = picker.menu.take()
        {
            window.focus(&menu.previous, cx);
            cx.notify();
        }
    }

    pub(super) fn custom_icon_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let Some(Dialog::Icon(picker)) = &self.dialog else {
            return None;
        };
        let menu = picker.menu.as_ref()?;
        let replaceable = picker
            .custom
            .iter()
            .any(|icon| icon.key == menu.key && icon.replaceable);
        let popup = context_menu::surface(
            "instance-icon-menu",
            "instance-icon-menu",
            translate("Custom icon actions"),
            152.,
        )
        .on_mouse_down_out(cx.listener(|this, _, window, cx| {
            this.dismiss_custom_icon_menu(window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            let Some(Dialog::Icon(picker)) = &this.dialog else {
                return;
            };
            let Some(menu) = &picker.menu else {
                return;
            };
            match event.keystroke.key.as_str() {
                "escape" => this.dismiss_custom_icon_menu(window, cx),
                "up" | "down" | "tab" if replaceable => {
                    let index = usize::from(menu.focus[0].is_focused(window));
                    window.focus(&menu.focus[index], cx);
                }
                "home" if replaceable => window.focus(&menu.focus[0], cx),
                "up" | "down" | "tab" | "home" | "end" => window.focus(&menu.focus[1], cx),
                _ => return,
            }
            window.prevent_default();
            cx.stop_propagation();
        }))
        .children(
            [
                ("instance-icon-replace", "Replace", "refresh"),
                ("instance-icon-delete", "Delete", "delete"),
            ]
            .into_iter()
            .enumerate()
            .map(|(index, (id, label, icon))| {
                let key = menu.key.clone();
                let label = translate(label);
                let enabled = index == 1 || replaceable;
                let button = context_menu::row(id, label.clone(), enabled)
                    .accessibility_id(id)
                    .track_focus(&menu.focus[index])
                    .when(index == 1, |row| row.text_color(color("window.danger")))
                    .child(
                        glyph(
                            icon,
                            color(if index == 1 {
                                "window.danger"
                            } else {
                                "window.text"
                            })
                            .into(),
                        )
                        .size(px(14.)),
                    )
                    .child(label);
                if !enabled {
                    return disabled_control(
                        button.aria_description(translate("This icon format cannot be replaced.")),
                    );
                }
                workspace_button_action(button, cx, move |this, window, cx| {
                    this.dismiss_custom_icon_menu(window, cx);
                    if index == 0 {
                        this.choose_instance_icon_files(Some(key.clone()), cx);
                    } else {
                        this.remove_custom_icon(&key, cx);
                    }
                })
            }),
        );
        Some(
            gpui::deferred(context_menu::at(menu.position, popup))
                .with_priority(2)
                .into_any_element(),
        )
    }
}

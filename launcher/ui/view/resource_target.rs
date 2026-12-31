use gpui::{Context, Div, Role, Toggled, div, prelude::*, px};

use super::{
    Button, Dialog, INSTANCE_CORNER_RADIUS, Workspace, color, control, form, library_thumbnail,
    pane_units,
};
use crate::workspace::{
    preferences::{shell, translate},
    resource_target::{ResourceTarget, target_status},
    table,
};

fn checked(value: bool) -> Toggled {
    if value { Toggled::True } else { Toggled::False }
}

fn column_heading(id: &'static str, title: &str) -> Div {
    let label = translate(title);
    div().child(
        div()
            .id(id)
            .accessibility_id(id)
            .role(Role::Label)
            .aria_label(label.clone())
            .child(label),
    )
}

impl Workspace {
    pub(super) fn resource_target_body(&self, dialog: &ResourceTarget, cx: &Context<Self>) -> Div {
        if dialog.installed {
            return form().child(target_status("Resource imported."));
        }
        let target = match &dialog.result {
            None => return form().child(target_status("Identifying resource…")),
            Some(Err(error)) => return form().child(target_status(error.clone())),
            Some(Ok(target)) => target,
        };
        let list = dialog.visible(cx);
        let selected = dialog.chosen(cx);
        let ready = !self.busy;
        let grid = !dialog.list_view;
        let file = format!("File: {}", target.name);
        let modes = [
            ("resource-target-grid", "Grid view", false),
            ("resource-target-list", "List view", true),
        ];
        let switcher =
            div()
                .flex()
                .flex_none()
                .gap_1()
                .children(modes.map(|(id, label, list_view)| {
                    let active = dialog.list_view == list_view;
                    let button = control(id, label, ready)
                        .visual()
                        .role(Role::RadioButton)
                        .aria_toggled(checked(active))
                        .when(active, |button| {
                            button
                                .bg(color("window.selection"))
                                .border_color(color("window.accent"))
                        });
                    Button::new(button, ready).on_workspace_action(cx, move |this, _, cx| {
                        if let Some(Dialog::ResourceTarget(dialog)) = &mut this.dialog {
                            dialog.list_view = list_view;
                            cx.notify();
                        }
                    })
                }));
        let icons: std::collections::HashMap<_, _> = self
            .instances
            .iter()
            .map(|instance| (instance.id.as_str(), instance.icon_key.as_str()))
            .collect();
        let columns = |name: Div, version: Div| {
            [
                name.flex_1().min_w_0(),
                version.flex_none().w(px(100.)).truncate(),
            ]
        };
        let choices = list.iter().enumerate().map(|(row, &(index, instance))| {
            let id = format!("resource-target-instance-{index}");
            let chosen = selected == Some(index);
            let available = ready && instance.available;
            let key = icons.get(instance.id.as_str()).copied().unwrap_or("grass");
            let element = div()
                .id(id.clone())
                .accessibility_id(id)
                .role(Role::RadioButton)
                .aria_label(format!("{} · {}", instance.name, instance.game_version))
                .aria_toggled(checked(chosen))
                .when(!available, |row| {
                    row.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                })
                .rounded_md()
                .border_1()
                .border_color(gpui::transparent_black())
                .when(chosen, |row| {
                    row.bg(color("window.selection"))
                        .border_color(color("window.accent"))
                });
            let element = if grid {
                self.instance_card(
                    element,
                    div().child(
                        library_thumbnail(
                            self.launcher.as_ref(),
                            key,
                            pane_units(INSTANCE_CORNER_RADIUS),
                        )
                        .size_full(),
                    ),
                    Self::instance_title(instance.name.clone().into()),
                    chosen,
                    available,
                )
            } else {
                let name = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        library_thumbnail(self.launcher.as_ref(), key, px(4.))
                            .flex_none()
                            .size(px(22.)),
                    )
                    .child(Self::instance_title(instance.name.clone().into()).flex_1());
                element.child(
                    table::row(
                        cx,
                        columns(name, div().child(instance.game_version.clone())),
                    )
                    .when(chosen, |row| row.text_color(color("window.accentText"))),
                )
            };
            let choice =
                Button::new(element, available).on_workspace_action(cx, move |this, _, cx| {
                    if let Some(Dialog::ResourceTarget(dialog)) = &mut this.dialog {
                        dialog.selected = Some(index);
                        cx.notify();
                    }
                });
            if grid {
                choice
            } else {
                table::entry(("resource-target-row", index), row > 0, choice)
            }
        });
        let panel = table::card()
            .flex_none()
            .child(
                table::toolbar()
                    .child(shell::search_field(dialog.query.clone()).flex_1().min_w_0())
                    .child(switcher),
            )
            .when(!grid, |panel| {
                panel.child(table::header(columns(
                    column_heading("resource-target-heading-instance", "Instance"),
                    column_heading("resource-target-heading-version", "Version"),
                )))
            })
            .when(!list.is_empty() && selected.is_none(), |panel| {
                panel.child(
                    div()
                        .p_2()
                        .child(target_status("No available instances for this resource.")),
                )
            })
            .when(list.is_empty(), |panel| {
                panel.child(div().p_2().child(target_status("No matching instances.")))
            })
            .when(!list.is_empty(), |panel| {
                panel.child(
                    div()
                        .flex_none()
                        .w_full()
                        .when(grid, |items| items.grid().grid_cols(4).gap_2().p_2())
                        .when(!grid, |items| items.flex().flex_col())
                        .children(choices),
                )
            });
        form()
            .gap_2()
            .child(
                div()
                    .id("resource-target-file")
                    .accessibility_id("resource-target-file")
                    .role(Role::Label)
                    .aria_label(file.clone())
                    .text_size(px(12.))
                    .truncate()
                    .child(file),
            )
            .child(panel)
    }
}

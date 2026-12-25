use super::*;
use crate::workspace::{
    creation::archive_import::SOURCE as ARCHIVE_IMPORT, preferences::translate,
};

pub(in crate::workspace) const GROUP_WIDTH: f32 = 225.;
const GROUP_ROW_HEIGHT: f32 = 30.;
const GROUP_ROW_GAP: f32 = 4.;
const GROUP_MENU_HEIGHT: f32 = 240.;

pub(in crate::workspace) enum GroupEdit {
    ToggleMenu,
    New,
    Select(Option<String>),
    Cancel,
}

#[derive(Clone, Copy)]
pub(in crate::workspace) enum GroupPickerKind {
    Creation,
    Environment,
    Overview,
}

pub(in crate::workspace) struct GroupPicker<'a> {
    pub kind: GroupPickerKind,
    pub selected: Option<&'a str>,
    pub editing: Option<&'a gpui::Entity<crate::workspace::input::TextInput>>,
    pub open: bool,
    pub enabled: bool,
    pub scroll: &'a ScrollHandle,
}

impl GroupPicker<'_> {
    pub fn render<T: 'static>(
        &self,
        groups: impl Iterator<Item = String>,
        cx: &Context<T>,
        dismiss: fn(&mut T, &mut Context<T>),
        apply: impl Fn(&mut T, GroupEdit, &mut Window, &mut Context<T>) + Clone + 'static,
    ) -> Div {
        let (prefix, id, track) = match self.kind {
            GroupPickerKind::Creation => {
                ("creation", "add-instance-group", "creation-group-scrollbar")
            }
            GroupPickerKind::Environment => (
                "environment",
                "environment-group",
                "environment-group-scrollbar",
            ),
            GroupPickerKind::Overview => (
                "instance-overview",
                "instance-overview-group",
                "instance-overview-group-scrollbar",
            ),
        };
        if let Some(input) = self.editing {
            let field = input.read(cx);
            let name = field.value().trim().to_owned();
            let valid = self.enabled
                && !field.is_composing()
                && !name.is_empty()
                && !name.contains(char::is_control);
            let create_id = format!("{prefix}-new-group-create");
            let cancel_id = format!("{prefix}-new-group-cancel");
            let create = crate::workspace::editor::primary(create_id.clone(), "Create", valid)
                .h(px(22.))
                .px_2()
                .rounded(px(5.))
                .text_size(px(11.));
            let cancel = div()
                .id(cancel_id.clone())
                .role(Role::Button)
                .aria_label(translate("Cancel"))
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .size(px(22.))
                .rounded(px(5.))
                .border_1()
                .border_color(color("controls.divider"))
                .bg(color("controls.button"))
                .hover(|row| row.bg(color("controls.buttonHover")))
                .child(glyph("close-tab", color("window.text").into()).size(px(12.)));
            let confirm = apply.clone();
            let confirmed_name = name.clone();
            let cancel_action = apply.clone();
            return div()
                .h(px(30.))
                .flex()
                .items_center()
                .gap_1()
                .pl_2()
                .pr(px(3.))
                .rounded(px(5.))
                .border_1()
                .border_color(color("controls.inputBorder"))
                .bg(color("window.background"))
                .text_color(color("window.text"))
                .child(input.clone())
                .child(shell::dropdown_action(
                    create,
                    create_id,
                    valid,
                    false,
                    cx,
                    move |this, w, cx| {
                        confirm(this, GroupEdit::Select(Some(confirmed_name.clone())), w, cx);
                    },
                ))
                .child(shell::dropdown_action(
                    cancel,
                    cancel_id,
                    self.enabled,
                    false,
                    cx,
                    move |this, w, cx| {
                        cancel_action(this, GroupEdit::Cancel, w, cx);
                    },
                ))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                    if !event.keystroke.modifiers.modified() && !event.is_held {
                        match event.keystroke.key.as_str() {
                            "escape" => apply(this, GroupEdit::Cancel, w, cx),
                            "enter" | "return" if valid => {
                                apply(this, GroupEdit::Select(Some(name.clone())), w, cx)
                            }
                            "enter" | "return" => {}
                            _ => return,
                        }
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                }));
        }
        let value = self
            .selected
            .filter(|name| !name.is_empty())
            .map_or_else(|| translate("Ungrouped"), |name| name.to_owned().into());
        let trigger = if matches!(self.kind, GroupPickerKind::Overview) {
            let label = translate("Change group");
            shell::setting_row()
                .id(id)
                .role(Role::Button)
                .aria_label(label.clone())
                .aria_description(value.clone())
                .aria_expanded(self.open)
                .child(label)
                .child(
                    div()
                        .ml_auto()
                        .min_w_0()
                        .truncate()
                        .text_color(color("window.mutedText"))
                        .child(value),
                )
        } else {
            dropdown_trigger(id, translate("Group"), value, self.open)
        };
        let toggle = apply.clone();
        let trigger = shell::dropdown_action(
            trigger,
            id,
            self.enabled,
            self.open,
            cx,
            move |this, w, cx| toggle(this, GroupEdit::ToggleMenu, w, cx),
        );
        let menu = self.open.then(|| {
            let row_id = |key: &str| match self.kind {
                GroupPickerKind::Environment => format!("environment-group-{key}"),
                _ => format!("{prefix}-group/{key}"),
            };
            let mut rows = vec![("ungrouped".to_owned(), None, translate("Ungrouped"))];
            rows.extend(
                groups
                    .enumerate()
                    .map(|(index, name)| (index.to_string(), Some(name.clone()), name.into())),
            );
            let count = rows.len() as f32;
            let scrolls =
                count * GROUP_ROW_HEIGHT + (count - 1.) * GROUP_ROW_GAP > GROUP_MENU_HEIGHT;
            let choices = div()
                .id(format!("{prefix}-group-choices"))
                .accessibility_id(format!("{prefix}-group-choices"))
                .role(Role::RadioGroup)
                .aria_label(translate("Group"))
                .flex()
                .flex_col()
                .gap(px(GROUP_ROW_GAP))
                .when(scrolls, |row| row.pr_3())
                .max_h(px(GROUP_MENU_HEIGHT))
                .overflow_y_scroll()
                .track_scroll(self.scroll)
                .children(rows.into_iter().map(|(key, group, label)| {
                    let id = row_id(&key);
                    let checked = group.as_deref() == self.selected;
                    let row = menu_choice(id.clone(), label, checked)
                        .h(px(GROUP_ROW_HEIGHT))
                        .py_0();
                    let select = apply.clone();
                    shell::dropdown_action(row, id, self.enabled, false, cx, move |this, w, cx| {
                        select(this, GroupEdit::Select(group.clone()), w, cx);
                    })
                }));
            let new_id = row_id("new");
            let new = crate::workspace::editor::primary(new_id.clone(), "New Group…", self.enabled)
                .relative()
                .justify_start()
                .pl(px(28.))
                .child(
                    glyph("new-tab", color("controls.primaryText").into())
                        .absolute()
                        .left(px(8.))
                        .top(px(7.))
                        .size(px(15.)),
                );
            let start = apply.clone();
            div()
                .flex()
                .flex_col()
                .child(with_scrollbar(track, self.scroll, choices).flex_none())
                .child(
                    div()
                        .mt_1()
                        .pt_1()
                        .border_t_1()
                        .border_color(color("controls.divider"))
                        .child(shell::dropdown_action(
                            new,
                            new_id,
                            self.enabled,
                            false,
                            cx,
                            move |this, w, cx| start(this, GroupEdit::New, w, cx),
                        )),
                )
        });
        dropdown_menu(trigger, menu, GROUP_WIDTH, cx, dismiss)
    }
}

pub(in crate::workspace) fn overview_identity_card(
    icon: Div,
    name: impl IntoElement,
    group: Div,
) -> Div {
    card()
        .child(
            div()
                .flex()
                .items_end()
                .gap_3()
                .child(icon)
                .child(field("Name", name)),
        )
        .child(shell::card_row(true).pb_0().child(group))
}

pub(in crate::workspace) fn identity_card(
    icon: Option<Div>,
    name: impl IntoElement,
    option_label: &'static str,
    option: impl IntoElement,
) -> Div {
    card().child(
        div()
            .flex()
            .items_end()
            .gap_3()
            .children(icon)
            .child(field("Name", name))
            .child(
                div()
                    .flex()
                    .w(px(GROUP_WIDTH))
                    .flex_none()
                    .child(field(option_label, option)),
            ),
    )
}

impl Workspace {
    pub(super) fn creation_identity(&self, cx: &Context<Self>) -> Div {
        let Some(Dialog::Add {
            name,
            group,
            creation,
            ..
        }) = self.creation_dialog()
        else {
            return div();
        };
        let archive = creation.source == ARCHIVE_IMPORT;
        let locked = archive && self.busy;
        let group_control = if locked && creation.editing_group {
            Self::archive_locked_text(
                "creation-new-group-name",
                "New group name",
                creation.new_group.read(cx).value().to_owned().into(),
            )
            .into_any_element()
        } else {
            GroupPicker {
                kind: GroupPickerKind::Creation,
                selected: group.as_deref(),
                editing: creation.editing_group.then_some(&creation.new_group),
                open: creation.choosing_group,
                enabled: !self.busy,
                scroll: &creation.group_scroll,
            }
            .render(
                self.groups.keys().cloned(),
                cx,
                |this, cx| {
                    if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                        creation.choosing_group = false;
                        cx.notify();
                    }
                },
                Self::edit_creation_group,
            )
            .into_any_element()
        };
        let name = if locked {
            Self::archive_locked_text(
                "creation-instance-name",
                "Instance name",
                name.read(cx).value().to_owned().into(),
            )
            .into_any_element()
        } else {
            name.clone().into_any_element()
        };
        identity_card(
            (!archive).then(|| self.creation_icon_control(creation, cx)),
            name,
            if creation.editing_group {
                "New Group"
            } else {
                "Group"
            },
            group_control,
        )
    }

    fn edit_creation_group(
        &mut self,
        action: GroupEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let Some(Dialog::Add {
            name,
            creation,
            group,
            ..
        }) = self.creation_dialog_mut()
        else {
            return;
        };
        creation.choosing_root = false;
        creation.ftb_app.choosing_sort = false;
        creation.choosing_group =
            matches!(action, GroupEdit::ToggleMenu) && !creation.choosing_group;
        if !matches!(action, GroupEdit::ToggleMenu) {
            creation.editing_group = matches!(action, GroupEdit::New);
            if let GroupEdit::Select(value) = action {
                *group = value;
            }
            let focus = if creation.editing_group {
                creation
                    .new_group
                    .update(cx, |input, cx| input.set_value(String::new(), cx));
                &creation.new_group
            } else {
                name
            };
            window.focus(&focus.read(cx).focus_handle(), cx);
        }
        self.clear_creation_error();
        cx.notify();
    }
}

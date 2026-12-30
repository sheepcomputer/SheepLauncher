use super::*;
use crate::backend::Backend;
use crate::workspace::{
    Tab,
    creation::{CreationIconPicker, feedback::CreationPreview},
    environments::{PendingEnvironment, create_definition, save_memberships},
    instance_icons::{import_icon, prompt_icon_files},
    view::{
        add::{GroupEdit, GroupPicker, GroupPickerKind, identity_card, popup_card, section},
        creation_icon::{EDIT_ICON_GROUP, editable_icon_frame},
        instance_icons::{icon_import_tile, icon_upload_hint},
    },
};

impl EnvironmentWindow {
    pub(super) fn create_environment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &self.draft else { return };
        if self.busy
            || self.icon_picker.is_some()
            || draft.editing_group
            || draft.mode != DraftMode::Create
            || draft.composing(cx)
        {
            return;
        }
        let env = draft.value(cx);
        if let Err(error) = self.validate(&env, cx) {
            self.error(error, cx);
            cx.notify();
            return;
        }
        let start = self
            .owner
            .update(cx, |workspace, cx| {
                if workspace.creating_environment.is_some() {
                    return Err("An environment is already being created.".to_owned());
                }
                workspace.check_environment_group(env.group.as_deref())?;
                let directory = workspace.environment_directory()?;
                let group = env.group.clone().unwrap_or_default();
                let backend = if !group.is_empty() && !workspace.groups.contains_key(&group) {
                    if !draft.creating_group {
                        return Err("Choose an available group.".to_owned());
                    }
                    Some(
                        workspace
                            .sheep_backend()
                            .cloned()
                            .ok_or("Could not create the group.")?,
                    )
                } else {
                    None
                };
                if !matches!(workspace.tabs.selected(), Tab::Library(_)) {
                    workspace.open_library_tab(cx);
                }
                let Tab::Library(pane) = *workspace.tabs.selected() else {
                    return Err("Could not open the library.".to_owned());
                };
                let artwork = crate::icons::library_icon_source(
                    workspace.workspace_store(),
                    workspace.environment_icon_key(&env),
                );
                workspace.creating_environment = Some(PendingEnvironment {
                    id: env.id.clone(),
                    group: group.clone(),
                    preview: CreationPreview::new(env.name.clone(), artwork, pane),
                });
                cx.notify();
                Ok((
                    directory,
                    backend,
                    group,
                    workspace.home,
                    workspace.background_writes.clone(),
                ))
            })
            .map_err(|e| e.to_string())
            .and_then(|result| result);
        let (directory, backend, group, home, writes) = match start {
            Ok(start) => start,
            Err(error) => {
                self.error(error, cx);
                cx.notify();
                return;
            }
        };
        self.busy = true;
        self.error = None;
        self.menu = None;
        cx.notify();
        let owner = self.owner.clone();
        cx.spawn_in(window, async move |view, cx| {
            let created_group = backend.is_some();
            let value = env.clone();
            let result = if let Some(backend) = backend {
                let save =
                    move |_: &sheep_engine::GroupChange| create_definition(&directory, &value);
                backend
                    .run(
                        Backend::edit_group_and_save,
                        (sheep_engine::GroupChange::Create(group.clone()), save),
                    )
                    .await
                    .map(|_| ())
            } else {
                cx.background_spawn(
                    async move { writes.run(|| create_definition(&directory, &value)) },
                )
                .await
            };
            let saved = result.is_ok();
            let _ = owner.update(cx, |workspace, cx| {
                if workspace
                    .creating_environment
                    .as_ref()
                    .is_some_and(|pending| pending.id == env.id)
                {
                    workspace.creating_environment = None;
                }
                if saved && created_group {
                    workspace.groups.entry(group).or_insert(false);
                    workspace.discover_sheep(cx);
                }
                cx.notify();
            });
            if saved {
                let _ = home.update(cx, |workspace, home, cx| {
                    workspace.show_created_environment(env, home, cx)
                });
            }
            let _ = view.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => {
                        this.draft = None;
                        window.remove_window();
                    }
                    Err(error) => this.error(error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn suggested_name(&self) -> String {
        let base = translate("Environment");
        let mut name = base.to_string();
        let mut index = 2;
        while self
            .list
            .iter()
            .any(|env| env.name.eq_ignore_ascii_case(&name))
        {
            name = format!("{base} {index}");
            index += 1;
        }
        name
    }

    pub(super) fn identity_section(&self, draft: &Draft, cx: &Context<Self>) -> Div {
        let mut groups = self
            .owner
            .read_with(cx, |workspace, _| {
                workspace.groups.keys().cloned().collect::<Vec<_>>()
            })
            .unwrap_or_default();
        groups.sort_by_cached_key(|name| name.to_lowercase());
        let selector = GroupPicker {
            kind: GroupPickerKind::Environment,
            selected: draft.env.group.as_deref(),
            editing: draft.new_group.as_ref().filter(|_| draft.editing_group),
            open: self.menu.as_deref() == Some("environment-group"),
            enabled: !self.busy,
            scroll: &draft.group_scroll,
        }
        .render(groups.into_iter(), cx, Self::dismiss_menu, Self::edit_group);
        let (icon, name) = if draft.mode == DraftMode::Create {
            (
                self.creation_icon(draft, cx),
                div().child(draft.name.clone()),
            )
        } else {
            let name = div()
                .id("environment-overview-name")
                .accessibility_id("environment-overview-name")
                .role(Role::Group)
                .aria_label(draft.name.read(cx).value().to_owned())
                .child(draft.name.clone());
            (
                self.artwork(&draft.env, cx).size(px(53.)).flex_none(),
                div().child(name),
            )
        };
        section(
            translate("Environment"),
            identity_card(
                Some(icon),
                name,
                if draft.editing_group {
                    "New Group"
                } else {
                    "Group"
                },
                selector,
            ),
        )
    }

    fn creation_icon(&self, draft: &Draft, cx: &Context<Self>) -> Div {
        let key = draft.env.icon_key.as_deref().unwrap_or("grass");
        let label = if key == "grass" {
            "Sheep"
        } else {
            crate::icons::gradient_label(key).unwrap_or(key)
        };
        let id = "environment-icon-open";
        let icon = editable_icon_frame(self.artwork(&draft.env, cx), false)
            .size(px(53.))
            .p_0()
            .border_0()
            .id(id)
            .role(Role::Button)
            .aria_label(format!("Environment icon: {label}"))
            .aria_expanded(self.icon_picker.is_some())
            .group(EDIT_ICON_GROUP);
        let icon = shell::dropdown_action(
            icon,
            id,
            !self.busy && self.icon_picker.is_none(),
            false,
            cx,
            Self::open_icon,
        );
        div().flex_none().child(icon)
    }

    fn edit_group(&mut self, action: GroupEdit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.draft else { return };
        if self.busy || !matches!(draft.mode, DraftMode::Edit | DraftMode::Create) {
            return;
        }
        self.menu = (matches!(action, GroupEdit::ToggleMenu)
            && self.menu.as_deref() != Some("environment-group"))
        .then(|| "environment-group".to_owned());
        if !matches!(action, GroupEdit::ToggleMenu) {
            let editing = matches!(action, GroupEdit::New);
            if let GroupEdit::Select(value) = action {
                if draft.mode == DraftMode::Edit {
                    let id = draft.env.id.clone();
                    let new_group = draft.editing_group;
                    draft.editing_group = false;
                    window.focus(&self.focus, cx);
                    self.change_group(id, value, new_group, cx);
                    return;
                }
                draft.creating_group = draft.editing_group;
                draft.env.group = value;
            }
            draft.editing_group = editing;
            let focus =
                if let Some(input) = draft.new_group.as_ref().filter(|_| draft.editing_group) {
                    input.update(cx, |input, cx| input.set_value(String::new(), cx));
                    input
                } else {
                    &draft.name
                };
            window.focus(&focus.read(cx).focus_handle(), cx);
        }
        self.error = None;
        cx.notify();
    }

    fn change_group(
        &mut self,
        id: String,
        group: Option<String>,
        new_group: bool,
        cx: &mut Context<Self>,
    ) {
        let result = self
            .owner
            .read_with(cx, |workspace, _| {
                workspace.check_environment_group(group.as_deref())?;
                if let Some(name) = &group
                    && !workspace.groups.contains_key(name)
                {
                    if !new_group {
                        return Err("Choose an available group.".to_owned());
                    }
                    let backend = workspace
                        .sheep_backend()
                        .cloned()
                        .ok_or("Could not create the group.")?;
                    let previous = workspace
                        .environment_cards
                        .iter()
                        .find(|env| env.id == id)
                        .cloned()
                        .ok_or("Environment not found.")?;
                    return Ok(Some((
                        backend,
                        workspace.environment_directory()?,
                        previous,
                        name.clone(),
                    )));
                }
                Ok(None)
            })
            .map_err(|e| e.to_string())
            .and_then(|value| value);
        let backend = match result {
            Ok(backend) => backend,
            Err(error) => {
                self.error(error, cx);
                cx.notify();
                return;
            }
        };
        self.busy = true;
        self.error = None;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = if let Some((backend, directory, previous, name)) = backend {
                let change = sheep_engine::GroupChange::Create(name.clone());
                let save = move |_: &sheep_engine::GroupChange| {
                    save_memberships(&directory, &[previous], Some(&name))
                };
                backend
                    .run(Backend::edit_group_and_save, (change, save))
                    .await
                    .map(Some)
            } else {
                Ok(None)
            };
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                let result = result.and_then(|created| {
                    this.owner
                        .update(cx, |workspace, cx| {
                            if let Some(sheep_engine::GroupChange::Create(name)) = created {
                                workspace.groups.entry(name).or_insert(false);
                                workspace.discover_sheep(cx);
                                return workspace.refresh_environment_cards(cx);
                            }
                            workspace.update_environment_card(&id, |env| env.group = group, cx)
                        })
                        .map_err(|e| e.to_string())?
                });
                if let Err(error) = result {
                    this.error(error, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_icon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &self.draft else { return };
        self.menu = None;
        let focus = cx.focus_handle();
        let previous_focus = window.focused(cx);
        window.focus(&focus, cx);
        self.icon_picker = Some(CreationIconPicker {
            focus,
            previous_focus,
            importing: false,
            error: None,
            selected: draft.env.icon_key.clone(),
            built_in_scroll: ScrollHandle::new(),
            custom_scroll: ScrollHandle::new(),
        });
        cx.notify();
    }

    pub(super) fn finish_icon(
        &mut self,
        accept: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .icon_picker
            .as_ref()
            .is_some_and(|picker| picker.importing)
        {
            return;
        }
        let Some(picker) = self.icon_picker.take() else {
            return;
        };
        if accept && let Some(draft) = &mut self.draft {
            draft.env.icon_key = picker.selected;
        }
        window.focus(picker.previous_focus.as_ref().unwrap_or(&self.focus), cx);
        cx.notify();
    }

    fn upload_icon(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Ok(Some(backend)) = self
            .owner
            .read_with(cx, |workspace, _| workspace.sheep_backend().cloned())
        else {
            return;
        };
        let Some(picker) = &mut self.icon_picker else {
            return;
        };
        if picker.importing {
            return;
        }
        picker.importing = true;
        picker.error = None;
        let prompt = prompt_icon_files(cx, false);
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = import_icon(&backend, prompt).await;
            let _ = view.update(cx, |this, cx| {
                let selection = this
                    .owner
                    .update(cx, |workspace, cx| {
                        let selection = workspace.install_imported_icon(result);
                        cx.notify();
                        selection
                    })
                    .map_err(|e| e.to_string())
                    .and_then(|result| result);
                let Some(picker) = &mut this.icon_picker else {
                    return;
                };
                picker.importing = false;
                match selection {
                    Ok(Some((key, index))) => {
                        picker.selected = Some(key);
                        picker
                            .custom_scroll
                            .scroll_to_item(shell::PICKER_FIRST_ITEM + 1 + index);
                    }
                    Ok(None) => {}
                    Err(error) => picker.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn icon_dialog(&self, window: &Window, cx: &Context<Self>) -> Option<Div> {
        let picker = self.icon_picker.as_ref()?;
        let owner = self.owner.upgrade()?;
        let workspace = owner.read(cx);
        let enabled = !picker.importing;
        let import = icon_import_tile(
            "environment-icon-import",
            translate(if enabled {
                "Import Icon…"
            } else {
                "Importing icon…"
            }),
        );
        let import = icon_upload_hint(shell::dropdown_action(
            import.hover(|s| s.bg(color("window.hover"))),
            "environment-icon-import",
            enabled && workspace.sheep_backend().is_some(),
            false,
            cx,
            Self::upload_icon,
        ));
        let choices =
            workspace.creation_icon_choices(picker, None, import, enabled, |tile, id, key| {
                shell::dropdown_action(tile, id, enabled, false, cx, move |this, _, cx| {
                    if let Some(picker) = &mut this.icon_picker {
                        picker.selected.clone_from(&key);
                        picker.error = None;
                        cx.notify();
                    }
                })
            });
        let focus = picker.focus.clone();
        let menu = column()
            .id("environment-icon-dialog")
            .accessibility_id("environment-icon-dialog")
            .role(Role::Dialog)
            .aria_label("Environment Icon")
            .track_focus(&picker.focus)
            .tab_group()
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => this.finish_icon(false, window, cx),
                    "enter" if !event.is_held && !event.keystroke.modifiers.modified() => {
                        this.finish_icon(true, window, cx)
                    }
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev(cx);
                        } else {
                            window.focus_next(cx);
                        }
                        if !focus.contains_focused(window, cx) {
                            window.focus(&focus, cx);
                        }
                    }
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
            }))
            .p_1()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(translate("Environment Icon")),
            )
            .child(choices)
            .when_some(picker.error.clone(), |menu, error| {
                menu.child(
                    div()
                        .id("environment-icon-error")
                        .accessibility_id("environment-icon-error")
                        .role(Role::Alert)
                        .aria_label(error.clone())
                        .child(error),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(shell::dropdown_action(
                        button("environment-icon-cancel", "Cancel", enabled),
                        "environment-icon-cancel",
                        enabled,
                        false,
                        cx,
                        |this, w, cx| this.finish_icon(false, w, cx),
                    ))
                    .child(shell::dropdown_action(
                        primary("environment-icon-use", "Use Icon", enabled),
                        "environment-icon-use",
                        enabled,
                        false,
                        cx,
                        |this, w, cx| this.finish_icon(true, w, cx),
                    )),
            );
        let popup = popup_card(menu, 640., cx, |this, w, cx| this.finish_icon(false, w, cx));
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .items_center()
                .p_4()
                .occlude()
                .child(
                    popup
                        .max_w_full()
                        .max_h(window.viewport_size().height - px(32.))
                        .id("environment-icon-popup")
                        .overflow_y_scroll(),
                ),
        )
    }
}

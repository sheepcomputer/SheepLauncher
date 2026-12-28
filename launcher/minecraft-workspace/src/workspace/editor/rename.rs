use super::*;
use crate::backend::Backend;
use crate::workspace::{
    notification::Notification,
    view::add::{GroupEdit, GroupPicker, GroupPickerKind, overview_identity_card, section},
};

pub(super) struct Group {
    open: bool,
    editing: bool,
    name: Entity<TextInput>,
    scroll: ScrollHandle,
}

impl Group {
    pub(super) fn new(cx: &mut Context<Editor>) -> Self {
        let name = cx.new(|cx| {
            TextInput::new("", "Group name", cx)
                .inline()
                .accessible_label(translate("New group name"))
                .accessible_id("instance-overview-new-group-name")
        });
        cx.observe(&name, |_, _, cx| cx.notify()).detach();
        Self {
            open: false,
            editing: false,
            name,
            scroll: ScrollHandle::new(),
        }
    }

    pub(super) fn close(&mut self) -> bool {
        let was_open = self.open || self.editing;
        self.open = false;
        self.editing = false;
        was_open
    }
}

pub(super) struct Rename {
    pub(super) name: Entity<TextInput>,
    pub(super) saving: bool,
    pub(super) close_after_save: bool,
    focus: FocusHandle,
    _focus_out: gpui::Subscription,
    folder: bool,
    choose_folder: bool,
    error: Option<String>,
}

impl Rename {
    pub(super) fn new(
        instance: &Instance,
        workspace: &Entity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Editor>,
    ) -> Self {
        let mode = workspace
            .read(cx)
            .workspace_store()
            .and_then(|store| store.read_preferences().ok())
            .and_then(|settings| crate::client::setting(&settings, "InstRenamingMode"));
        let name = cx.new(|cx| {
            TextInput::new(&instance.name, "Name", cx)
                .accessible_label(translate("Name"))
                .accessible_id("rename-instance-name")
        });
        let owner = workspace.downgrade();
        cx.observe(&name, move |editor: &mut Editor, input, cx| {
            let input = input.read(cx);
            if input.is_composing() {
                return;
            }
            let value = input.value().trim();
            let preview = (!value.is_empty()
                && !value.contains(char::is_control)
                && value != editor.instance.name)
                .then(|| value.to_owned());
            let uuid = editor.instance.uuid.clone();
            let _ = owner.update(cx, |workspace, cx| {
                workspace.preview_instance_name(uuid, preview, cx)
            });
            editor.rename.error = None;
            cx.notify();
        })
        .detach();
        let owner = workspace.downgrade();
        cx.on_release(move |editor, app| {
            let uuid = editor.instance.uuid.clone();
            let owner = owner.clone();
            app.defer(move |app| {
                let _ = owner.update(app, |workspace, cx| {
                    workspace.preview_instance_name(uuid, None, cx)
                });
            });
        })
        .detach();
        let focus = cx.focus_handle();
        let focus_out = cx.on_focus_out(&focus, window, |editor, _, window, cx| {
            if editor.rename.error.is_none() {
                editor.submit_name(window, cx);
            }
        });
        Self {
            name,
            saving: false,
            close_after_save: false,
            focus,
            _focus_out: focus_out,
            folder: mode.as_deref() == Some("PhysicalDir"),
            choose_folder: !matches!(mode.as_deref(), Some("PhysicalDir" | "MetadataOnly")),
            error: None,
        }
    }

    pub(super) fn dirty(&self, instance: &Instance, cx: &Context<Editor>) -> bool {
        self.name.read(cx).value() != instance.name
    }
}

impl Workspace {
    pub(in crate::workspace) fn displayed_instance_name<'a>(
        &'a self,
        instance: &'a Instance,
    ) -> &'a str {
        self.instance_name_previews
            .get(&instance.uuid)
            .map_or(instance.name.as_str(), String::as_str)
    }

    fn preview_instance_name(
        &mut self,
        uuid: String,
        preview: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.instance_name_previews.get(&uuid) == preview.as_ref() {
            return;
        }
        if let Some(name) = preview {
            self.instance_name_previews.insert(uuid, name);
        } else {
            self.instance_name_previews.remove(&uuid);
        }
        cx.notify();
    }
}

impl Editor {
    pub(super) fn focus_overview(
        &mut self,
        focus: OverviewFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Overview || !self.editable() {
            return;
        }
        self.overview_scroll.set_offset(Default::default());
        self.group.close();
        match focus {
            OverviewFocus::Name => self.focus_name(window, cx),
            OverviewFocus::Group => self.edit_group(GroupEdit::ToggleMenu, window, cx),
            OverviewFocus::NewGroup => self.edit_group(GroupEdit::New, window, cx),
        }
    }

    fn edit_group(&mut self, action: GroupEdit, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editable() || self.rename.saving {
            return;
        }
        match action {
            GroupEdit::ToggleMenu => self.group.open = !self.group.open,
            GroupEdit::New => {
                self.group.open = false;
                self.group.editing = true;
                self.group
                    .name
                    .update(cx, |input, cx| input.set_value(String::new(), cx));
                window.focus(&self.group.name.read(cx).focus_handle(), cx);
            }
            GroupEdit::Select(group) => {
                let id = self.instance.id.clone();
                let name = group.unwrap_or_default();
                let _ = self.home.update(cx, |workspace, _, cx| {
                    workspace.move_to_group(&id, &name, cx)
                });
                self.group.close();
                window.focus(&self.focus, cx);
            }
            GroupEdit::Cancel => {
                self.group.close();
                window.focus(&self.focus, cx);
            }
        }
        cx.notify();
    }

    fn group_picker(&self, cx: &Context<Self>) -> Div {
        let workspace = self.home.read(cx).ok();
        let groups = workspace.into_iter().flat_map(|w| w.groups.keys().cloned());
        GroupPicker {
            kind: GroupPickerKind::Overview,
            selected: self.instance.group.as_deref(),
            editing: self.group.editing.then_some(&self.group.name),
            open: self.group.open,
            enabled: self.editable() && !self.rename.saving && workspace.is_some_and(|w| !w.busy),
            scroll: &self.group.scroll,
        }
        .render(
            groups,
            cx,
            |editor, cx| {
                editor.group.close();
                cx.notify();
            },
            Self::edit_group,
        )
    }

    pub(super) fn focus_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Overview && self.editable() && !self.rename.saving {
            self.overview_scroll.set_offset(Default::default());
            window.focus(&self.rename.name.read(cx).focus_handle(), cx);
            self.rename
                .name
                .update(cx, |input, cx| input.select_all(window, cx));
        }
    }

    pub(super) fn can_rename(&self, cx: &Context<Self>) -> bool {
        let input = self.rename.name.read(cx);
        let name = input.value().trim();
        self.editable()
            && !self.rename.saving
            && self.settings.saving.is_none()
            && !self.content.saving
            && self.details.saving.is_none()
            && !self.installing_instance_java()
            && !self.downloading_version_files()
            && !self.applying_resource_updates()
            && !input.is_composing()
            && !name.is_empty()
            && !name.contains(char::is_control)
            && name != self.instance.name
    }

    fn reset_name(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.rename.saving {
            return;
        }
        self.rename.name.update(cx, |input, cx| {
            input.set_value(self.instance.name.clone(), cx)
        });
        self.rename.error = None;
        cx.notify();
    }

    pub(super) fn submit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_rename(cx) {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let home = self.home;
        let start = home
            .update(cx, |workspace, _, cx| {
                workspace.begin_instance_rename(&self.instance, cx)
            })
            .map_err(|error| error.to_string())
            .and_then(|value| value);
        if let Err(error) = start {
            self.rename.error = Some(error);
            cx.notify();
            return;
        }
        let id = self.instance.id.clone();
        let name = self.rename.name.read(cx).value().trim().to_owned();
        let change = sheep_engine::RenameInstance {
            name: name.clone(),
            rename_folder: self.rename.folder,
        };
        let queued = backend.queue(Backend::rename_instance, change);
        self.rename.saving = true;
        self.rename.error = None;
        if self.rename.name.read(cx).focus_handle().is_focused(window) {
            window.focus(&self.focus, cx);
        }
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let reply = match queued {
                Ok(receiver) => receiver.recv().await.unwrap_or_else(|_| {
                    Err("The launcher closed while renaming the instance.".into())
                }),
                Err(error) => Err(error),
            };
            let result = home
                .update(cx, |workspace, _, cx| {
                    workspace.finish_instance_rename(&id, &name, reply, cx)
                })
                .map_err(|error| error.to_string())
                .and_then(|value| value);
            let _ = view.update_in(cx, |editor, window, cx| {
                editor.rename.saving = false;
                let close = std::mem::take(&mut editor.rename.close_after_save);
                match result {
                    Ok(instance) => {
                        if let Some(engine) = &editor.backend {
                            editor.backend =
                                Some(std::sync::Arc::new(engine.for_editor(&instance)));
                        }
                        editor.directory.clone_from(&instance.path);
                        editor.instance = instance;
                        editor.reset_name(window, cx);
                        window
                            .set_window_title(&format!("Edit Instance — {}", editor.instance.name));
                        if close && editor.try_close(window, cx) {
                            window.remove_window();
                        }
                    }
                    Err(error) => {
                        editor.rename.error = Some(error);
                        editor.focus_name(window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn name_card(&self, artwork: Div, cx: &Context<Self>) -> Div {
        let enabled = self.editable() && !self.rename.saving;
        let id = "rename-instance-folder";
        let toggle = content::resource_checkbox(
            id,
            if self.rename.folder {
                accesskit::Toggled::True
            } else {
                accesskit::Toggled::False
            },
            enabled && self.rename.choose_folder,
        )
        .aria_label(translate("Rename instance folder"))
        .flex_none()
        .h(px(30.))
        .px_2()
        .rounded(px(6.))
        .border_color(color("controls.divider"))
        .bg(color("controls.button"))
        .when(enabled && self.rename.choose_folder, |button| {
            button.hover(|button| button.bg(color("controls.buttonHover")))
        })
        .child(translate("Rename instance folder"));
        let toggle = shell::dropdown_action(
            toggle,
            id,
            enabled && self.rename.choose_folder,
            false,
            cx,
            |editor, _, cx| {
                editor.rename.folder = !editor.rename.folder;
                editor.rename.error = None;
                cx.notify();
            },
        );
        let field = if enabled {
            self.rename.name.clone().into_any_element()
        } else {
            super::super::view::disabled_control(
                div()
                    .id("rename-instance-name")
                    .accessibility_id("rename-instance-name")
                    .role(Role::TextInput)
                    .aria_label(translate("Name"))
                    .aria_value(self.rename.name.read(cx).value().to_owned())
                    .truncate()
                    .child(self.rename.name.read(cx).value().to_owned()),
            )
            .into_any_element()
        };
        let name = div()
            .id("instance-overview-name-row")
            .track_focus(&self.rename.focus)
            .flex()
            .items_center()
            .gap_3()
            .child(field)
            .child(toggle)
            .on_key_down(
                cx.listener(|editor, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified()
                        || event.is_held
                        || !editor
                            .rename
                            .name
                            .read(cx)
                            .focus_handle()
                            .is_focused(window)
                        || editor.rename.name.read(cx).is_composing()
                    {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "enter" | "return" => editor.submit_name(window, cx),
                        "escape" => editor.reset_name(window, cx),
                        _ => return,
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }),
            );
        section(
            "Instance",
            overview_identity_card(
                artwork.size(px(53.)).flex_none(),
                name,
                self.group_picker(cx),
            ),
        )
    }

    pub(super) fn rename_notification(&self, cx: &Context<Self>) -> Option<Div> {
        let message = self.rename.error.as_ref()?;
        let id = "rename-instance-notification";
        let messages = vec![Notification::new("rename-instance-error", message.clone())];
        let close = self.dismissals.close(
            id,
            &messages,
            self.notification_duration(cx),
            |editor: &mut Self, cx| {
                editor.rename.error = None;
                cx.notify();
            },
        );
        Some(self.dismissals.popup(
            id,
            translate("Rename Instance"),
            self.notification_position(cx),
            messages,
            shell::dropdown_action(
                button("rename-instance-error-close", "Close", true),
                "rename-instance-error-close",
                true,
                false,
                cx,
                move |editor, _, cx| close(editor, cx),
            ),
        ))
    }
}

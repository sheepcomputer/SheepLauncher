use gpui::AccessibleAction;

use super::*;

#[derive(Default)]
pub(super) enum Upload {
    #[default]
    Idle,
    Preparing(Section),
    Confirm {
        section: Section,
        params: Value,
        host: String,
        count: u64,
    },
    Publishing(Section),
    Done(Section, bool),
    Failed(Section, String),
}

#[derive(Deserialize)]
struct UploadPlan {
    host: String,
    count: u64,
    revision: String,
}

impl Editor {
    fn showing_upload_source(&self, section: Section) -> bool {
        if section == Logs {
            matches!(self.page, Page::ArchivedLog(_))
        } else {
            self.page == Page::Files(section)
        }
    }

    fn upload_params(&self, section: Section) -> Option<Value> {
        if !self.available
            || self.backend.is_none()
            || self.content.loading
            || self.content.saving
            || !self.showing_upload_source(section)
        {
            return None;
        }
        let mut params = self.content.params(&self.instance.id);
        match section {
            Logs => {
                let log = self.content.log.as_ref()?;
                if log.truncated || log.view.text_is_empty() || log.upload_revision.is_empty() {
                    return None;
                }
                params["id"] = json!(log.name);
                params["uploadRevision"] = json!(log.upload_revision);
            }
            Screenshots => {
                let ids: Vec<_> = self.content.selection().map(|item| &item.id).collect();
                if ids.is_empty() || ids.len() > 16 {
                    return None;
                }
                params["ids"] = json!(ids);
            }
            _ => return None,
        }
        Some(params)
    }

    fn prepare_upload(&mut self, cx: &mut Context<Self>) {
        let section = self.content.section;
        let Some(mut params) = self.upload_params(section) else {
            return;
        };
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let generation = self.content.generation;
        self.content.saving = true;
        self.content.upload = Upload::Preparing(section);
        let method = if self.content.launcher_logs {
            "launcher.logs.uploadOptions"
        } else {
            "instances.content.uploadOptions"
        };
        cx.spawn(async move |editor, cx| {
            let result = backend
                .request(method, params.clone())
                .await
                .and_then(|value| {
                    if section == Screenshots && value["available"] == false {
                        Ok(None)
                    } else {
                        serde_json::from_value::<UploadPlan>(value)
                            .map(Some)
                            .map_err(|error| error.to_string())
                    }
                });
            let _ = editor.update(cx, |editor, cx| {
                if !editor.showing_upload_source(section) || editor.content.generation != generation {
                    if matches!(editor.content.upload, Upload::Preparing(source) if source == section)
                        && editor.content.generation == generation
                    {
                        editor.content.upload = Upload::Idle;
                        editor.content.saving = false;
                    }
                } else {
                    match result {
                        Ok(Some(plan)) => {
                            params["revision"] = json!(plan.revision);
                            editor.content.upload = Upload::Confirm {
                                section,
                                params,
                                host: plan.host,
                                count: plan.count,
                            };
                        }
                        Ok(None) => {
                            editor.content.upload = Upload::Idle;
                            editor.content.saving = false;
                        }
                        Err(message) => {
                            editor.content.upload = Upload::Failed(section, message);
                            editor.content.saving = false;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn publish_upload(&mut self, cx: &mut Context<Self>) {
        let Upload::Confirm {
            section, params, ..
        } = &self.content.upload
        else {
            return;
        };
        if *section == Screenshots {
            let ids: Vec<_> = self.content.selection().map(|item| &item.id).collect();
            if params["ids"] != json!(ids) {
                self.cancel_upload_confirmation(cx);
                self.content.upload = Upload::Failed(
                    Screenshots,
                    "The selected screenshots changed. Review the selection again.".into(),
                );
                return;
            }
        }
        if !self.showing_upload_source(*section) {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            self.cancel_upload_confirmation(cx);
            return;
        };
        let section = *section;
        let generation = self.content.generation;
        let params = params.clone();
        self.content.upload = Upload::Publishing(section);
        let method = if self.content.launcher_logs {
            "launcher.logs.upload"
        } else {
            "instances.content.upload"
        };
        cx.spawn(async move |editor, cx| {
            let result = backend.request(method, params).await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.content.generation != generation || !editor.showing_upload_source(section)
                {
                    return;
                }
                editor.content.saving = false;
                editor.content.upload = match result {
                    Ok(data) => {
                        let links = data["links"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join("\n");
                        if links.is_empty() {
                            Upload::Failed(
                                section,
                                "The upload service did not return a hosted link.".into(),
                            )
                        } else {
                            cx.write_to_clipboard(ClipboardItem::new_string(links));
                            Upload::Done(section, data["partial"] == true)
                        }
                    }
                    Err(error) => Upload::Failed(section, error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::workspace::editor) fn leave_screenshot_upload(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.content.upload,
            Upload::Preparing(Screenshots)
                | Upload::Confirm {
                    section: Screenshots,
                    ..
                }
                | Upload::Publishing(Screenshots)
        ) {
            self.content.saving = false;
        }
        self.content.upload = Upload::Idle;
        cx.notify();
    }

    pub(in crate::workspace::editor) fn cancel_upload_confirmation(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.content.upload, Upload::Confirm { .. }) {
            self.content.upload = Upload::Idle;
            self.content.saving = false;
            cx.notify();
        }
    }

    pub(super) fn upload_button(&self, section: Section, cx: &Context<Self>) -> Stateful<Div> {
        let (id, label) = if section == Screenshots {
            ("instance-screenshots-upload", "Upload Screenshots")
        } else {
            ("archived-log-upload", "Upload Log")
        };
        let enabled = self.upload_params(section).is_some();
        upload_button(
            button(id, label, enabled),
            id,
            enabled,
            Self::prepare_upload,
            cx,
        )
    }

    pub(in crate::workspace::editor) fn content_upload_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let Upload::Confirm {
            section,
            host,
            count,
            ..
        } = &self.content.upload
        else {
            if let Some(previous) = self.content.content_upload_return_focus.take()
                && self
                    .content
                    .content_upload_focus
                    .contains_focused(window, cx)
            {
                window.focus(&previous, cx);
            }
            return None;
        };
        if !self.showing_upload_source(*section) {
            return None;
        }
        let (title, description) = if *section == Logs {
            (
                format!("Upload the archived log to {host}?"),
                "The entire log is shared. Check for personal information.",
            )
        } else {
            let title = if *count == 1 {
                format!("Upload the selected screenshot to {host}?")
            } else {
                format!("Upload {count} screenshots to {host}?")
            };
            (
                title,
                "Check for personal information. The service may host images even if the upload fails.",
            )
        };
        let focus = self.content.content_upload_focus.clone();
        if !focus.contains_focused(window, cx) {
            self.content.content_upload_return_focus = window.focused(cx);
            window.focus(&focus, cx);
        }
        let dialog = card()
            .id("instance-upload-confirm")
            .accessibility_id("instance-upload-confirm")
            .role(Role::AlertDialog)
            .aria_label(title.clone())
            .a11y_synthetic_children(|tree| tree.parent_node().set_modal())
            .track_focus(&focus)
            .tab_group()
            .on_key_down(
                cx.listener(|editor, event: &gpui::KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "escape" => editor.cancel_upload_confirmation(cx),
                        "tab" => {
                            if event.keystroke.modifiers.shift {
                                window.focus_prev(cx);
                            } else {
                                window.focus_next(cx);
                            }
                            if !editor
                                .content
                                .content_upload_focus
                                .contains_focused(window, cx)
                            {
                                window.focus(&editor.content.content_upload_focus, cx);
                            }
                        }
                        _ => return,
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }),
            )
            .w(px(440.))
            .max_w_full()
            .bg(color("window.surface"))
            .p_4()
            .gap_3()
            .child(super::super::section_title(title))
            .child(muted(description))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .justify_end()
                    .child(upload_button(
                        button("cancel-upload", "Cancel", true),
                        "instance-upload-cancel",
                        true,
                        Self::cancel_upload_confirmation,
                        cx,
                    ))
                    .child(upload_button(
                        primary("confirm-upload", "Upload", true),
                        "instance-upload-submit",
                        true,
                        Self::publish_upload,
                        cx,
                    )),
            );
        Some(super::super::modal(dialog))
    }

    pub(in crate::workspace::editor) fn screenshot_upload_notification(
        &self,
        cx: &Context<Self>,
    ) -> Option<Div> {
        use crate::workspace::notification::Notification;

        if self.page != Page::Files(Screenshots) {
            return None;
        }
        let id = "instance-upload-result";
        let notification = match &self.content.upload {
            Upload::Done(Screenshots, false) => {
                Notification::status(id, translate("Upload finished. Copied hosted links."))
            }
            Upload::Done(Screenshots, true) => Notification::new(
                id,
                translate("Some uploads failed. Copied the available hosted links."),
            ),
            Upload::Failed(Screenshots, error) => Notification::new(id, error.clone()),
            _ => return None,
        };
        let dialog = "screenshot-upload-notification";
        let messages = vec![notification];
        let close = self.dismissals.close(
            dialog,
            &messages,
            self.notification_duration(cx),
            |editor: &mut Self, cx| {
                editor.content.upload = Upload::Idle;
                cx.notify();
            },
        );
        Some(self.dismissals.popup(
            dialog,
            translate("Screenshots notification"),
            self.notification_position(cx),
            messages,
            self.resource_button(
                "screenshot-upload-dismiss".into(),
                "Close".into(),
                true,
                cx,
                move |editor, _, cx| close(editor, cx),
            ),
        ))
    }

    pub(super) fn upload_panel(&self, section: Section) -> Option<Stateful<Div>> {
        if section == Screenshots {
            return None;
        }
        let (message, role) = match &self.content.upload {
            Upload::Preparing(source) if *source == section => ("Preparing upload…", Role::Status),
            Upload::Publishing(source) if *source == section => ("Uploading…", Role::Status),
            Upload::Done(source, false) if *source == section => {
                ("Upload finished. Copied hosted links.", Role::Status)
            }
            Upload::Done(source, true) if *source == section => (
                "Some uploads failed. Copied the available hosted links.",
                Role::Alert,
            ),
            Upload::Failed(source, error) if *source == section => (error.as_str(), Role::Alert),
            _ => return None,
        };
        Some(
            muted(message.to_owned())
                .id("instance-upload-result")
                .accessibility_id("instance-upload-result")
                .role(role)
                .aria_label(message.to_owned()),
        )
    }
}

fn upload_button(
    button: Stateful<Div>,
    id: &'static str,
    enabled: bool,
    action: fn(&mut Editor, &mut Context<Editor>),
    cx: &Context<Editor>,
) -> Stateful<Div> {
    let editor = cx.weak_entity();
    button
        .accessibility_id(id)
        .when(!enabled, disabled_control)
        .when(enabled, |button| {
            button
                .on_click(cx.listener(move |editor, _, _, cx| action(editor, cx)))
                .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                    let _ = editor.update(cx, action);
                })
                .on_key_down(
                    cx.listener(move |editor, event: &gpui::KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "space" | "enter")
                            && !event.keystroke.modifiers.modified()
                        {
                            if !event.is_held {
                                action(editor, cx);
                            }
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }),
                )
        })
}

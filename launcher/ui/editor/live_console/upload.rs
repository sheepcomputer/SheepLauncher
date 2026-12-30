use super::*;
use crate::backend::Backend;
use sheep_engine::upload::{UploadPlan, UploadRequest, UploadResult};

#[derive(Default)]
pub(super) enum Upload {
    #[default]
    Idle,
    Preparing(Rc<()>),
    Confirm(UploadPlan),
    Sending(Rc<()>),
    Finished(String),
    Failed(String),
}

impl LogView {
    pub(in crate::workspace::editor) fn cancel_pending_upload(&mut self) {
        if matches!(
            self.upload,
            Upload::Preparing(_) | Upload::Confirm(_) | Upload::Sending(_)
        ) {
            self.upload = Upload::Idle;
        }
    }
}

impl Editor {
    pub(super) fn can_upload_console(&self) -> bool {
        self.running
            && self.available
            && self.backend.is_some()
            && !self.log.saved_log
            && !self.log.text.is_empty()
            && matches!(
                self.log.upload,
                Upload::Idle | Upload::Finished(_) | Upload::Failed(_)
            )
    }

    pub(super) fn prepare_console_upload(&mut self, cx: &mut Context<Self>) {
        if !self.can_upload_console() {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let request = UploadRequest::Console {
            instance: self.instance.id.clone(),
            snapshot: self.log.text.clone(),
        };
        let pending = Rc::new(());
        self.log.upload = Upload::Preparing(pending.clone());
        cx.spawn(async move |editor, cx| {
            let result = backend.run(Backend::prepare_upload, request).await;
            let _ = editor.update(cx, |this, cx| {
                if !matches!(&this.log.upload, Upload::Preparing(active) if Rc::ptr_eq(active, &pending)) {
                    return;
                }
                this.log.upload = match result {
                    Ok(plan) => Upload::Confirm(plan),
                    Err(error) => Upload::Failed(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn publish_console_upload(&mut self, cx: &mut Context<Self>) {
        if !self.running || !self.available || !matches!(self.log.upload, Upload::Confirm(_)) {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let pending = Rc::new(());
        let Upload::Confirm(plan) =
            std::mem::replace(&mut self.log.upload, Upload::Sending(pending.clone()))
        else {
            unreachable!();
        };
        let launch = self.log.launch_revision;
        cx.spawn(async move |editor, cx| {
            let result = backend.run(Backend::publish_upload, plan).await;
            let _ = editor.update(cx, |this, cx| {
                if this.log.launch_revision != launch || !matches!(&this.log.upload, Upload::Sending(active) if Rc::ptr_eq(active, &pending))
                {
                    return;
                }
                this.log.upload = match result {
                    Ok(UploadResult::Complete(link)) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                        Upload::Finished(format!("Copied log link: {link}"))
                    }
                    Ok(UploadResult::Partial(_)) => {
                        Upload::Failed("The paste service returned no link.".into())
                    }
                    Err(error) => Upload::Failed(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn console_upload_status(&self, cx: &Context<Self>) -> Option<Div> {
        let message = match &self.log.upload {
            Upload::Idle => return None,
            Upload::Preparing(_) => "Checking paste destination…".to_string(),
            Upload::Sending(_) => "Uploading console snapshot…".to_string(),
            Upload::Finished(message) | Upload::Failed(message) => message.clone(),
            Upload::Confirm(plan) => format!(
                "Upload this console snapshot to {}? Check for personal information first.",
                plan.host()
            ),
        };
        let confirm = matches!(self.log.upload, Upload::Confirm(_));
        let enabled = self.running && self.available;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .id("console-upload-status")
                        .accessibility_id("console-upload-status")
                        .role(if matches!(self.log.upload, Upload::Failed(_)) {
                            Role::Alert
                        } else {
                            Role::Status
                        })
                        .aria_label(message.clone())
                        .child(message),
                )
                .when(confirm, |panel| {
                    panel.child(
                        div()
                            .flex()
                            .gap_2()
                            .child(downloads::download_control(
                                button("console-upload-cancel", "Cancel", true),
                                "console-upload-cancel",
                                true,
                                cx,
                                |editor, _, cx| {
                                    editor.log.cancel_pending_upload();
                                    cx.notify();
                                },
                            ))
                            .child(downloads::download_control(
                                button("console-upload-submit", "Upload", enabled),
                                "console-upload-submit",
                                enabled,
                                cx,
                                |editor, _, cx| editor.publish_console_upload(cx),
                            )),
                    )
                }),
        )
    }
}

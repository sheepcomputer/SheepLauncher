use super::*;
use crate::workspace::{
    creation::{CATALOG_FEEDBACK_ID, CATALOG_REFRESHED, archive_import, ftb_app},
    notification::Notification,
    preferences::translate,
};

impl Workspace {
    pub(in crate::workspace) fn creation_notifications(
        &mut self,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let draft = self.creation_window.as_mut()?;
        let Dialog::Add { creation, .. } = &draft.dialog else {
            return None;
        };
        let mut messages = Vec::new();
        if let Some(error) = &draft.error {
            messages.push(Notification::new("creation-error", error.clone()));
        }
        if creation.source != "curseforge" && creation.roots.as_ref().is_some_and(Vec::is_empty) {
            messages.push(Notification::new(
                "creation-root-status",
                translate("No configured instance folder is available."),
            ));
        }
        match creation.source {
            archive_import::SOURCE => {
                if let Some(error) = creation.archive_import.error() {
                    messages.push(Notification::new("creation-import-error", translate(error)));
                }
            }
            ftb_app::SOURCE => {
                if let Some(error) = &creation.ftb_app.error {
                    messages.push(Notification::new("ftb-app-status", error.clone()));
                }
            }
            "custom" => {
                if let Some(result) = &creation.catalog_refresh {
                    messages.push(match result {
                        Ok(()) => {
                            Notification::status(CATALOG_FEEDBACK_ID, translate(CATALOG_REFRESHED))
                        }
                        Err(error) => Notification::new(CATALOG_FEEDBACK_ID, error.clone()),
                    });
                }
                if let Some(error) = &creation.message {
                    messages.push(Notification::new("creation-loader-status", error.clone()));
                }
            }
            "curseforge" => {}
            _ => {
                if let Some(error) = creation
                    .message
                    .as_ref()
                    .filter(|message| *message != "No matching modpacks.")
                {
                    messages.push(Notification::new("pack-status", error.clone()));
                }
                if creation.source == "modrinth" && creation.project.is_none() {
                    match &creation.pack_options {
                        Some(Err(error)) => {
                            messages.push(Notification::new("pack-filter-status", error.clone()))
                        }
                        Some(Ok(options)) if options.categories.is_empty() => {
                            messages.push(Notification::new(
                                "pack-filter-status",
                                translate("Categories unavailable."),
                            ))
                        }
                        _ => {}
                    }
                    if let Some(error) = &creation.exclusion_error {
                        messages.push(Notification::new("pack-exclusion-error", error.clone()));
                    }
                }
            }
        }
        draft.dismissed.retain(|message| messages.contains(message));
        messages.retain(|message| !draft.dismissed.contains(message));
        if messages.is_empty() {
            return None;
        }
        let label = if messages.iter().any(|message| message.error) {
            translate("Instance creation error")
        } else {
            translate("Instance creation notification")
        };
        let dismissed = messages.clone();
        let id = "creation-notification";
        let close = draft.dismissals.close(
            id,
            &messages,
            self.pane_motion.duration(),
            move |workspace: &mut Self, cx| {
                if let Some(draft) = &mut workspace.creation_window {
                    draft.dismissed.extend(dismissed.clone());
                    cx.notify();
                }
            },
        );
        Some(
            draft.dismissals.popup(
                id,
                label,
                draft.position,
                messages,
                control("creation-notification-close", "Close", true)
                    .on_workspace_action(cx, move |workspace, _, cx| close(workspace, cx)),
            ),
        )
    }
}

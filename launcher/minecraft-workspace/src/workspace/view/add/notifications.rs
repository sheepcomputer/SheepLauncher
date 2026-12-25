use super::*;
use crate::workspace::{
    creation::{archive_import, ftb_app},
    notification::{self, Notification},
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
        let mut errors = Vec::new();
        if let Some(error) = &draft.error {
            errors.push(Notification::new("creation-error", error.clone()));
        }
        if creation.source != "curseforge" && creation.roots.as_ref().is_some_and(Vec::is_empty) {
            errors.push(Notification::new(
                "creation-root-status",
                translate("No configured instance folder is available."),
            ));
        }
        match creation.source {
            archive_import::SOURCE => {
                if let Some(error) = creation.archive_import.error() {
                    errors.push(Notification::new("creation-import-error", translate(error)));
                }
            }
            ftb_app::SOURCE => {
                if let Some(error) = &creation.ftb_app.error {
                    errors.push(Notification::new("ftb-app-status", error.clone()));
                }
            }
            "custom" => {
                if let Some(Err(error)) = &creation.catalog_refresh {
                    errors.push(Notification::new(
                        "creation-version-catalog-feedback",
                        error.clone(),
                    ));
                }
                if let Some(error) = &creation.message {
                    errors.push(Notification::new("creation-loader-status", error.clone()));
                }
            }
            "curseforge" => {}
            _ => {
                if let Some(error) = creation
                    .message
                    .as_ref()
                    .filter(|message| *message != "No matching modpacks.")
                {
                    errors.push(Notification::new("pack-status", error.clone()));
                }
                if creation.source == "modrinth" && creation.project.is_none() {
                    match &creation.pack_options {
                        Some(Err(error)) => {
                            errors.push(Notification::new("pack-filter-status", error.clone()))
                        }
                        Some(Ok(options)) if options.categories.is_empty() => {
                            errors.push(Notification::new(
                                "pack-filter-status",
                                translate("Categories unavailable."),
                            ))
                        }
                        _ => {}
                    }
                    if let Some(error) = &creation.exclusion_error {
                        errors.push(Notification::new("pack-exclusion-error", error.clone()));
                    }
                }
            }
        }
        draft.dismissed.retain(|message| errors.contains(message));
        errors.retain(|message| !draft.dismissed.contains(message));
        if errors.is_empty() {
            return None;
        }
        let dismissed = errors.clone();
        Some(notification::popup(
            "creation-notification",
            translate("Instance creation error"),
            draft.position,
            errors,
            control("creation-notification-close", "Close", true).on_workspace_action(
                cx,
                move |workspace, _, cx| {
                    if let Some(draft) = &mut workspace.creation_window {
                        draft.dismissed.extend(dismissed.clone());
                        cx.notify();
                    }
                },
            ),
        ))
    }
}

use gpui::{Context, FocusHandle, ImageSource, PathPromptOptions, Pixels, Point, ScrollHandle};
use sheep_engine::IconCatalog;
use std::path::PathBuf;

use super::{Dialog, Workspace, copy::CopyDialog, shortcut::ShortcutDialog};
use crate::{
    backend::{Backend, CustomIcon},
    client::Instance,
};

pub(super) fn prompt_icon_files(
    cx: &mut gpui::App,
    multiple: bool,
) -> impl Future<Output = Result<Option<Vec<PathBuf>>, String>> + use<> {
    let prompt = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple,
        prompt: None,
    });
    async move {
        match prompt.await {
            Ok(Ok(Some(paths))) if !paths.is_empty() => {
                if paths.iter().any(|path| path.to_str().is_none()) {
                    return Err("Choose files with UTF-8 paths.".into());
                }
                Ok(Some(paths))
            }
            Ok(Ok(_)) => Ok(None),
            _ => Err("Couldn’t open the icon file picker.".into()),
        }
    }
}

pub(super) async fn import_icon(
    backend: &Backend,
    prompt: impl Future<Output = Result<Option<Vec<PathBuf>>, String>>,
) -> Result<Option<IconCatalog>, String> {
    match prompt.await? {
        Some(paths) => backend
            .run(Backend::instances_icons_import, paths)
            .await
            .map(Some),
        None => Ok(None),
    }
}

impl IconDialog {
    pub(super) fn shortcut_source_icon(&self) -> Option<&str> {
        matches!(self.draft.as_ref()?.form, DraftForm::Shortcut(_))
            .then_some(self.instance.icon_key.as_str())
    }
}

impl Workspace {
    pub(super) fn install_imported_icon(
        &mut self,
        result: Result<Option<IconCatalog>, String>,
    ) -> Result<Option<(String, usize)>, String> {
        result.and_then(|catalog| {
            let Some(catalog) = catalog else {
                return Ok(None);
            };
            if let Some(store) = &mut self.launcher {
                store.set_custom_icons(&catalog.icons);
            }
            let key = catalog
                .first_imported
                .filter(|key| catalog.icons.iter().any(|icon| icon.key == *key))
                .ok_or_else(|| "The imported icon is unavailable.".to_owned())?;
            let index = self
                .installed_icon_keys()
                .iter()
                .position(|candidate| *candidate == key)
                .ok_or_else(|| "The imported icon is unavailable.".to_owned())?;
            Ok(Some((key, index)))
        })
    }
}

pub(super) struct IconMenu {
    pub(super) key: String,
    pub(super) position: Point<Pixels>,
    pub(super) focus: [FocusHandle; 2],
    pub(super) previous: FocusHandle,
}

enum DraftForm {
    Copy(Box<CopyDialog>),
    Shortcut(Box<ShortcutDialog>),
}

struct IconDraft {
    form: DraftForm,
    palette: Option<super::palette::CommandPalette>,
}

pub(super) struct IconDialog {
    instance: Instance,
    draft: Option<IconDraft>,
    pub(super) selected: String,
    pub(super) built_in_scroll: ScrollHandle,
    pub(super) custom_scroll: ScrollHandle,
    pub(super) focus: FocusHandle,
    pub(super) custom: Vec<CustomIcon>,
    pub(super) menu: Option<IconMenu>,
    pub(super) loading: bool,
    pub(super) status: Option<&'static str>,
}

impl Workspace {
    pub(super) fn displayed_icon_key<'a>(&'a self, instance: &'a Instance) -> &'a str {
        match &self.dialog {
            Some(Dialog::Icon(picker))
                if picker.draft.is_none() && picker.instance.id == instance.id =>
            {
                &picker.selected
            }
            _ => &instance.icon_key,
        }
    }

    pub(super) fn open_instance_icons(&mut self, instance: Instance, cx: &mut Context<Self>) {
        self.open_icon_picker(instance, None, cx);
    }

    pub(super) fn open_draft_icons(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let (instance, form) = match self.dialog.take() {
            Some(Dialog::Copy(mut copy)) => {
                copy.choosing_group = false;
                (copy.source.clone(), DraftForm::Copy(copy))
            }
            Some(Dialog::Shortcut(mut shortcut)) => {
                shortcut.choosing_profile = false;
                (shortcut.instance.clone(), DraftForm::Shortcut(shortcut))
            }
            other => {
                self.dialog = other;
                return;
            }
        };
        let draft = IconDraft {
            form,
            palette: self.palette.take(),
        };
        self.open_icon_picker(instance, Some(draft), cx);
    }

    pub(super) fn can_select_icon(&self, picker: &IconDialog) -> bool {
        !self.busy
            && !picker.loading
            && (picker.draft.is_some()
                || (!picker.instance.locked && self.session_for(&picker.instance.id).is_none()))
    }

    fn open_icon_picker(
        &mut self,
        instance: Instance,
        draft: Option<IconDraft>,
        cx: &mut Context<Self>,
    ) {
        let selected = draft
            .as_ref()
            .and_then(|draft| match &draft.form {
                DraftForm::Copy(copy) => copy.icon.clone(),
                DraftForm::Shortcut(shortcut) => shortcut.icon.clone(),
            })
            .unwrap_or_else(|| instance.icon_key.clone());
        self.show_dialog(
            Dialog::Icon(Box::new(IconDialog {
                selected,
                draft,
                instance,
                built_in_scroll: ScrollHandle::new(),
                custom_scroll: ScrollHandle::new(),
                focus: cx.focus_handle(),
                custom: Vec::new(),
                menu: None,
                loading: false,
                status: None,
            })),
            cx,
        );
        self.request_instance_icons(IconAction::List, cx);
    }

    pub(super) fn choose_instance_icon_files(
        &mut self,
        replace: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(Dialog::Icon(picker)) = &self.dialog else {
            return;
        };
        if self.busy || picker.loading || self.sheep_backend().is_none() {
            return;
        }
        let replace = if let Some(key) = replace {
            let Some(icon) = picker
                .custom
                .iter()
                .find(|icon| icon.key == key && icon.replaceable)
            else {
                self.report_error("Choose an installed custom icon.".into(), cx);
                return;
            };
            Some(icon.clone())
        } else {
            None
        };
        self.busy = true;
        let picker_focus = picker.focus.clone();
        let prompt = prompt_icon_files(cx, replace.is_none());
        cx.spawn(async move |workspace, cx| {
            let result = prompt.await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.busy = false;
                if !matches!(&workspace.dialog, Some(Dialog::Icon(picker)) if picker.focus == picker_focus) {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(Some(paths)) => {
                        let method = if let Some(icon) = replace {
                            let [path] = paths.as_slice() else {
                                workspace.report_error("Choose one local image to replace the custom icon.".into(), cx);
                                return;
                            };
                            IconAction::Replace(icon, path.clone())
                        } else {
                            IconAction::Import(paths)
                        };
                        workspace.request_instance_icons(method, cx);
                    }
                    Ok(None) => cx.notify(),
                    Err(error) => workspace.report_error(error, cx),
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn import_creation_icon(&mut self, cx: &mut Context<Self>) {
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut() else {
            return;
        };
        let Some(picker) = &mut creation.icon_picker else {
            return;
        };
        if picker.importing {
            return;
        }
        picker.importing = true;
        picker.error = None;
        let focus = picker.focus.clone();
        let prompt = prompt_icon_files(cx, false);
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = import_icon(&backend, prompt).await;
            let _ = workspace.update(cx, |workspace, cx| {
                let selection = workspace.install_imported_icon(result);
                let Some(Dialog::Add { creation, .. }) = workspace.creation_dialog_mut() else {
                    return;
                };
                let Some(picker) = &mut creation.icon_picker else {
                    return;
                };
                if picker.focus != focus {
                    return;
                }
                picker.importing = false;
                match selection {
                    Ok(Some((key, index))) => {
                        picker.selected = Some(key);
                        picker.custom_scroll.scroll_to_item(
                            super::preferences::shell::PICKER_FIRST_ITEM + 1 + index,
                        );
                    }
                    Ok(None) => {}
                    Err(error) => picker.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn select_instance_icon(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(Dialog::Icon(picker)) = &mut self.dialog
            && !self.busy
            && !picker.loading
        {
            picker.selected = key.to_owned();
            self.dialog_error = None;
            cx.notify();
        }
    }

    pub(super) fn finish_instance_icons(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Icon(picker)) = &mut self.dialog else {
            return;
        };
        if self.busy || picker.loading {
            return;
        }
        if let Some(IconDraft { form, palette }) = picker.draft.take() {
            let icon =
                (picker.selected != picker.instance.icon_key).then(|| picker.selected.clone());
            let dialog = match form {
                DraftForm::Copy(mut copy) => {
                    copy.icon = icon;
                    Dialog::Copy(copy)
                }
                DraftForm::Shortcut(mut shortcut) => {
                    shortcut.icon = icon;
                    Dialog::Shortcut(shortcut)
                }
            };
            self.palette = palette;
            self.show_dialog(dialog, cx);
            return;
        }
        let Some(Dialog::Icon(picker)) = &self.dialog else {
            return;
        };
        if picker.selected == picker.instance.icon_key {
            self.close_dialog(cx);
            return;
        }
        if !self.can_select_icon(picker) {
            self.report_error(
                "The instance icon cannot be changed while the instance is locked or running."
                    .into(),
                cx,
            );
            return;
        }
        self.edit_library(
            Some(picker.instance.clone()),
            Backend::instances_icon,
            picker.selected.clone(),
            |workspace, (), cx| {
                if let Some(Dialog::Icon(picker)) = &workspace.dialog
                    && let Some(instance) = workspace
                        .instances
                        .iter_mut()
                        .find(|current| current.same_instance(&picker.instance))
                {
                    instance.icon_key.clone_from(&picker.selected);
                }
                workspace.close_dialog(cx);
            },
            cx,
        );
    }

    pub(super) fn remove_custom_icon(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(Dialog::Icon(picker)) = &self.dialog
            && let Some(icon) = picker.custom.iter().find(|icon| icon.key == key)
        {
            self.request_instance_icons(IconAction::Remove(icon.clone()), cx);
        }
    }

    fn request_instance_icons(&mut self, method: IconAction, cx: &mut Context<Self>) {
        let Some(backend) = self.sheep_backend().cloned() else {
            self.report_error("The launcher is still starting.".into(), cx);
            return;
        };
        let Some(Dialog::Icon(picker)) = &mut self.dialog else {
            return;
        };
        if self.busy || picker.loading {
            return;
        }
        let status = match &method {
            IconAction::List => None,
            IconAction::Import(_) => Some("Imported icons ready to use."),
            IconAction::Remove(_) => Some("Custom icon moved to the Trash."),
            IconAction::Replace(..) => Some("Custom icon replaced."),
        };
        let updating = status.is_some();
        self.busy = updating;
        picker.loading = true;
        picker.status = None;
        self.dialog_error = None;
        let focus = picker.focus.clone();
        cx.spawn(async move |workspace, cx| {
            let result = match method {
                IconAction::List => backend.run(Backend::instances_icons_list, ()).await,
                IconAction::Import(paths) => {
                    backend.run(Backend::instances_icons_import, paths).await
                }
                IconAction::Remove(icon) => {
                    backend.run(Backend::instances_icons_remove, icon).await
                }
                IconAction::Replace(icon, path) => {
                    backend
                        .run(Backend::instances_icons_replace, (icon, path))
                        .await
                }
            };
            let _ = workspace.update(cx, |workspace, cx| {
                if updating {
                    workspace.busy = false;
                }
                let Some(Dialog::Icon(picker)) = &mut workspace.dialog else {
                    return;
                };
                if picker.focus != focus {
                    return;
                }
                picker.loading = false;
                match result {
                    Ok(catalog) => {
                        if let Some(store) = &mut workspace.launcher {
                            store.set_custom_icons(&catalog.icons);
                        }
                        for icon in &picker.custom {
                            if !catalog.icons.contains(icon) {
                                ImageSource::from(icon.path.as_path()).remove_asset(cx);
                            }
                        }
                        let reveal = catalog
                            .first_imported
                            .as_ref()
                            .or_else(|| (!updating).then_some(&picker.selected));
                        if let Some(key) = reveal
                            && let Some(index) =
                                catalog.icons.iter().position(|icon| &icon.key == key)
                        {
                            picker.custom_scroll.scroll_to_item(
                                super::preferences::shell::PICKER_FIRST_ITEM + 1 + index,
                            );
                        }
                        if !catalog.icons.iter().any(|icon| icon.key == picker.selected)
                            && picker.custom.iter().any(|icon| icon.key == picker.selected)
                        {
                            picker.selected.clone_from(&picker.instance.icon_key);
                        }
                        picker.custom = catalog.icons;
                        picker.status = status;
                    }
                    Err(error) => workspace.dialog_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

enum IconAction {
    List,
    Import(Vec<PathBuf>),
    Remove(CustomIcon),
    Replace(CustomIcon, PathBuf),
}

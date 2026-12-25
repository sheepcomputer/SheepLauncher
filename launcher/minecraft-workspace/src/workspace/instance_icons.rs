use gpui::{Context, FocusHandle, ImageSource, PathPromptOptions, Pixels, Point, ScrollHandle};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Dialog, Workspace};
use crate::{
    backend::{Backend, CustomIcon},
    client::Instance,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct IconCatalog {
    icons: Vec<CustomIcon>,
    first_imported: Option<String>,
}

pub(super) fn prompt_icon_files(
    cx: &mut gpui::App,
    multiple: bool,
) -> impl Future<Output = Result<Option<Value>, String>> + use<> {
    let prompt = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple,
        prompt: None,
    });
    async move {
        match prompt.await {
            Ok(Ok(Some(paths))) if !paths.is_empty() => {
                let paths = paths
                    .iter()
                    .map(|path| path.to_str())
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| "Choose files with UTF-8 paths.".to_owned())?;
                Ok(Some(json!({"paths": paths})))
            }
            Ok(Ok(_)) => Ok(None),
            _ => Err("Couldn’t open the icon file picker.".into()),
        }
    }
}

async fn icon_catalog(
    backend: &Backend,
    method: &'static str,
    params: Value,
) -> Result<IconCatalog, String> {
    let value = backend.request(method, params).await?;
    serde_json::from_value(value)
        .map_err(|_| "The launcher returned an invalid icon list.".to_owned())
}

pub(super) async fn import_icon(
    backend: &Backend,
    prompt: impl Future<Output = Result<Option<Value>, String>>,
) -> Result<Option<IconCatalog>, String> {
    match prompt.await? {
        Some(params) => icon_catalog(backend, "instances.icons.import", params)
            .await
            .map(Some),
        None => Ok(None),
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

pub(super) struct IconDialog {
    pub(super) instance: Instance,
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
            Some(Dialog::Icon(picker)) if picker.instance.id == instance.id => &picker.selected,
            _ => &instance.icon_key,
        }
    }

    pub(super) fn open_instance_icons(&mut self, instance: Instance, cx: &mut Context<Self>) {
        self.show_dialog(
            Dialog::Icon(Box::new(IconDialog {
                selected: instance.icon_key.clone(),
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
        self.request_instance_icons("instances.icons.list", json!({}), cx);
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
                    Ok(Some(mut params)) => {
                        let method = if let Some(key) = replace {
                            params["icon"] = json!(key);
                            "instances.icons.replace"
                        } else {
                            "instances.icons.import"
                        };
                        workspace.request_instance_icons(method, params, cx);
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
        let Some(Dialog::Icon(picker)) = &self.dialog else {
            return;
        };
        if self.busy || picker.loading {
            return;
        }
        if picker.selected == picker.instance.icon_key {
            self.close_dialog(cx);
            return;
        }
        if picker.instance.locked || self.session_for(&picker.instance.id).is_some() {
            self.report_error(
                "The instance icon cannot be changed while the instance is locked or running."
                    .into(),
                cx,
            );
            return;
        }
        self.mutate_sheep(
            "instances.icon",
            json!({"instanceId": picker.instance.id, "icon": picker.selected}),
            false,
            cx,
        );
    }

    pub(super) fn remove_custom_icon(&mut self, key: &str, cx: &mut Context<Self>) {
        self.request_instance_icons("instances.icons.remove", json!({"icon": key}), cx);
    }

    fn request_instance_icons(
        &mut self,
        method: &'static str,
        params: Value,
        cx: &mut Context<Self>,
    ) {
        let Some(backend) = self.sheep_backend().cloned() else {
            self.report_error("The Sheep backend is unavailable.".into(), cx);
            return;
        };
        let Some(Dialog::Icon(picker)) = &mut self.dialog else {
            return;
        };
        if self.busy || picker.loading {
            return;
        }
        let updating = method != "instances.icons.list";
        let replaced = (method == "instances.icons.replace")
            .then(|| params["icon"].as_str().map(str::to_owned))
            .flatten();
        self.busy = updating;
        picker.loading = true;
        picker.status = None;
        self.dialog_error = None;
        let focus = picker.focus.clone();
        cx.spawn(async move |workspace, cx| {
            let result = icon_catalog(&backend, method, params).await;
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
                            if replaced.as_ref() == Some(&icon.key)
                                || !catalog
                                    .icons
                                    .iter()
                                    .any(|available| available.path == icon.path)
                            {
                                ImageSource::from(icon.path.as_path()).remove_asset(cx);
                            }
                        }
                        let reveal = catalog.first_imported.as_ref().or_else(|| {
                            (method == "instances.icons.list").then_some(&picker.instance.icon_key)
                        });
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
                        picker.status = match method {
                            "instances.icons.import" => Some("Imported icons ready to use."),
                            "instances.icons.remove" => Some("Custom icon moved to the Trash."),
                            "instances.icons.replace" => Some("Custom icon replaced."),
                            _ => None,
                        };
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

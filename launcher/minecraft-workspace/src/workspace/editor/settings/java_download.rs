use super::*;
use crate::workspace::java_catalog::{self, Catalog, CatalogAction, CatalogView, InstallOperation};

#[derive(Default)]
pub(super) struct InstanceJavaDownload {
    catalog: Option<Catalog>,
    view: Option<CatalogView>,
    request: Option<Task<()>>,
    operation: Option<InstallOperation>,
}

impl InstanceJavaDownload {
    pub(super) fn install_notification(
        &self,
    ) -> Option<crate::workspace::notification::Notification> {
        self.catalog.as_ref()?.install_notification()
    }

    pub(super) fn clear_install_notice(&mut self) {
        if let Some(catalog) = &mut self.catalog {
            catalog.set_install_notice(None);
        }
    }

    pub(super) fn installing(&self) -> bool {
        self.operation.is_some()
    }
}

impl Editor {
    pub(super) fn java_download_row(&self, cx: &Context<Self>) -> Div {
        let ready = !self.settings_locked() && !self.settings.java_detection.active();
        setting_row()
            .child(translate("Managed Java downloads"))
            .child(java_catalog::action_button(
                "instance-java-open-download",
                "Download Java…",
                ready,
                CatalogAction::Open,
                Self::instance_catalog_action,
                cx,
            ))
    }

    pub(in crate::workspace::editor) fn open_instance_java_catalog(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if self.settings.java_download.catalog.is_none() {
            self.settings.java_download.catalog = Some(Catalog::default());
            self.settings.java_download.view = Some(CatalogView::new(cx));
            self.load_instance_catalog(None, None, false, cx);
        }
    }

    pub(in crate::workspace::editor) fn instance_java_download_view(
        &self,
        cx: &Context<Self>,
    ) -> Div {
        let download = &self.settings.java_download;
        let ready = !self.settings_locked() && self.settings.enabled("OverrideJavaLocation");
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .p_4()
            .when_some(
                download.catalog.as_ref().zip(download.view.as_ref()),
                |panel, (catalog, view)| {
                    panel.child(view.render(catalog, ready, Self::instance_catalog_action, cx))
                },
            )
            .when_some(download.operation.as_ref(), |panel, operation| {
                panel.child(operation.render(Self::instance_catalog_action, cx))
            })
    }

    fn instance_catalog_action(&mut self, action: CatalogAction, cx: &mut Context<Self>) {
        if matches!(action, CatalogAction::Abort) {
            self.abort_instance_download(cx);
            return;
        }
        if self.settings_locked()
            || !self.settings.enabled("OverrideJavaLocation")
            || self.settings.java_detection.active()
        {
            return;
        }
        if matches!(action, CatalogAction::Open) {
            self.settings.notice = None;
            self.select(Page::JavaDownload, cx);
            return;
        }
        let download = &mut self.settings.java_download;
        let Some(catalog) = download.catalog.as_mut().filter(|catalog| !catalog.loading) else {
            return;
        };
        let (provider, major) = (catalog.provider(), catalog.major);
        match action {
            CatalogAction::Open | CatalogAction::Abort => {}
            CatalogAction::Provider(provider) => {
                self.load_instance_catalog(Some(provider), major, false, cx)
            }
            CatalogAction::Major(major) => {
                self.load_instance_catalog(provider, Some(major), false, cx)
            }
            CatalogAction::Refresh => self.load_instance_catalog(provider, major, true, cx),
            CatalogAction::Recommended => {
                catalog.toggle_recommended();
                if catalog.major != major
                    && let Some(view) = download.view.as_mut()
                {
                    view.select(None);
                }
                cx.notify();
            }
            CatalogAction::Select(id) => {
                if let Some(view) = download.view.as_mut() {
                    view.select(Some(id));
                    cx.notify();
                }
            }
            CatalogAction::Install(id) => {
                if let (Some(provider), Some(major)) = (provider, major) {
                    self.install_instance_java(provider, major, id, cx);
                }
            }
        }
    }

    fn load_instance_catalog(
        &mut self,
        provider: Option<String>,
        major: Option<u32>,
        refresh: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(backend), Some(catalog)) = (
            self.backend.clone(),
            self.settings.java_download.catalog.as_mut(),
        ) else {
            return;
        };
        let query = catalog.query(provider, major, refresh, false);
        if let Some(view) = self.settings.java_download.view.as_mut() {
            view.select(None);
        }
        let instance = self.instance.id.clone();
        self.settings.java_download.request = Some(cx.spawn(async move |view, cx| {
            let result = java_catalog::load_catalog(&backend, query, Some(&instance)).await;
            let _ = view.update(cx, |editor, cx| {
                let download = &mut editor.settings.java_download;
                download.request = None;
                if editor
                    .backend
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, &backend))
                    && let Some(catalog) = download.catalog.as_mut()
                {
                    catalog.complete(result, false);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn install_instance_java(
        &mut self,
        provider: String,
        major: u32,
        id: String,
        cx: &mut Context<Self>,
    ) {
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let operation = InstallOperation::new();
        let operation_id = operation.id.clone();
        self.settings.java_download.operation = Some(operation);
        if let Some(catalog) = self.settings.java_download.catalog.as_mut() {
            catalog.set_install_notice(None);
        }
        self.settings.notice = None;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = backend
                .request(
                    "settings.java.download",
                    json!({"provider": provider, "major": major, "id": id, "includeInstallations": false, "operationId": operation_id}),
                )
                .await
                .and_then(|value| {
                    if value["canceled"] == true {
                        return Ok(None);
                    }
                    value["installedPath"].as_str().filter(|path| !path.is_empty()).map(|path| Some(path.to_owned()))
                        .ok_or_else(|| "The installed Java path was not returned.".to_owned())
                });
            let _ = view.update(cx, |editor, cx| {
                if !editor.settings.java_download.operation.as_ref().is_some_and(|active| active.id == operation_id) {
                    return;
                }
                editor.settings.java_download.operation = None;
                if editor.backend.as_ref().is_some_and(|current| Arc::ptr_eq(current, &backend)) {
                    match result {
                        Ok(None) => {
                            editor.settings.notice = None;
                            if let Some(catalog) = editor.settings.java_download.catalog.as_mut() {
                                catalog.set_install_notice(Some("Java download canceled."));
                            }
                        }
                        Ok(Some(path)) => {
                            editor.settings.java_detection = JavaDetection::default();
                            if let Some(field) = editor.settings.inputs.get("JavaPath") {
                                field.update(cx, |input, cx| input.set_value(path, cx));
                            }
                            if editor.page == Page::JavaDownload {
                                if editor.back.last() == Some(&Page::JAVA) {
                                    editor.back.pop();
                                    editor.forward.push(Page::JavaDownload);
                                }
                                editor.show_page(Page::JAVA, cx);
                            }
                            if !editor.autosave_instance_settings(true, cx) && editor.settings.notice.is_none() {
                                editor.settings.message("Java installation completed.", false);
                            }
                        }
                        Err(error) => editor.settings.message(error, true),
                    }
                }
                cx.notify();
            });
        }).detach();
    }
    fn abort_instance_download(&mut self, cx: &mut Context<Self>) {
        let (Some(backend), Some(operation)) = (
            self.backend.clone(),
            self.settings.java_download.operation.as_mut(),
        ) else {
            return;
        };
        let Some(id) = operation.begin_cancel() else {
            return;
        };
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = backend
                .request("settings.java.download.cancel", json!({"operationId": id}))
                .await;
            if let Err(error) = result {
                let _ = view.update(cx, |editor, cx| {
                    if editor
                        .settings
                        .java_download
                        .operation
                        .as_mut()
                        .is_some_and(|operation| operation.cancel_failed(&id))
                    {
                        editor.settings.message(error, true);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
}

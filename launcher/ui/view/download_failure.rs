use crate::backend::Backend;
use std::fmt::Write;

use gpui::{
    AccessibleAction, ClickEvent, ClipboardItem, Context, Div, Role, SharedString, div, prelude::*,
    px,
};

use super::{Workspace, color, control, form};
use crate::workspace::{
    Dialog, DownloadFailureDialog, DownloadPrompt, preferences::translate, scrollbar, table,
};

impl DownloadFailureDialog {
    pub(in crate::workspace) fn new(
        name: String,
        mut failures: Vec<crate::backend::DownloadFailure>,
        prompt: Option<DownloadPrompt>,
        cx: &mut Context<Workspace>,
    ) -> Self {
        failures.sort_by(|a, b| (&a.file, &a.url, &a.reason).cmp(&(&b.file, &b.url, &b.reason)));
        Self {
            name,
            prompt,
            selected: [0].into(),
            anchor: 0,
            url_scroll: failures.iter().map(|_| gpui::ScrollHandle::new()).collect(),
            failures,
            focus: cx.focus_handle(),
        }
    }

    pub(super) fn can_copy(&self) -> bool {
        self.selected
            .iter()
            .any(|&i| !self.failures[i].url.is_empty())
    }

    fn select(&mut self, index: usize, extend: bool, toggle: bool) {
        if extend {
            self.selected = (self.anchor.min(index)..=self.anchor.max(index)).collect();
        } else {
            self.anchor = index;
            if !toggle {
                self.selected.clear();
            }
            if !self.selected.insert(index) {
                self.selected.remove(&index);
            }
        }
    }

    fn selected_urls(&self) -> String {
        self.selected
            .iter()
            .map(|&i| self.failures[i].url.as_str())
            .filter(|url| !url.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Workspace {
    pub(super) fn download_failure_body(
        &self,
        failure: &DownloadFailureDialog,
        cx: &Context<Self>,
    ) -> Div {
        let column = || div().flex_1().min_w_0();
        let error_column = || div().w(px(176.)).flex_none();
        form().child(
            div()
                .id("launch-download-list")
                .accessibility_id("launch-download-list")
                .role(Role::ListBox)
                .aria_label("Failed downloads")
                .a11y_synthetic_children(|tree| tree.parent_node().set_multiselectable())
                .child(table::header([
                    column().child(translate("URL")),
                    error_column().child(translate("Error")),
                ]))
                .children(failure.failures.iter().enumerate().map(|(index, item)| {
                    let url_id = SharedString::from(format!("launch-download-url-{index}"));
                    let reason_id = SharedString::from(format!("launch-download-reason-{index}"));
                    let row_id = SharedString::from(format!("launch-download-row-{index}"));
                    let selected = failure.selected.contains(&index);
                    let scroll = &failure.url_scroll[index];
                    let workspace = cx.weak_entity();
                    let url = column()
                        .relative()
                        .text_sm()
                        .when(item.url.is_empty(), |cell| cell.child("—"))
                        .when(!item.url.is_empty(), |cell| {
                            cell.child(scrollbar::horizontal_viewport(
                                scroll,
                                scrollbar::Axis::Horizontal
                                    .region(url_id.clone(), scroll)
                                    .accessibility_id(url_id)
                                    .role(Role::Label)
                                    .aria_label(item.url.clone())
                                    .w_full()
                                    .child(div().whitespace_nowrap().child(item.url.clone())),
                            ))
                            .child(
                                scrollbar::horizontal_track(
                                    "launch-download-url-scrollbar",
                                    scroll,
                                )
                                .absolute()
                                .left_0()
                                .top(gpui::relative(1.))
                                .h(px(7.)),
                            )
                        });
                    let error = if item.error_code.is_empty() {
                        "—".to_owned()
                    } else {
                        item.error_code.clone()
                    };
                    let reason = div()
                        .id(reason_id.clone())
                        .accessibility_id(reason_id)
                        .role(Role::Label)
                        .aria_label(error.clone())
                        .text_sm()
                        .child(error.clone());
                    table::row(
                        cx,
                        [url, div().w_3().flex_none(), error_column().child(reason)],
                    )
                    .gap_0()
                    .px(px(table::CONTENT_INSET + 1.))
                    .py_2()
                    .id(row_id.clone())
                    .border_t_1()
                    .border_color(color("controls.divider"))
                    .accessibility_id(row_id)
                    .role(Role::ListBoxOption)
                    .aria_label(format!("{} — {}", item.url, error))
                    .aria_selected(selected)
                    .focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .when(selected, |row| row.text_color(color("window.accentText")))
                    .when(!selected, |row| {
                        row.hover(|style| style.bg(color("controls.rowHover")))
                    })
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        let mods = event.modifiers();
                        this.select_download(index, mods.shift, mods.secondary(cx), cx);
                    }))
                    .on_a11y_action(
                        AccessibleAction::Click,
                        move |_, _, cx| {
                            let _ = workspace.update(cx, |this, cx| {
                                this.select_download(index, false, false, cx)
                            });
                        },
                    )
                })),
        )
    }

    fn select_download(
        &mut self,
        index: usize,
        extend: bool,
        toggle: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(Dialog::DownloadFailure(failure)) = &mut self.dialog {
            failure.select(index, extend, toggle);
            cx.notify();
        }
    }

    pub(super) fn download_failure_actions(
        &self,
        failure: &DownloadFailureDialog,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .flex()
            .gap_2()
            .child(
                control("launch-download-copy-report", "Copy Report", !self.busy)
                    .on_workspace_action(cx, |this, _, cx| this.copy_download_failure(true, cx)),
            )
            .child(
                control(
                    "launch-download-copy-url",
                    "Copy URL",
                    !self.busy && failure.can_copy(),
                )
                .on_workspace_action(cx, |this, _, cx| this.copy_download_failure(false, cx)),
            )
    }

    pub(super) fn copy_download_failure(&mut self, report: bool, cx: &mut Context<Self>) {
        let Some(Dialog::DownloadFailure(failure)) = &self.dialog else {
            return;
        };
        let text = if report {
            let mut report = format!("{}\n", failure.name);
            for item in &failure.failures {
                let _ = writeln!(report, "\n{}", item.file);
                if !item.url.is_empty() {
                    let _ = writeln!(report, "{}", item.url);
                }
                let _ = writeln!(report, "{}", item.reason);
            }
            report
        } else {
            failure.selected_urls()
        };
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(in crate::workspace) fn retry_download(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::DownloadFailure(failure)) = &mut self.dialog else {
            return;
        };
        let Some(prompt) = failure.prompt.take() else {
            self.close_dialog(cx);
            return;
        };
        self.close_dialog(cx);
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        cx.spawn(async move |workspace, cx| {
            let result = backend
                .run(
                    Backend::launch_respond,
                    sheep_engine::LaunchResponse {
                        launch_id: prompt.launch_id.clone(),
                        prompt_id: prompt.prompt_id,
                        choice: sheep_engine::LaunchChoice::Continue,
                    },
                )
                .await;
            if let Err(error) = result {
                let _ = workspace.update(cx, |workspace, cx| {
                    if workspace
                        .sessions
                        .iter()
                        .any(|session| session.backend_id == prompt.launch_id)
                    {
                        workspace.cancel_launch(prompt.launch_id, cx);
                        workspace.report_error(error, cx);
                    }
                });
            }
        })
        .detach();
    }
}

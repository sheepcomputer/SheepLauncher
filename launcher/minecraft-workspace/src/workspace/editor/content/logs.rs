use super::*;
use std::time::Instant;

pub(in crate::workspace::editor) struct LogFile {
    pub(in crate::workspace::editor) name: String,
    pub(super) view: LogView,
    pub(in crate::workspace::editor) truncated: bool,
    pub(super) upload_revision: String,
    updated: Instant,
}

impl Editor {
    pub(in crate::workspace::editor) fn archived_log_file(&self) -> Option<&LogFile> {
        self.content
            .log
            .as_ref()
            .filter(|_| matches!(self.page, Page::ArchivedLog(_)))
    }

    pub(in crate::workspace::editor) fn displayed_log(&self) -> &LogView {
        self.archived_log_file()
            .map_or(&self.log, |file| &file.view)
    }

    pub(in crate::workspace::editor) fn displayed_log_mut(&mut self) -> &mut LogView {
        if matches!(self.page, Page::ArchivedLog(_))
            && let Some(file) = &mut self.content.log
        {
            &mut file.view
        } else {
            &mut self.log
        }
    }

    pub(in crate::workspace::editor) fn leave_archived_log(&mut self, cx: &mut Context<Self>) {
        self.content.generation += 1;
        self.content.loading = false;
        self.content.log = None;
        self.content.notice = None;
        self.cancel_upload_confirmation(cx);
        if matches!(
            self.content.upload,
            Upload::Preparing(Logs) | Upload::Publishing(Logs)
        ) {
            self.content.saving = false;
        }
        self.content.upload = Upload::Idle;
    }

    pub(in crate::workspace::editor) fn open_archived_log(
        &mut self,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self.content.log_history.get(index).cloned() else {
            return;
        };
        self.content.generation += 1;
        self.content.loading = false;
        self.content.notice = None;
        self.content.section = Logs;
        self.content.log = Some(LogFile {
            name,
            view: LogView::new_archived(cx),
            truncated: false,
            upload_revision: String::new(),
            updated: Instant::now(),
        });
        self.reload_archived_log(cx);
    }

    fn view_archived_log(&mut self, name: String, cx: &mut Context<Self>) {
        if self
            .home
            .read(cx)
            .is_ok_and(|workspace| workspace.console_as_pane())
            && let Some(path) = self
                .content
                .listing
                .items
                .iter()
                .find(|item| item.id == name)
                .and_then(|item| item.path.clone())
        {
            let instance = (!self.content.launcher_logs).then(|| self.instance.id.clone());
            if self
                .home
                .update(cx, |workspace, window, cx| {
                    let opened = workspace.open_file_console(path, instance, name.clone(), cx);
                    if opened {
                        window.activate_window();
                    }
                    opened
                })
                .unwrap_or(false)
            {
                return;
            }
        }
        let index = self
            .content
            .log_history
            .iter()
            .position(|id| *id == name)
            .unwrap_or_else(|| {
                self.content.log_history.push(name);
                self.content.log_history.len() - 1
            });
        self.select(Page::ArchivedLog(index), cx);
    }

    pub(in crate::workspace::editor) fn poll_archived_log(&mut self, cx: &mut Context<Self>) {
        if let Some(log) = self.archived_log_file()
            && log.view.following()
            && log.updated.elapsed() >= Duration::from_secs(2)
        {
            self.reload_archived_log(cx);
        }
    }

    pub(in crate::workspace::editor) fn reload_archived_log(&mut self, cx: &mut Context<Self>) {
        if !self.available || self.content.loading || self.content.saving {
            return;
        }
        let (Some(backend), Some(file)) = (self.backend.clone(), self.archived_log_file()) else {
            return;
        };
        let mut params = self.content.params(&self.instance.id);
        params["id"] = json!(file.name);
        let page = self.page;
        self.content.generation += 1;
        let generation = self.content.generation;
        self.content.loading = true;
        self.content.notice = None;
        let method = if self.content.launcher_logs {
            "launcher.logs"
        } else {
            "instances.content"
        };
        cx.spawn(async move |view, cx| {
            let result = backend.request(method, params).await;
            let _ = view.update(cx, |editor, cx| {
                if editor.page != page || editor.content.generation != generation {
                    return;
                }
                let Some(file) = &mut editor.content.log else {
                    return;
                };
                editor.content.loading = false;
                match result {
                    Ok(data) => {
                        file.view.set_archived_text(
                            data["text"].as_str().unwrap_or_default().into(),
                            cx,
                        );
                        file.truncated = data["truncated"] == true;
                        file.upload_revision =
                            data["uploadRevision"].as_str().unwrap_or_default().into();
                        file.updated = Instant::now();
                    }
                    Err(error) => {
                        file.view.pause_archived();
                        editor.content.notice = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::workspace::editor) fn archived_log_notice(&self) -> Option<&str> {
        self.content.notice.as_deref()
    }

    pub(in crate::workspace::editor) fn archived_log_busy(&self) -> bool {
        self.content.loading || self.content.saving
    }

    pub(in crate::workspace::editor) fn archived_log_upload_controls(
        &self,
    ) -> Option<Stateful<Div>> {
        self.upload_panel(Logs)
    }

    pub(in crate::workspace::editor) fn archived_log_upload_button(
        &self,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        self.upload_button(Logs, cx)
    }

    pub(super) fn archived_logs_table(&self, cx: &Context<Self>) -> Div {
        use crate::workspace::{scrollbar, table};
        let gutter = px(scrollbar::TRACK_WIDTH * 1.5);
        let c = &self.content;
        let visible = c.visible(cx);
        let editable = self.editable() && !c.loading && !c.saving;
        let generation = c.generation;
        let count = visible.len();
        let rows = uniform_list(
            "archived-logs-rows",
            count,
            cx.processor(move |editor, range: Range<usize>, _, cx| {
                range
                    .filter_map(|position| {
                        let &index = visible.get(position)?;
                        (index < editor.content.listing.items.len())
                            .then(|| editor.archived_log_row(index, position + 1 < count, cx))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&c.scroll)
        .size_full();
        let folder = c.listing.directory.clone();
        let can_open = !folder.as_os_str().is_empty();
        let toolbar = table::toolbar()
            .child(shell::search_field(c.query.clone()).flex_1().min_w_0())
            .child(self.resource_control(
                button("archived-logs-folder", "Open Folder", can_open),
                "archived-logs-folder".into(),
                can_open,
                cx,
                move |_, _, cx| cx.open_with_system(&folder),
            ))
            .child(self.resource_control(
                button(
                    "archived-logs-delete-selected",
                    "Delete Selected",
                    editable && !c.selected.is_empty(),
                ),
                "archived-logs-delete-selected".into(),
                editable && !c.selected.is_empty(),
                cx,
                move |editor, window, cx| {
                    if editor.content.generation == generation {
                        editor.trash_selected(window, cx);
                    }
                },
            ))
            .child(table::padding_button("archived-logs", cx));
        table::card()
            .flex_1()
            .min_h_0()
            .child(toolbar)
            .child(
                table::header([
                    self.resource_selection_checkbox(None, cx),
                    div().flex_1().min_w_0().child(translate("Name")),
                    div().w(px(98.)).flex_none().child(translate("Size")),
                    div().w(px(100.)).flex_none().child(translate("Actions")),
                ])
                .border_0()
                .mr(gutter),
            )
            .when(count == 0 && c.loading, |table| {
                table.child(crate::workspace::view::loading::centered_loading(
                    "archived-logs-status",
                    translate("Loading logs…"),
                    cx,
                ))
            })
            .when(count == 0 && !c.loading, |table| {
                let message = "No logs found.";
                table.child(
                    muted(translate(message))
                        .id("archived-logs-status")
                        .accessibility_id("archived-logs-status")
                        .role(Role::Status)
                        .aria_label(translate(message))
                        .p_3(),
                )
            })
            .when(count > 0, |table| {
                table.child(
                    table::scroll_rows(
                        "archived-logs-scrollbar",
                        &c.scroll.0.borrow().base_handle,
                        rows,
                    )
                    .pr(gutter),
                )
            })
    }

    fn archived_log_row(&self, index: usize, has_next: bool, cx: &Context<Self>) -> Div {
        use crate::workspace::table;
        let c = &self.content;
        let item = &c.listing.items[index];
        let size = item.size.map_or_else(
            || "—".into(),
            |bytes| format!("{} KiB", bytes.div_ceil(1024)),
        );
        let generation = c.generation;
        let selected = c.selected.contains(&index);
        let can_view = self.available && !c.loading && !c.saving;
        let can_delete = can_view && self.editable() && !item.active;
        let id = item.id.clone();
        let delete_id = Logs.resource_accessibility_id(&format!("delete/{index}"));
        let view_id = Logs.resource_accessibility_id(&format!("view/{index}"));
        let name = item.name.clone();
        let open_id = id.clone();
        table::row(cx, [])
            .w_full()
            .h(table::row_size(cx, 42., 36.))
            .when(has_next, |row| {
                row.border_b_1().border_color(color("controls.divider"))
            })
            .gap_0()
            .when(selected, |row| row.bg(color("window.selection")))
            .child(self.resource_selection_checkbox(Some(index), cx))
            .child(
                div()
                    .pl_3()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(name.clone()),
            )
            .child(div().pl_3().w(px(110.)).flex_none().child(size))
            .child(
                div()
                    .pl_3()
                    .w(px(112.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        self.resource_control(
                            button(view_id.clone(), "View", can_view)
                                .aria_label(format!("View {name}")),
                            view_id,
                            can_view,
                            cx,
                            move |editor, _, cx| {
                                if editor.content.generation == generation {
                                    editor.view_archived_log(open_id.clone(), cx);
                                }
                            },
                        ),
                    )
                    .child(self.resource_control(
                        super::super::super::account_window::hint_below(
                            resource_row_icon_button(
                                &delete_id,
                                format!("Delete {name}"),
                                "delete",
                                can_delete,
                            ),
                            translate("Delete"),
                        ),
                        delete_id,
                        can_delete,
                        cx,
                        move |editor, window, cx| {
                            if editor.content.generation == generation {
                                editor.trash_items(vec![id.clone()], window, cx);
                            }
                        },
                    )),
            )
    }
}

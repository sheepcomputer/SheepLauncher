use super::{
    Tab, Workspace,
    editor::live_console::{LogView, find_match},
    input::TextInput,
    theme,
};
use crate::launch::console;
use gpui::{ClipboardItem, Context, Div, Pixels, Render, Role, Task, Window, div, prelude::*, px};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) const KEY: &str = "ConsoleAsPane";

#[derive(PartialEq, Eq)]
enum FileState {
    Initial,
    Loading,
    Ready,
    Refreshing,
}

enum Source {
    Live(PathBuf),
    File {
        backend: std::sync::Arc<crate::backend::Backend>,
        instance: Option<String>,
        id: String,
        state: FileState,
        notice: Option<String>,
    },
}

pub(super) struct ConsolePane {
    source: Source,
    owner: gpui::WeakEntity<Workspace>,
    dismissals: super::notification::Dismissals,
    dismissed_notice: Option<String>,
    log: LogView,
    revision: Option<u64>,
    has_live_log: bool,
    width: Pixels,
    query: String,
    _refresh: Task<()>,
}

impl ConsolePane {
    fn new(source: Source, owner: gpui::WeakEntity<Workspace>, cx: &mut Context<Self>) -> Self {
        let pane_id = cx.entity_id().as_u64();
        let search = cx.new(|cx| {
            TextInput::new("", "Find in console", cx)
                .inline()
                .accessible_label("Find in console")
                .accessible_id(format!("launcher-console-search-{pane_id}"))
        });
        cx.observe(&search, |pane, search, cx| {
            let query = search.read(cx).value().to_owned();
            if pane.query != query {
                pane.query = query;
                pane.log.hit = None;
                pane.find(false, cx);
            }
        })
        .detach();
        let interval = match &source {
            Source::Live(_) => Duration::from_millis(350),
            Source::File { .. } => Duration::from_secs(2),
        };
        let refresh = cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                if view.update(cx, |view, cx| view.refresh(cx)).is_err() {
                    break;
                }
            }
        });
        let mut pane = Self {
            log: LogView::with_search(search, cx.focus_handle(), false),
            width: px(1.),
            query: String::new(),
            source,
            owner,
            dismissals: Default::default(),
            dismissed_notice: None,
            revision: None,
            has_live_log: false,
            _refresh: refresh,
        };
        pane.refresh(cx);
        pane
    }

    fn file_notification(&self, pane_id: u64, cx: &Context<Self>) -> Option<Div> {
        let Source::File {
            notice: Some(notice),
            ..
        } = &self.source
        else {
            return None;
        };
        if self.dismissed_notice.as_ref() == Some(notice) {
            return None;
        }
        let id = format!("console-file-notice-{pane_id}");
        let message = if notice == "Log truncated" {
            super::notification::Notification::status(
                id,
                super::preferences::translate("Log truncated"),
            )
        } else {
            super::notification::Notification::new(id, notice.clone())
        };
        let text = notice.clone();
        Some(self.dismissals.single(
            format!("console-file-notification-{pane_id}"),
            "Console notification",
            message,
            &self.owner,
            cx,
            move |pane: &mut Self, cx| {
                pane.dismissed_notice = Some(text.clone());
                cx.notify();
            },
        ))
    }

    fn find(&mut self, reverse: bool, cx: &mut Context<Self>) {
        self.log.hit = find_match(
            &self.log.text,
            &self.query,
            self.log.hit.as_ref().map(|hit| hit.index),
            reverse,
        );
        if self.log.hit.is_some() {
            self.log.set_following(false);
            self.log.reveal_pending = true;
        }
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let path = match &mut self.source {
            Source::Live(path) => path,
            Source::File {
                backend,
                instance,
                id,
                state,
                ..
            } => {
                if matches!(state, FileState::Refreshing | FileState::Loading)
                    || !self.log.following()
                {
                    return;
                }
                *state = if *state == FileState::Initial {
                    FileState::Loading
                } else {
                    FileState::Refreshing
                };
                let backend = backend.clone();
                let mut params = json!({"section":"logs","id":id});
                let method = if let Some(instance) = instance {
                    params["instanceId"] = json!(instance);
                    "instances.content"
                } else {
                    "launcher.logs"
                };
                cx.spawn(async move |view, cx| {
                    let result = backend.request(method, params).await;
                    let _ = view.update(cx, |pane, cx| {
                        let Source::File { state, notice, .. } = &mut pane.source else {
                            return;
                        };
                        let initial = *state == FileState::Loading;
                        *state = FileState::Ready;
                        match result {
                            Ok(data) => {
                                let truncated = data["truncated"] == true;
                                let next = truncated.then(|| "Log truncated".to_owned());
                                let text = data["text"].as_str().unwrap_or_default();
                                if !initial && *notice == next && text == pane.log.text {
                                    return;
                                }
                                if *notice != next {
                                    pane.dismissed_notice = None;
                                }
                                *notice = next;
                                pane.log.set_text(text.to_owned(), false, Vec::new(), cx);
                            }
                            Err(error) => {
                                if notice.as_ref() != Some(&error) {
                                    pane.dismissed_notice = None;
                                }
                                *notice = Some(error);
                                pane.log.set_following(false);
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
                return;
            }
        };
        let Some(snapshot) = console::snapshot_changed(path, self.revision) else {
            return;
        };
        self.revision = Some(snapshot.revision);
        self.has_live_log = !snapshot.show_saved_log;
        if self.has_live_log {
            self.log.set_text(snapshot.text, false, snapshot.levels, cx);
        }
        cx.notify();
    }
}

impl Render for ConsolePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use super::{
            editor::button,
            preferences::{shell, translate},
        };
        let pane_id = cx.entity_id().as_u64();
        let ready = !self.log.text.is_empty();
        let output = self.log.output(
            self.width,
            matches!(self.source, Source::File { .. }),
            Some(pane_id),
            window,
            cx,
            |pane| &mut pane.log,
        );
        let searchable = ready && !self.query.trim().is_empty();
        let find = |id, label, reverse| {
            shell::action(
                button(id, label, searchable),
                format!("{id}-{pane_id}"),
                searchable,
                cx,
                move |pane, _, cx| pane.find(reverse, cx),
            )
        };
        div()
            .id("launcher-console-pane")
            .accessibility_id(format!("launcher-console-pane-{pane_id}"))
            .role(Role::Region)
            .aria_label(translate("Console output"))
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(theme::color("controls.logBackground"))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .child(
                        shell::search_field(self.log.search.clone())
                            .flex_1()
                            .min_w(px(90.))
                            .when_some(self.log.hit.as_ref(), |field, hit| {
                                field.child(div().text_size(px(11.)).child(format!(
                                    "{}/{}",
                                    hit.index + 1,
                                    hit.total
                                )))
                            })
                            .on_key_down(cx.listener(
                                |pane, event: &gpui::KeyDownEvent, window, cx| {
                                    if event.keystroke.key == "enter"
                                        && !pane.log.search.read(cx).is_composing()
                                    {
                                        pane.find(event.keystroke.modifiers.shift, cx);
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                },
                            )),
                    )
                    .child(find("launcher-console-previous", "Find Previous", true))
                    .child(find("launcher-console-next", "Find Next", false))
                    .child(translate("Follow"))
                    .child(shell::action(
                        shell::toggle(
                            "launcher-console-follow",
                            translate("Follow"),
                            self.log.following(),
                        ),
                        format!("launcher-console-follow-{pane_id}"),
                        true,
                        cx,
                        |pane, _, cx| {
                            pane.log.set_following(!pane.log.following());
                            if pane.log.following() {
                                pane.refresh(cx);
                            }
                            cx.notify();
                        },
                    ))
                    .child(shell::action(
                        super::account_window::hint_below(
                            button("launcher-console-copy", "", ready)
                                .aria_label(translate("Copy Log"))
                                .w(px(29.))
                                .px_0()
                                .child(crate::icons::inherited_glyph("copy").size(px(15.))),
                            translate("Copy Log"),
                        ),
                        format!("launcher-console-copy-{pane_id}"),
                        ready,
                        cx,
                        |pane, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(pane.log.text.clone()));
                        },
                    )),
            )
            .when(ready, |pane| pane.child(output))
            .children(self.file_notification(pane_id, cx).map(gpui::deferred))
            .when(!ready, |pane| {
                let id = format!("launcher-console-empty-{pane_id}");
                match &self.source {
                    Source::File {
                        state: FileState::Loading,
                        ..
                    } => pane.child(
                        div()
                            .id("launcher-console-empty")
                            .accessibility_id(id)
                            .role(Role::Status)
                            .p_3()
                            .child(translate("Loading…")),
                    ),
                    Source::File {
                        notice: Some(_), ..
                    } => pane,
                    source => pane.child(super::editor::live_console::empty_log(
                        id,
                        if matches!(source, Source::File { .. }) {
                            "logs"
                        } else {
                            "console"
                        },
                        "No console output available.",
                    )),
                }
            })
    }
}

impl Workspace {
    pub(super) fn console_as_pane(&self) -> bool {
        self.launcher
            .as_ref()
            .and_then(|launcher| launcher.read_preferences().ok())
            .and_then(|config| crate::client::setting(&config, KEY))
            .is_some_and(|value| value.eq_ignore_ascii_case("true"))
    }

    pub(super) fn open_file_console(
        &mut self,
        path: PathBuf,
        instance: Option<String>,
        id: String,
        cx: &mut Context<Self>,
    ) -> bool {
        let pane = Tab::Console(path.clone());
        if self.tabs.tab_id(&pane).is_some() {
            self.select_tab(pane, cx);
            return true;
        }
        let Some(backend) = self.sheep_backend().cloned() else {
            return false;
        };
        let target = instance
            .as_ref()
            .and_then(|id| self.instances.iter().find(|i| &i.id == id))
            .map(|i| Tab::Game(i.path.clone()))
            .unwrap_or_else(|| self.tabs.selected().clone());
        let owner = cx.weak_entity();
        let view = cx.new(|cx| {
            ConsolePane::new(
                Source::File {
                    backend,
                    instance,
                    id,
                    state: FileState::Initial,
                    notice: None,
                },
                owner,
                cx,
            )
        });
        self.console_panes.insert(path, view);
        self.tabs.open_console(pane, &target);
        self.tab_selected(cx);
        true
    }

    pub(super) fn open_console_pane(&mut self, id: &str, focus: bool, cx: &mut Context<Self>) {
        let Some(path) = self
            .instances
            .iter()
            .find(|instance| instance.id == id)
            .map(|instance| instance.path.clone())
        else {
            return;
        };
        let pane = Tab::Console(path.clone());
        if self.tabs.tab_id(&pane).is_some() {
            if focus {
                self.select_tab(pane, cx);
            }
            return;
        }

        let owner = cx.weak_entity();
        let view = cx.new(|cx| ConsolePane::new(Source::Live(path.clone()), owner, cx));
        if let Some(backend) = self.sheep_backend().cloned() {
            let view = view.downgrade();
            let id = id.to_owned();
            cx.spawn(async move |_, cx| {
                let Ok(details) = backend
                    .request("instances.details", json!({ "instanceId": id }))
                    .await
                else {
                    return;
                };
                let _ = view.update(cx, |pane, cx| {
                    pane.refresh(cx);
                    if !pane.has_live_log
                        && let Some(text) = details["latestLog"].as_str()
                        && !text.is_empty()
                    {
                        pane.log.set_text(text.to_owned(), false, Vec::new(), cx);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.console_panes.insert(path.clone(), view);
        let previous = self.tabs.selected().clone();
        self.tabs.open_console(pane, &Tab::Game(path));
        if !focus {
            self.tabs.select(previous);
        }
        self.tab_selected(cx);
    }

    pub(super) fn console_pane_view(&self, path: &Path, width: f32, cx: &mut Context<Self>) -> Div {
        let pane = self.console_panes.get(path);
        if let Some(pane) = pane {
            let width = px((width - 28.).max(24.));
            if pane.read(cx).width != width {
                pane.update(cx, |pane, cx| {
                    pane.width = width;
                    cx.notify();
                });
            }
        }
        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .children(pane.cloned())
    }
}

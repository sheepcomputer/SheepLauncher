use super::{Tab, Workspace, scrollbar, theme};
use crate::backend::LogLevel;
use crate::launch::console;
use gpui::{
    ClipboardItem, Context, Div, ListHorizontalSizingBehavior, Render, Role, Task,
    UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};
use serde_json::json;
use std::{
    ops::Range,
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) const KEY: &str = "ConsoleAsPane";

pub(super) struct ConsolePane {
    path: PathBuf,
    text: String,
    lines: Vec<Range<usize>>,
    levels: Vec<LogLevel>,
    widest: usize,
    revision: Option<u64>,
    has_live_log: bool,
    colors: bool,
    following: bool,
    scroll: UniformListScrollHandle,
    _refresh: Task<()>,
}

impl ConsolePane {
    fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let refresh = cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                if view.update(cx, |view, cx| view.refresh(cx)).is_err() {
                    break;
                }
            }
        });
        let mut pane = Self {
            colors: console::display(&path).colors,
            path,
            text: String::new(),
            lines: Vec::new(),
            levels: Vec::new(),
            widest: 0,
            revision: None,
            has_live_log: false,
            following: true,
            scroll: Default::default(),
            _refresh: refresh,
        };
        pane.refresh(cx);
        pane
    }

    fn load_text(&mut self, text: String, levels: Vec<LogLevel>) {
        if self.text != text {
            self.lines.clear();
            let mut start = 0;
            for line in text.split_inclusive('\n') {
                let len = line.trim_end_matches(['\r', '\n']).len();
                self.lines.push(start..start + len);
                start += line.len();
            }
            self.widest = self
                .lines
                .iter()
                .enumerate()
                .max_by_key(|(_, line)| line.len())
                .map_or(0, |(index, _)| index);
            self.text = text;
        }
        self.levels = levels;
        if self.following {
            self.scroll_to_end();
        }
    }

    fn scroll_to_end(&self) {
        if let Some(index) = self.lines.len().checked_sub(1) {
            self.scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Bottom);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = console::snapshot_changed(&self.path, self.revision) else {
            return;
        };
        self.revision = Some(snapshot.revision);
        self.colors = snapshot.display.colors;
        self.has_live_log = !snapshot.show_saved_log;
        if self.has_live_log {
            self.load_text(snapshot.text, snapshot.levels);
        }
        cx.notify();
    }
}

impl Render for ConsolePane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use super::{
            editor::button,
            preferences::{shell, translate},
        };
        let (font, points) = theme::console_font();
        let height = px(points + 8.);
        let ready = !self.lines.is_empty();
        let pane_id = cx.entity_id().as_u64();
        let rows = uniform_list(
            "console-pane-lines",
            self.lines.len(),
            cx.processor(move |pane, indices: Range<usize>, _, _| {
                indices
                    .filter_map(|index| {
                        let line = &pane.text[pane.lines.get(index)?.clone()];
                        let (foreground, background) = if pane.colors {
                            theme::live_log_colors(
                                line,
                                pane.levels.get(index).copied().unwrap_or_default(),
                            )
                        } else {
                            (None, None)
                        };
                        Some(
                            div()
                                .h(height)
                                .line_height(height)
                                .px_2()
                                .whitespace_nowrap()
                                .when_some(foreground, |row, color| row.text_color(color))
                                .when_some(background, |row, color| row.bg(color))
                                .child(line.to_owned()),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .with_width_from_item(Some(self.widest))
        .track_scroll(&self.scroll)
        .size_full()
        .font_family(font)
        .text_size(px(points));
        let scroll = self.scroll.0.borrow().base_handle.clone();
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
                    .child(translate("Follow output"))
                    .child(shell::action(
                        shell::toggle(
                            "launcher-console-follow",
                            translate("Follow output"),
                            self.following,
                        ),
                        format!("launcher-console-follow-{pane_id}"),
                        true,
                        cx,
                        |pane, _, cx| {
                            pane.following = !pane.following;
                            if pane.following {
                                pane.scroll_to_end();
                            }
                            cx.notify();
                        },
                    ))
                    .child(shell::action(
                        button("launcher-console-copy", "Copy Log", ready).ml_auto(),
                        format!("launcher-console-copy-{pane_id}"),
                        ready,
                        cx,
                        |pane, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(pane.text.clone()));
                        },
                    )),
            )
            .when_else(
                ready,
                |pane| {
                    pane.child(
                        scrollbar::horizontal_viewport(
                            &scroll,
                            scrollbar::with_scrollbar("launcher-console-scrollbar", &scroll, rows),
                        )
                        .flex_1()
                        .min_h_0(),
                    )
                    .child(scrollbar::horizontal_track(
                        "launcher-console-horizontal-scrollbar",
                        &scroll,
                    ))
                },
                |pane| {
                    pane.child(
                        div()
                            .id("launcher-console-empty")
                            .accessibility_id(format!("launcher-console-empty-{pane_id}"))
                            .role(Role::Status)
                            .p_3()
                            .child(translate("No console output available.")),
                    )
                },
            )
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

        let view = cx.new(|cx| ConsolePane::new(path.clone(), cx));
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
                        pane.load_text(text.to_owned(), Vec::new());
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

    pub(super) fn console_pane_view(&self, path: &Path) -> Div {
        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .children(self.console_panes.get(path).cloned())
    }
}

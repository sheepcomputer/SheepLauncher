use super::{
    Tab, Workspace,
    editor::live_console::{Hit, find_match, measure_line},
    input::TextInput,
    scrollbar, theme,
};
use crate::backend::LogLevel;
use crate::launch::console;
use gpui::{
    ClipboardItem, Context, Div, Entity, IndentAdjustment, LineFragment,
    ListHorizontalSizingBehavior, Pixels, Render, Role, SharedString, Task,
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
    rows: Vec<(usize, Range<usize>)>,
    width: Pixels,
    layout: Option<(SharedString, f32, Pixels)>,
    search: Entity<TextInput>,
    query: String,
    hit: Option<Hit>,
    reveal_hit: bool,
    following: bool,
    scroll: UniformListScrollHandle,
    _refresh: Task<()>,
}

impl ConsolePane {
    fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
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
                pane.hit = None;
                pane.find(false, cx);
            }
        })
        .detach();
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
            rows: Vec::new(),
            width: px(1.),
            layout: None,
            search,
            query: String::new(),
            hit: None,
            reveal_hit: false,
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
            let match_index = self
                .hit
                .as_ref()
                .filter(|_| text.starts_with(&self.text))
                .map(|hit| hit.index);
            self.text = text;
            self.layout = None;
            self.hit = match_index
                .and_then(|index| find_match(&self.text, &self.query, index.checked_sub(1), false));
        }
        self.levels = levels;
    }

    fn find(&mut self, reverse: bool, cx: &mut Context<Self>) {
        self.hit = find_match(
            &self.text,
            &self.query,
            self.hit.as_ref().map(|hit| hit.index),
            reverse,
        );
        if self.hit.is_some() {
            self.following = false;
            self.reveal_hit = true;
        }
        cx.notify();
    }

    fn update_layout(&mut self, font: SharedString, points: f32, wrap: bool, cx: &Context<Self>) {
        let width = if wrap { self.width } else { px(0.) };
        let layout = (font.clone(), points, width);
        if self.layout.as_ref() == Some(&layout) {
            return;
        }
        self.layout = Some(layout);
        self.rows.clear();
        let mut wrapper = cx.text_system().line_wrapper(gpui::font(font), px(points));
        for (line, range) in self.lines.iter().enumerate() {
            let mut start = range.start;
            if wrap {
                for boundary in wrapper.wrap_line(
                    &[LineFragment::text(&self.text[range.clone()])],
                    width,
                    IndentAdjustment::NoIndent,
                ) {
                    let end = range.start + boundary.ix;
                    self.rows.push((line, start..end));
                    start = end;
                }
            }
            self.rows.push((line, start..range.end));
        }
        if self.following {
            self.scroll_to_end();
        }
    }

    fn scroll_to_end(&self) {
        if let Some(index) = self.rows.len().checked_sub(1) {
            self.scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Bottom);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = console::snapshot_changed(&self.path, self.revision) else {
            return;
        };
        self.revision = Some(snapshot.revision);
        self.has_live_log = !snapshot.show_saved_log;
        if self.has_live_log {
            self.load_text(snapshot.text, snapshot.levels);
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
        let (font, points) = theme::console_font();
        let display = console::display();
        self.update_layout(font.clone(), points, display.wrap, cx);
        if std::mem::take(&mut self.reveal_hit)
            && let Some(hit) = &self.hit
        {
            let index = self
                .rows
                .partition_point(|(_, range)| range.end <= hit.range.start);
            self.scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Center);
            if !display.wrap
                && let Some((_, range)) = self.rows.get(index)
            {
                let layout = measure_line(
                    window.text_system(),
                    &self.text[range.clone()],
                    &gpui::font(font.clone()),
                    points,
                );
                let x = layout.x_for_index(hit.range.start - range.start);
                let scroll = &self.scroll.0.borrow().base_handle;
                scroll.set_offset(gpui::point(-x, scroll.offset().y));
            }
        }
        let height = px(points + 8.);
        let ready = !self.lines.is_empty();
        let pane_id = cx.entity_id().as_u64();
        let rows = uniform_list(
            "console-pane-lines",
            self.rows.len(),
            cx.processor(move |pane, indices: Range<usize>, _, _| {
                indices
                    .filter_map(|index| {
                        let (line_index, range) = pane.rows.get(index)?;
                        let line = &pane.text[range.clone()];
                        let (foreground, background) = if display.colors {
                            theme::live_log_colors(
                                &pane.text[pane.lines[*line_index].clone()],
                                pane.levels.get(*line_index).copied().unwrap_or_default(),
                            )
                        } else {
                            (None, None)
                        };
                        let matched = pane.hit.as_ref().and_then(|hit| {
                            let start = range.start.max(hit.range.start);
                            let end = range.end.min(hit.range.end);
                            (start < end).then(|| start - range.start..end - range.start)
                        });
                        let text = gpui::StyledText::new(line.to_owned()).with_highlights(
                            matched.map(|range| {
                                (
                                    range,
                                    gpui::HighlightStyle {
                                        background_color: Some(
                                            theme::color("controls.switchActive").into(),
                                        ),
                                        color: Some(theme::color("window.background").into()),
                                        ..Default::default()
                                    },
                                )
                            }),
                        );
                        Some(
                            div()
                                .h(height)
                                .line_height(height)
                                .px_2()
                                .whitespace_nowrap()
                                .when_some(foreground, |row, color| row.text_color(color))
                                .when_some(background, |row, color| row.bg(color))
                                .child(text),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .when(!display.wrap, |rows| {
            rows.with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .with_width_from_item(Some(self.widest))
        })
        .track_scroll(&self.scroll)
        .size_full()
        .font_family(font)
        .text_size(px(points));
        let scroll = self.scroll.0.borrow().base_handle.clone();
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
                        shell::search_field(self.search.clone())
                            .flex_1()
                            .min_w(px(90.))
                            .when_some(self.hit.as_ref(), |field, hit| {
                                field.child(div().text_size(px(11.)).child(format!(
                                    "{}/{}",
                                    hit.index + 1,
                                    hit.total
                                )))
                            })
                            .on_key_down(cx.listener(
                                |pane, event: &gpui::KeyDownEvent, window, cx| {
                                    if event.keystroke.key == "enter"
                                        && !pane.search.read(cx).is_composing()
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
                            cx.write_to_clipboard(ClipboardItem::new_string(pane.text.clone()));
                        },
                    )),
            )
            .when_else(
                ready,
                |pane| {
                    if display.wrap {
                        return pane.child(
                            scrollbar::with_scrollbar("launcher-console-scrollbar", &scroll, rows)
                                .flex_1()
                                .min_h_0(),
                        );
                    }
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

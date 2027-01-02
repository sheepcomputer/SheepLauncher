use super::*;
mod upload;
use crate::backend::LogLevel;
use gpui::{
    CursorStyle, HighlightStyle, IndentAdjustment, KeyDownEvent, LineFragment,
    ListHorizontalSizingBehavior, MouseButton, Point, StyledText,
};

pub(in crate::workspace) fn empty_log(
    id: impl Into<SharedString>,
    icon: &'static str,
    message: &'static str,
) -> Stateful<Div> {
    let id = id.into();
    let label = translate(message);
    div()
        .id(id.clone())
        .accessibility_id(id)
        .role(Role::Status)
        .aria_label(label.clone())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .items_center()
        .justify_center()
        .gap_3()
        .child(glyph(icon, color("window.mutedText").into()).size(px(29.)))
        .child(navigation::muted(label).text_center())
}

struct Row {
    line: usize,
    range: Range<usize>,
}

pub(in crate::workspace) struct Hit {
    pub(in crate::workspace) range: Range<usize>,
    pub(in crate::workspace) index: usize,
    pub(in crate::workspace) total: usize,
}

#[derive(PartialEq, Eq)]
enum Tracking {
    Following,
    Browsing,
    Paused,
}

pub(in crate::workspace) struct LogView {
    upload: upload::Upload,
    pub(in crate::workspace) text: String,
    levels: Vec<LogLevel>,
    rows: Vec<Row>,
    widest: (usize, Pixels),
    pub(in crate::workspace) reveal_pending: bool,
    layout: Option<(SharedString, f32, Option<Pixels>)>,
    revision: Option<u64>,
    launch_revision: u64,
    saved_log: bool,
    tracking: Tracking,
    display: console::Display,
    pub(in crate::workspace) hit: Option<Hit>,
    missed: bool,
    pub(in crate::workspace) search: Entity<TextInput>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    anchor: usize,
    cursor: usize,
    selecting: bool,
}

fn source_range(line: &str, folded: Range<usize>) -> Range<usize> {
    if line.is_ascii() {
        return folded;
    }
    let mut start = 0;
    let mut offset = 0;
    for (index, ch) in line.char_indices() {
        if offset <= folded.start {
            start = index;
        }
        offset += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
        if offset >= folded.end {
            return start..index + ch.len_utf8();
        }
    }
    start..line.len()
}

pub(in crate::workspace) fn find_match(
    text: &str,
    query: &str,
    previous: Option<usize>,
    reverse: bool,
) -> Option<Hit> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    let folded = text.to_lowercase();
    let total = folded.matches(&query).count();
    if total == 0 {
        return None;
    }
    let index = if reverse {
        previous
            .unwrap_or(0)
            .checked_sub(1)
            .unwrap_or(total - 1)
            .min(total - 1)
    } else {
        previous.map_or(0, |i| (i + 1) % total)
    };
    let (offset, _) = folded.match_indices(&query).nth(index)?;
    Some(Hit {
        range: source_range(text, offset..offset + query.len()),
        index,
        total,
    })
}

pub(in crate::workspace) fn measure_line(
    system: &gpui::WindowTextSystem,
    text: &str,
    font: &gpui::Font,
    points: f32,
) -> Arc<gpui::LineLayout> {
    system.layout_line(
        text,
        px(points),
        &[gpui::TextRun {
            len: text.len(),
            font: font.clone(),
            ..Default::default()
        }],
        None,
    )
}

fn reveal_offset(left: Pixels, width: Pixels, span: Range<Pixels>) -> Pixels {
    if span.start >= left && span.end <= left + width {
        return left;
    }
    let extra = (width - (span.end - span.start)).max(px(0.));
    (span.start - extra * 0.5).max(px(0.))
}

impl LogView {
    pub(super) fn new(cx: &mut Context<Editor>) -> Self {
        Self::new_view(false, cx)
    }

    pub(super) fn new_archived(cx: &mut Context<Editor>) -> Self {
        Self::new_view(true, cx)
    }

    fn new_view(archived: bool, cx: &mut Context<Editor>) -> Self {
        let search = cx.new(|cx| {
            TextInput::search(cx)
                .inline()
                .accessible_label("Find in console")
                .accessible_id(if archived {
                    "archived-log-filter"
                } else {
                    "console-search"
                })
        });
        let mut last_query = String::new();
        cx.observe(&search, move |editor, search, cx| {
            let query = search.read(cx).value();
            if query == last_query {
                return;
            }
            query.clone_into(&mut last_query);
            let log = editor.displayed_log_mut();
            if log.search == search {
                log.hit = None;
                log.missed = false;
            }
            cx.notify();
        })
        .detach();
        Self::with_search(search, cx.focus_handle(), archived)
    }

    pub(in crate::workspace) fn with_search(
        search: Entity<TextInput>,
        focus: FocusHandle,
        archived: bool,
    ) -> Self {
        Self {
            upload: Default::default(),
            text: String::new(),
            levels: Vec::new(),
            rows: Vec::new(),
            widest: (0, px(0.)),
            reveal_pending: false,
            layout: None,
            revision: None,
            launch_revision: 0,
            saved_log: !archived,
            tracking: if archived {
                Tracking::Paused
            } else {
                Tracking::Following
            },
            display: console::display(),
            search,
            hit: None,
            missed: false,
            scroll: Default::default(),
            focus,
            anchor: 0,
            cursor: 0,
            selecting: false,
        }
    }

    pub(super) fn text_is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub(in crate::workspace) fn copy_log(&self, cx: &mut gpui::App) {
        cx.write_to_clipboard(ClipboardItem::new_string(
            sheep_engine::upload::anonymize_log(&self.text),
        ));
    }

    pub(in crate::workspace) fn following(&self) -> bool {
        self.tracking == Tracking::Following
    }

    pub(super) fn pause_archived(&mut self) {
        self.tracking = Tracking::Paused;
    }

    pub(super) fn set_archived_text(&mut self, text: String, cx: &Context<Editor>) {
        self.set_text(text, false, Vec::new(), cx);
    }

    pub(super) fn follows_saved_log(&self) -> bool {
        self.saved_log && self.tracking != Tracking::Paused
    }

    pub(in crate::workspace) fn set_text(
        &mut self,
        text: String,
        saved_log: bool,
        levels: Vec<LogLevel>,
        cx: &gpui::App,
    ) {
        if self.saved_log == saved_log && self.text == text {
            self.levels = levels;
            return;
        }
        if self.saved_log != saved_log
            || !self.text.ends_with('\n')
            || !text.starts_with(&self.text)
        {
            self.rows.clear();
            if self.saved_log != saved_log || !text.starts_with(&self.text) {
                self.anchor = 0;
                self.cursor = 0;
                self.selecting = false;
            }
            self.hit = None;
            self.missed = false;
        } else if self.hit.is_some() || self.missed {
            let query = self.search.read(cx).value().trim().to_lowercase();
            if !query.is_empty() {
                let added = text[self.text.len()..]
                    .to_lowercase()
                    .matches(&query)
                    .count();
                if let Some(hit) = &mut self.hit {
                    hit.total += added;
                }
                if added > 0 {
                    self.missed = false;
                }
            }
        }
        self.levels = levels;
        self.text = text;
        self.saved_log = saved_log;
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn select(&mut self, offset: usize, extend: bool) {
        if !extend {
            self.anchor = offset;
        }
        self.cursor = offset;
        if self.tracking == Tracking::Following {
            self.tracking = Tracking::Browsing;
        }
    }

    fn row_layout(&self, row: &Row, window: &Window) -> Arc<gpui::LineLayout> {
        let (font, points) = theme::console_font();
        measure_line(
            window.text_system(),
            &self.text[row.range.clone()],
            &gpui::font(font),
            points,
        )
    }

    fn offset_at(&self, position: Point<Pixels>, window: &Window) -> Option<usize> {
        let (_, points) = theme::console_font();
        let scroll = &self.scroll.0.borrow().base_handle;
        let bounds = scroll.bounds();
        let origin = bounds.origin + scroll.offset();
        let index = (f32::from(position.y - origin.y) / (points + 8.)) as usize;
        let row = self
            .rows
            .get(index.min(self.rows.len().saturating_sub(1)))?;
        let x = position.x - origin.x - px(8.);
        Some(row.range.start + self.row_layout(row, window).closest_index_for_x(x))
    }

    fn row_index(&self, offset: usize) -> usize {
        self.rows
            .partition_point(|row| row.range.start <= offset)
            .saturating_sub(1)
    }

    fn keyboard_select(&mut self, event: &KeyDownEvent, window: &Window) -> bool {
        let modifiers = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        let index = self.row_index(self.cursor);
        let Some(row) = self.rows.get(index) else {
            return false;
        };
        let selection = self.selection();
        let offset = match key {
            "a" if crate::workspace::input::shortcut(modifiers) => {
                self.anchor = 0;
                self.select(self.text.len(), true);
                return true;
            }
            "left" if !modifiers.shift && !selection.is_empty() => selection.start,
            "right" if !modifiers.shift && !selection.is_empty() => selection.end,
            "left" if modifiers.platform => row.range.start,
            "right" if modifiers.platform => row.range.end,
            "left" => self.text[..self.cursor]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i),
            "right" => {
                self.cursor
                    + self.text[self.cursor..]
                        .chars()
                        .next()
                        .map_or(0, char::len_utf8)
            }
            "home" | "up" if crate::workspace::input::shortcut_with_shift(modifiers) => 0,
            "end" | "down" if crate::workspace::input::shortcut_with_shift(modifiers) => {
                self.text.len()
            }
            "home" => row.range.start,
            "end" => row.range.end,
            "up" | "down" => {
                let next = if key == "up" {
                    index.saturating_sub(1)
                } else {
                    (index + 1).min(self.rows.len() - 1)
                };
                let target = &self.rows[next];
                let x = self
                    .row_layout(row, window)
                    .x_for_index(self.cursor.min(row.range.end) - row.range.start);
                target.range.start + self.row_layout(target, window).closest_index_for_x(x)
            }
            _ => return false,
        };
        self.select(offset, modifiers.shift);
        let row_index = self.row_index(offset);
        self.scroll
            .scroll_to_item(row_index, gpui::ScrollStrategy::Nearest);
        if !self.display.wrap {
            let row = &self.rows[row_index];
            let x = self
                .row_layout(row, window)
                .x_for_index(offset.min(row.range.end) - row.range.start)
                + px(8.);
            let scroll = &self.scroll.0.borrow().base_handle;
            let current = scroll.offset();
            let left = reveal_offset(-current.x, scroll.bounds().size.width, x..x);
            scroll.set_offset(gpui::point(-left, current.y));
        }
        true
    }

    fn reveal_hit(&self, window: &Window, font: SharedString, points: f32) {
        let Some(hit) = &self.hit else {
            return;
        };
        let index = self
            .rows
            .partition_point(|row| row.range.end <= hit.range.start);
        let Some(row) = self.rows.get(index) else {
            return;
        };
        self.scroll
            .scroll_to_item(index, gpui::ScrollStrategy::Center);
        if self.display.wrap {
            return;
        }

        let text = &self.text[row.range.clone()];
        let layout = measure_line(window.text_system(), text, &gpui::font(font), points);
        let start = layout.x_for_index(hit.range.start - row.range.start);
        let end = layout.x_for_index(hit.range.end.min(row.range.end) - row.range.start);
        let scroll = &self.scroll.0.borrow().base_handle;
        let offset = scroll.offset();
        let width = (scroll.bounds().size.width - px(28.)).max(px(1.));
        let left = reveal_offset(-offset.x, width, start..end);
        scroll.set_offset(gpui::point(-left, offset.y));
    }

    fn scroll_to_latest(&self) {
        if let Some(index) = self.rows.len().checked_sub(1) {
            self.scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Bottom);
        }
    }

    fn layout_rows(&mut self, font: SharedString, points: f32, available: Pixels, cx: &gpui::App) {
        let width = self.display.wrap.then_some(available);
        let layout = (font.clone(), points, width);
        let changed = self.layout.as_ref() != Some(&layout);
        if changed {
            self.layout = Some(layout);
            self.rows.clear();
            let scroll = &self.scroll.0.borrow().base_handle;
            scroll.set_offset(gpui::point(px(0.), scroll.offset().y));
        }
        let (first, mut start) = self.rows.last().map_or((0, 0), |row| {
            (
                row.line + 1,
                self.text[row.range.end..]
                    .find('\n')
                    .map_or(self.text.len(), |n| row.range.end + n + 1),
            )
        });
        if start >= self.text.len() {
            return;
        }
        if first == 0 {
            self.widest = (0, px(0.));
        }
        let font = gpui::font(font);
        let mut wrapper = cx.text_system().line_wrapper(font.clone(), px(points));
        let mut measurements = None;
        let mut measured_bytes = 0;

        for (i, raw) in self.text[start..].split_inclusive('\n').enumerate() {
            let line = first + i;
            let text = raw.trim_end_matches(['\n', '\r']);
            let mut from = start;
            if let Some(width) = width {
                for boundary in wrapper.wrap_line(
                    &[LineFragment::text(text)],
                    width,
                    IndentAdjustment::NoIndent,
                ) {
                    let end = start + boundary.ix;
                    self.rows.push(Row {
                        line,
                        range: from..end,
                    });
                    from = end;
                }
            } else if !text.is_empty() {
                if measured_bytes >= 128 * 1024 || i.is_multiple_of(1024) {
                    measurements = None;
                    measured_bytes = 0;
                }
                let system = measurements
                    .get_or_insert_with(|| gpui::WindowTextSystem::new(cx.text_system().clone()));
                let measured = measure_line(system, text, &font, points).width;
                measured_bytes += text.len();
                if measured > self.widest.1 {
                    self.widest = (line, measured);
                }
            }
            self.rows.push(Row {
                line,
                range: from..start + text.len(),
            });
            start += raw.len();
        }
        if self.tracking == Tracking::Following {
            self.scroll_to_latest();
        } else if changed {
            self.reveal_pending = true;
        }
    }
}

impl Editor {
    pub(super) fn refresh_log(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = console::snapshot_changed(&self.directory, self.log.revision) else {
            return;
        };
        if snapshot.paused {
            self.log.tracking = Tracking::Paused;
        } else if self.log.launch_revision != snapshot.launch_revision
            || self.log.tracking == Tracking::Paused
        {
            self.log.tracking = Tracking::Following;
        }
        if self.log.launch_revision != snapshot.launch_revision {
            self.log.upload = Default::default();
            self.log.anchor = 0;
            self.log.cursor = 0;
            self.log.selecting = false;
        }
        self.log.launch_revision = snapshot.launch_revision;
        self.log.revision = Some(snapshot.revision);
        if snapshot.show_saved_log {
            self.log.saved_log = true;
            self.show_latest_log(cx);
            if self.details.data.is_none() && !self.details.loading {
                self.refresh_details(cx);
            }
        } else {
            self.log.set_text(snapshot.text, false, snapshot.levels, cx);
            cx.notify();
        }
    }

    pub(super) fn show_latest_log(&mut self, cx: &mut Context<Self>) {
        if !self.log.follows_saved_log() {
            return;
        }
        let text = self
            .details
            .data
            .as_ref()
            .map(|data| data.latest_log.clone())
            .unwrap_or_default();
        self.log.set_text(text, true, Vec::new(), cx);
        cx.notify();
    }

    pub(super) fn find_log(&mut self, reverse: bool, cx: &mut Context<Self>) {
        let log = self.displayed_log_mut();
        let query = log.search.read(cx).value();
        if query.trim().is_empty() || log.text.is_empty() {
            return;
        }
        log.hit = find_match(
            &log.text,
            query,
            log.hit.as_ref().map(|hit| hit.index),
            reverse,
        );
        log.missed = log.hit.is_none();
        if !log.missed {
            if log.tracking == Tracking::Following {
                log.tracking = Tracking::Browsing;
            }
            log.reveal_pending = true;
        }
        cx.notify();
    }

    fn clear_log(&mut self, cx: &mut Context<Self>) {
        if console::clear(&self.directory, self.log.launch_revision) {
            if self.log.tracking == Tracking::Browsing {
                self.log.tracking = Tracking::Following;
            }
            self.log.cancel_pending_upload();
            self.log.set_text(String::new(), false, Vec::new(), cx);
            self.log.reveal_pending = false;
            self.log
                .scroll
                .0
                .borrow()
                .base_handle
                .set_offset(gpui::point(px(0.), px(0.)));
        }
        self.refresh_log(cx);
        cx.notify();
    }

    fn toggle_log_follow(&mut self, cx: &mut Context<Self>) {
        if matches!(self.page, Page::ArchivedLog(_)) {
            let log = self.displayed_log_mut();
            if log.tracking == Tracking::Paused {
                log.tracking = Tracking::Following;
                log.scroll_to_latest();
                self.reload_archived_log(cx);
            } else {
                log.pause_archived();
            }
            cx.notify();
            return;
        }
        match self.log.tracking {
            Tracking::Following | Tracking::Browsing => console::set_paused(&self.directory, true),
            Tracking::Paused => console::set_paused(&self.directory, false),
        }
        self.refresh_log(cx);
        if self.log.tracking == Tracking::Following {
            self.log.reveal_pending = false;
            self.log.scroll_to_latest();
        }
        cx.notify();
    }

    pub(super) fn log_panel(&mut self, window: &Window, cx: &Context<Self>) -> Div {
        let archived = matches!(self.page, Page::ArchivedLog(_));
        let width =
            (window.viewport_size().width - px(245.) - window.rem_size() * 2.5).max(px(32.));
        let output = self.displayed_log_mut().output(
            width,
            archived,
            None,
            window,
            cx,
            Self::displayed_log_mut,
        );
        let log = self.displayed_log();
        let ready = !log.text.is_empty();
        let searchable = ready && !log.search.read(cx).value().trim().is_empty();
        let find = |id, label, reverse| {
            downloads::download_control(
                button(id, label, searchable),
                id,
                searchable,
                cx,
                move |editor, window, cx| editor.find_log(reverse || window.modifiers().shift, cx),
            )
        };
        let status = log
            .hit
            .as_ref()
            .map(|hit| {
                (
                    format!("{} of {}", hit.index + 1, hit.total),
                    format!("Match {} of {}", hit.index + 1, hit.total),
                )
            })
            .or_else(|| {
                log.missed
                    .then(|| ("0 matches".into(), "No matching log lines.".into()))
            });
        let paused = log.tracking == Tracking::Paused;
        let can_pause = if archived {
            self.available && self.backend.is_some()
        } else {
            (ready && !log.saved_log) || paused
        };
        let reload_enabled =
            archived && self.available && self.backend.is_some() && !self.archived_log_busy();
        let section_label = self
            .archived_log_file()
            .map_or_else(|| translate("Console"), |file| file.name.clone().into());
        div()
            .px_5()
            .py_3()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(section_title(section_label))
            .child(
                shell::preferences_card()
                    .mb_3()
                    .child(shell::card_row(false).child(
                        shell::setting_row().child(translate("Pause")).child(
                            downloads::download_control(
                                shell::launcher_toggle(
                                    "console-follow",
                                    translate("Pause"),
                                    paused,
                                    can_pause,
                                ),
                                "console-follow",
                                can_pause,
                                cx,
                                |editor, _, cx| editor.toggle_log_follow(cx),
                            ),
                        ),
                    ))
                    .child(
                        shell::card_row(true).child(
                            shell::setting_row()
                                .child(translate("Share console output"))
                                .child(if archived {
                                    self.archived_log_upload_button(cx)
                                } else {
                                    downloads::download_control(
                                        button(
                                            "console-upload",
                                            "Upload Log",
                                            self.can_upload_console(),
                                        ),
                                        "console-upload",
                                        self.can_upload_console(),
                                        cx,
                                        |editor, _, cx| editor.prepare_console_upload(cx),
                                    )
                                }),
                        ),
                    ),
            )
            .when(
                archived && self.archived_log_file().is_some_and(|file| file.truncated),
                |panel| panel.child(super::navigation::muted(translate("Partial log"))),
            )
            .when(
                log.tracking == Tracking::Browsing && !log.saved_log,
                |panel| {
                    panel.child(div().flex().child(downloads::download_control(
                        button("console-resume-following", "Follow", true),
                        "console-resume-following",
                        true,
                        cx,
                        |editor, _, cx| {
                            let log = editor.displayed_log_mut();
                            log.tracking = Tracking::Following;
                            log.reveal_pending = false;
                            log.scroll_to_latest();
                            cx.notify();
                        },
                    )))
                },
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        crate::workspace::preferences::shell::search_field(log.search.clone())
                            .flex_1()
                            .min_w(px(125.))
                            .when_some(status, |field, (count, status)| {
                                field.child(
                                    div()
                                        .id("console-search-status")
                                        .accessibility_id("console-search-status")
                                        .role(Role::Status)
                                        .aria_label(status)
                                        .flex_none()
                                        .rounded_full()
                                        .px_2()
                                        .text_size(px(11.))
                                        .bg(color("controls.button"))
                                        .child(count),
                                )
                            })
                            .on_key_down(cx.listener(
                                |editor, event: &KeyDownEvent, window, cx| {
                                    if event.keystroke.key == "enter"
                                        && !editor.displayed_log().search.read(cx).is_composing()
                                    {
                                        editor.find_log(event.keystroke.modifiers.shift, cx);
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                },
                            )),
                    )
                    .child(find("console-previous", "Find Previous", true))
                    .child(find("console-next", "Find Next", false))
                    .when_else(
                        archived,
                        |tools| {
                            tools
                                .child(downloads::download_control(
                                    button("reload-log", "Reload", reload_enabled),
                                    "archived-log-reload",
                                    reload_enabled,
                                    cx,
                                    |editor, _, cx| editor.reload_archived_log(cx),
                                ))
                                .child(downloads::download_control(
                                    button("archived-log-bottom", "Bottom", ready),
                                    "archived-log-bottom",
                                    ready,
                                    cx,
                                    |editor, _, cx| {
                                        let log = editor.displayed_log_mut();
                                        log.reveal_pending = false;
                                        log.scroll_to_latest();
                                        cx.notify();
                                    },
                                ))
                        },
                        |tools| {
                            tools.child(downloads::download_control(
                                button("console-clear", "Clear", ready),
                                "console-clear",
                                ready,
                                cx,
                                |editor, window, cx| {
                                    editor.clear_log(cx);
                                    window.focus(&editor.focus, cx);
                                },
                            ))
                        },
                    )
                    .child(downloads::download_control(
                        super::super::account_window::hint_below(
                            button("console-copy", "", ready)
                                .aria_label(translate("Copy Log"))
                                .w(px(29.))
                                .px_0()
                                .child(crate::icons::inherited_glyph("copy").size(px(15.))),
                            translate("Copy Log"),
                        ),
                        "console-copy",
                        ready,
                        cx,
                        |editor, _, cx| editor.displayed_log().copy_log(cx),
                    )),
            )
            .when_else(
                archived,
                |panel| panel.children(self.archived_log_upload_controls()),
                |panel| panel.children(self.console_upload_status(cx)),
            )
            .child(output.when(!ready, |body| {
                let (id, message, loading) = if archived && self.archived_log_busy() {
                    ("archived-log-loading", "Loading log…", true)
                } else if archived {
                    ("archived-log-empty", "Empty log", false)
                } else if log.follows_saved_log() && self.details.loading {
                    ("console-empty", "Loading the latest game log…", true)
                } else {
                    ("console-empty", "No console output available.", false)
                };
                if loading {
                    body.child(crate::workspace::view::loading::centered_loading(
                        id,
                        crate::workspace::preferences::translate(message),
                        cx,
                    ))
                } else {
                    body.child(empty_log(
                        id,
                        if archived { "logs" } else { "console" },
                        message,
                    ))
                }
            }))
    }
}

impl LogView {
    pub(in crate::workspace) fn set_following(&mut self, following: bool) {
        self.tracking = if following {
            Tracking::Following
        } else {
            Tracking::Browsing
        };
        if following {
            self.scroll_to_latest();
        }
    }

    pub(in crate::workspace) fn output<T: 'static>(
        &mut self,
        width: Pixels,
        archived: bool,
        pane: Option<u64>,
        window: &Window,
        cx: &Context<T>,
        get: fn(&mut T) -> &mut Self,
    ) -> gpui::Stateful<Div> {
        let (font, points) = theme::console_font();
        let log = self;
        log.display = console::display();
        log.layout_rows(font.clone(), points, width, cx);
        if std::mem::take(&mut log.reveal_pending) {
            log.reveal_hit(window, font.clone(), points);
        }
        let ready = !log.text.is_empty();
        let rows = uniform_list(
            "console-lines",
            log.rows.len(),
            cx.processor(move |editor, indices: Range<usize>, _, _| {
                let log = get(editor);
                indices
                    .filter_map(|index| {
                        let row = log.rows.get(index)?;
                        let text = &log.text[row.range.clone()];
                        let (foreground, background) = if log.display.colors {
                            let level = log.levels.get(row.line).copied().unwrap_or_default();
                            let start =
                                log.text[..row.range.start].rfind('\n').map_or(0, |i| i + 1);
                            if archived {
                                theme::log_colors(&log.text[start..row.range.end])
                            } else {
                                theme::live_log_colors(&log.text[start..row.range.end], level)
                            }
                        } else {
                            (None, None)
                        };
                        let selection = log.selection();
                        let mut highlights = Vec::new();
                        let mut highlight = |range: Range<usize>| {
                            let start = range.start.max(row.range.start);
                            let end = range.end.min(row.range.end);
                            if start < end {
                                highlights.push((
                                    start - row.range.start..end - row.range.start,
                                    HighlightStyle {
                                        color: theme::override_color("controls.selectedLogText")
                                            .map(Into::into),
                                        background_color: Some(
                                            theme::override_color("controls.logSelection")
                                                .unwrap_or_else(|| color("window.selection"))
                                                .into(),
                                        ),
                                        ..Default::default()
                                    },
                                ));
                            }
                        };
                        if let Some(hit) = &log.hit {
                            highlight(hit.range.start..hit.range.end.min(selection.start));
                        }
                        highlight(selection.clone());
                        if let Some(hit) = &log.hit {
                            highlight(hit.range.start.max(selection.end)..hit.range.end);
                        }
                        Some(
                            div()
                                .h(px(points + 8.))
                                .whitespace_nowrap()
                                .pl(px(8.))
                                .pr(px(20.))
                                .when_some(foreground, |row, color| row.text_color(color))
                                .when_some(background, |row, color| row.bg(color))
                                .child(
                                    StyledText::new(text.to_owned()).with_highlights(highlights),
                                ),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .when(!log.display.wrap, |rows| {
            rows.with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .with_width_from_item(Some(log.widest.0))
        })
        .size_full()
        .track_scroll(&log.scroll)
        .text_size(px(points))
        .line_height(px(points + 8.))
        .font_family(font);
        div()
                    .id("console-output")
                    .flex_1()
                    .min_h_0()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .bg(color("controls.logBackground"))
                    .when(ready, |body| {
                        body.accessibility_id(pane.map_or_else(||"console-output".to_string(), |id|format!("launcher-console-output-{id}")))
                            .role(Role::Region)
                            .aria_label(if pane.is_some() {"Selectable console text"} else {"Console output"})
                            .aria_description(if cfg!(windows) {
                                "Use Shift and arrow keys to select, Ctrl+A to select all, and Ctrl+C to copy."
                            } else {
                                "Use Shift and arrow keys to select, Command+A to select all, and Command+C to copy."
                            })
                            .track_focus(&log.focus)
                            .tab_stop(true)
                            .cursor(CursorStyle::IBeam)
                            .on_mouse_down(MouseButton::Left, cx.listener(move |editor, event: &gpui::MouseDownEvent, window, cx| {
                                let log = get(editor);
                                let bounds = log.scroll.0.borrow().base_handle.bounds();
                                if bounds.contains(&event.position)
                                    && let Some(offset) = log.offset_at(event.position, window)
                                {
                                    window.focus(&log.focus, cx);
                                    log.selecting = true;
                                    log.select(offset, event.modifiers.shift);
                                    cx.notify();
                                }
                            }))
                            .on_mouse_move(cx.listener(move |editor, event: &gpui::MouseMoveEvent, window, cx| {
                                let log = get(editor);
                                if log.selecting
                                    && event.pressed_button == Some(MouseButton::Left)
                                    && let Some(offset) = log.offset_at(event.position, window)
                                {
                                    log.select(offset, true);
                                    cx.notify();
                                }
                            }))
                            .on_mouse_up(MouseButton::Left, cx.listener(move |editor, _, _, _| get(editor).selecting = false))
                            .on_mouse_up_out(MouseButton::Left, cx.listener(move |editor, _, _, _| get(editor).selecting = false))
                            .on_key_down(cx.listener(move |editor, event: &KeyDownEvent, window, cx| {
                                let log = get(editor);
                                if !log.focus.is_focused(window) {
                                    return;
                                }
                                if crate::workspace::input::shortcut(event.keystroke.modifiers) && event.keystroke.key == "c" {
                                    let selection = log.selection();
                                    if !selection.is_empty() {
                                        cx.write_to_clipboard(ClipboardItem::new_string(log.text[selection].to_owned()));
                                    }
                                } else if !log.keyboard_select(event, window) {
                                    return;
                                }
                                window.prevent_default();
                                cx.stop_propagation();
                                cx.notify();
                            }))
                    })
                    .when(
                        ready,
                        |body| {
                            let scroll = &log.scroll.0.borrow().base_handle;
                            let rows = with_scrollbar("instance-log-scrollbar", scroll, rows);
                            if log.display.wrap {
                                body.child(rows)
                            } else {
                                body.child(
                                    super::super::scrollbar::horizontal_viewport(scroll, rows)
                                        .flex_1()
                                        .min_h_0(),
                                )
                                .child(
                                    super::super::scrollbar::horizontal_track(
                                        "console-horizontal-scrollbar",
                                        scroll,
                                    ),
                                )
                            }
                        },
 )
    }
}

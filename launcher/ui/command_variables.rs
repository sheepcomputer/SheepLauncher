use std::ops::Range;

use gpui::{
    ClipboardItem, Context, CursorStyle, FocusHandle, HighlightStyle, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, Role, SharedString, StyledText,
    TextLayout, Window, div, prelude::*,
};

use super::{preferences::translate, theme::color};

pub(super) const TITLE: &str = "Command variables";
const VARIABLES: [(&str, &str, &str); 6] = [
    ("name", "$INST_NAME", "Instance name"),
    ("id", "$INST_ID", "Instance ID (its folder name)"),
    ("dir", "$INST_DIR", "Absolute path to the instance folder"),
    (
        "mc-dir",
        "$INST_MC_DIR",
        "Absolute path to the Minecraft game folder",
    ),
    ("java", "$INST_JAVA", "Java executable used for launch"),
    (
        "java-args",
        "$INST_JAVA_ARGS",
        "Space-separated Java arguments. Arguments that contain spaces may split incorrectly.",
    ),
];

pub(super) fn matches(predicate: impl Fn(&str) -> bool) -> bool {
    VARIABLES
        .iter()
        .any(|&(_, variable, description)| predicate(variable) || predicate(description))
}

pub(super) fn labels(scope: &'static str) -> impl Iterator<Item = (SharedString, SharedString)> {
    VARIABLES
        .into_iter()
        .map(move |(suffix, variable, description)| {
            (
                format!("{scope}-command-var-{suffix}").into(),
                format!("{variable} — {}", translate(description)).into(),
            )
        })
}

pub(super) struct CommandVariables {
    focus: FocusHandle,
    text: String,
    rows: Vec<(usize, TextLayout)>,
    anchor: usize,
    cursor: usize,
    dragging: bool,
}

impl CommandVariables {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            text: String::new(),
            rows: Vec::new(),
            anchor: 0,
            cursor: 0,
            dragging: false,
        }
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn offset(&self, position: Point<Pixels>) -> usize {
        for (start, layout) in &self.rows {
            if position.y <= layout.bounds().bottom() {
                return start
                    + layout
                        .index_for_position(position)
                        .unwrap_or_else(|offset| offset);
            }
        }
        self.text.len()
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let offset = self.offset(event.position);
        self.dragging = event.click_count == 1;
        if self.dragging {
            if !event.modifiers.shift {
                self.anchor = offset;
            }
            self.cursor = offset;
        } else {
            let range = clicked_range(&self.text, offset, event.click_count);
            self.anchor = range.start;
            self.cursor = range.end;
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.selection();
        match (
            crate::workspace::input::shortcut(event.keystroke.modifiers),
            event.keystroke.key.as_str(),
        ) {
            (true, "a") => {
                self.anchor = 0;
                self.cursor = self.text.len();
            }
            (true, "c") if !selection.is_empty() => {
                cx.write_to_clipboard(ClipboardItem::new_string(self.text[selection].to_owned()));
            }
            (false, "escape") if !selection.is_empty() => self.anchor = self.cursor,
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

fn clicked_range(text: &str, offset: usize, clicks: usize) -> Range<usize> {
    let boundary = |c: char| {
        if clicks >= 3 {
            c == '\n'
        } else {
            !(c.is_alphanumeric() || c == '_' || c == '$')
        }
    };
    let start = text[..offset].trim_end_matches(|c| !boundary(c)).len();
    let end = text.len() - text[offset..].trim_start_matches(|c| !boundary(c)).len();
    start..end
}

impl Render for CommandVariables {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let labels: Vec<_> = labels("launcher").collect();
        let text = labels
            .iter()
            .map(|(_, label)| label.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if self.text != text || !self.focus.contains_focused(window, cx) {
            self.text = text;
            self.anchor = 0;
            self.cursor = 0;
            self.dragging = false;
        }
        let selection = self.selection();
        let title = translate(TITLE);
        self.rows.clear();
        let mut start = 0;
        let rows = labels.into_iter().map(|(id, label)| {
            let end = start + label.len();
            let range = selection.start.max(start)..selection.end.min(end);
            let mut text = StyledText::new(label.clone());
            if !range.is_empty() {
                text = text.with_highlights([(
                    range.start - start..range.end - start,
                    HighlightStyle {
                        background_color: Some(color("controls.textSelection").into()),
                        ..Default::default()
                    },
                )]);
            }
            self.rows.push((start, text.layout().clone()));
            start = end + 1;
            div()
                .id(id.clone())
                .accessibility_id(id)
                .role(Role::Label)
                .aria_label(label)
                .min_w_0()
                .w_full()
                .child(text)
        });
        let lines = div()
            .flex()
            .flex_col()
            .gap_1()
            .text_color(color("window.mutedText"))
            .cursor(CursorStyle::IBeam)
            .children(rows)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.dragging && event.pressed_button == Some(MouseButton::Left) {
                    this.cursor = this.offset(event.position);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            );
        div()
            .id("launcher-command-variables")
            .accessibility_id("launcher-command-variables")
            .role(Role::Group)
            .aria_label(title.clone())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .flex()
            .flex_col()
            .gap_1()
            .child(title)
            .child(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_includes_the_dollar_sign_and_underscores() {
        for (_, token, _) in VARIABLES {
            let line = format!("{token} — Instance");
            for offset in 0..=token.len() {
                assert_eq!(&line[clicked_range(&line, offset, 2)], token);
            }
        }
    }

    #[test]
    fn selection_respects_localized_words_and_line_breaks() {
        let text = "$INST_ID — Identifiant\n$INST_DIR — Répertoire du jeu\n$INST_JAVA — Java";
        let offset = text.find("pertoire").unwrap();
        assert_eq!(&text[clicked_range(text, offset, 2)], "Répertoire");
        assert_eq!(
            &text[clicked_range(text, offset, 3)],
            "$INST_DIR — Répertoire du jeu"
        );
    }
}

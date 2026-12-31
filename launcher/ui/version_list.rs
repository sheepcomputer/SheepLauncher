use std::ops::Range;

use gpui::{
    AccessibleAction, App, Context, Div, KeyDownEvent, Pixels, Role, SharedString, Stateful,
    Toggled, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};

use crate::backend::Release;

use super::{preferences::translate, scrollbar, table, theme::color};

pub(super) fn catalog_columns(
    version: Div,
    released: SharedString,
    kind: SharedString,
) -> [Div; 3] {
    [
        version.flex_1().min_w_0(),
        div()
            .w(px(106.))
            .flex_none()
            .child(div().truncate().child(released)),
        div()
            .w(px(92.))
            .flex_none()
            .child(div().truncate().child(kind)),
    ]
}

pub(super) fn catalog_header() -> Div {
    table::header(catalog_columns(
        div().pl(px(17.)).truncate().child(translate("Version")),
        translate("Released"),
        translate("Type"),
    ))
}

fn row_height(cx: &App) -> Pixels {
    table::row_size(cx, 31., 26.)
}

pub(super) fn table(
    count: usize,
    height: Pixels,
    scroll: Option<&UniformListScrollHandle>,
    cx: &App,
    rows: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<Stateful<Div>> + 'static,
) -> Div {
    table_with_ids(
        "minecraft-version-rows",
        "minecraft-version-scrollbar",
        count,
        height,
        scroll,
        cx,
        rows,
    )
}

pub(super) fn table_with_ids(
    rows_id: &'static str,
    scrollbar_id: &'static str,
    count: usize,
    height: Pixels,
    scroll: Option<&UniformListScrollHandle>,
    cx: &App,
    rows: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<Stateful<Div>> + 'static,
) -> Div {
    let height = height.min(row_height(cx) * count as f32);
    let list = uniform_list(rows_id, count, move |range, window, cx| {
        let start = range.start;
        rows(range, window, cx)
            .into_iter()
            .enumerate()
            .map(|(offset, row)| {
                let index = start + offset;
                table::entry(("version-row", index), index > 0, row).h(row_height(cx))
            })
            .collect()
    })
    .w_full()
    .h(height);
    let list = match scroll {
        Some(scroll) => table::scroll_rows(
            scrollbar_id,
            &scroll.0.borrow().base_handle,
            list.track_scroll(scroll),
        )
        .flex_none()
        .into_any_element(),
        None => list.into_any_element(),
    };
    div()
        .w_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(div().pr(px(scrollbar::TRACK_WIDTH)).child(catalog_header()))
        .child(list)
}

pub(super) fn row<T: 'static>(
    release: &Release,
    selected: bool,
    enabled: bool,
    cx: &Context<T>,
    choose: impl Fn(&mut T, &mut Window, &mut Context<T>, &str) + Clone + 'static,
) -> Stateful<Div> {
    let id = format!("minecraft-version/{}", release.version).into();
    let row = table_row(id, release, selected, enabled, cx);
    if !enabled {
        return row;
    }
    let version = release.version.clone();
    let click = choose.clone();
    let click_version = version.clone();
    let owner = cx.entity().downgrade();
    row.focusable()
        .tab_stop(true)
        .cursor_pointer()
        .focus_visible(|row| row.border_color(color("window.accent")))
        .on_click(cx.listener(move |this, _, window, cx| click(this, window, cx, &click_version)))
        .on_key_down(|event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                cx.stop_propagation();
            }
        })
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            let _ = owner.update(cx, |this, cx| choose(this, window, cx, &version));
        })
}

pub(super) fn table_row(
    id: SharedString,
    release: &Release,
    selected: bool,
    enabled: bool,
    cx: &App,
) -> Stateful<Div> {
    let label = release.version.clone();
    let date = release
        .release_time
        .split('T')
        .next()
        .unwrap_or_default()
        .to_owned();
    let kind = match release.kind.as_str() {
        "release" => translate("Release"),
        "snapshot" => translate("Snapshot"),
        "old_beta" => translate("Old Beta"),
        "old_alpha" => translate("Old Alpha"),
        "experiment" => translate("Experiment"),
        "" => "—".into(),
        kind => kind.to_owned().into(),
    };
    let aria_label = if release.recommended {
        format!("{label}, {}, {date}, {kind}", translate("Recommended"))
    } else {
        format!("{label}, {date}, {kind}")
    };
    table::row(
        cx,
        catalog_columns(
            version_column(label, release.recommended),
            date.into(),
            kind,
        ),
    )
    .min_h_0()
    .h_full()
    .rounded(px(5.))
    .id(id.clone())
    .accessibility_id(id)
    .role(Role::RadioButton)
    .aria_label(aria_label)
    .aria_toggled(if selected {
        Toggled::True
    } else {
        Toggled::False
    })
    .border_1()
    .border_color(gpui::transparent_black())
    .when(selected, |row| row.text_color(color("window.accentText")))
    .when(enabled, |row| row.cursor_pointer())
}

pub(super) fn version_column(label: impl Into<SharedString>, recommended: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(div().size(px(13.)).flex_none().when(recommended, |star| {
            star.child(crate::icons::glyph("star", color("window.warning").into()).size_full())
        }))
        .child(div().flex_1().min_w_0().truncate().child(label.into()))
}

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use gpui::{Bounds, Context, FocusHandle, Pixels, Window};

use crate::{
    client::Instance,
    workspace::{Workspace, environments::Environment},
};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum CardId {
    Instance(String),
    Environment(String),
}

#[derive(Clone)]
pub(super) struct CardGeometry {
    pub id: CardId,
    pub bounds: Bounds<Pixels>,
}

pub(super) type CardRows = Rc<RefCell<Vec<Vec<CardGeometry>>>>;

#[derive(Default)]
pub(in crate::workspace) struct LibraryKeyboard {
    focus: HashMap<CardId, FocusHandle>,
    pub(super) selected_environment: Option<String>,
    pub(super) reveal_environment: Option<Rc<std::cell::Cell<bool>>>,
    pub(super) preferred_column: Option<(CardId, usize)>,
}

impl LibraryKeyboard {
    pub(super) fn retain_cards(&mut self, instances: &[Instance], environments: &[Environment]) {
        let ids: HashSet<_> = instances
            .iter()
            .map(|instance| CardId::Instance(instance.id.clone()))
            .chain(
                environments
                    .iter()
                    .map(|env| CardId::Environment(env.id.clone())),
            )
            .collect();
        self.focus.retain(|id, _| ids.contains(id));
        if self
            .selected_environment
            .as_ref()
            .is_some_and(|id| !environments.iter().any(|env| env.id == *id))
        {
            self.selected_environment = None;
            self.reveal_environment = None;
        }
    }
}

pub(super) fn reveal_card(scroll: &gpui::ScrollHandle, bounds: Bounds<Pixels>) {
    let viewport = scroll.bounds();
    let mut offset = scroll.offset();
    if bounds.top() < viewport.top() {
        offset.y += viewport.top() - bounds.top();
    } else if bounds.bottom() > viewport.bottom() {
        offset.y -= bounds.bottom() - viewport.bottom();
    } else {
        return;
    }
    scroll.set_offset(offset);
}

impl Workspace {
    pub(super) fn library_card_focus(
        &self,
        pane: u64,
        id: &CardId,
        cx: &Context<Self>,
    ) -> FocusHandle {
        self.library_keyboard
            .borrow_mut()
            .entry(pane)
            .or_default()
            .focus
            .entry(id.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    pub(super) fn move_library_selection(
        &mut self,
        pane: u64,
        current: &CardId,
        direction: &str,
        layout: &CardRows,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let layout = layout.borrow();
        let mut rows: Vec<_> = layout.iter().collect();
        rows.sort_by(|left, right| {
            left[0]
                .bounds
                .origin
                .y
                .partial_cmp(&right[0].bounds.origin.y)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let Some((row, column)) = rows.iter().enumerate().find_map(|(row, cards)| {
            cards
                .iter()
                .position(|card| &card.id == current)
                .map(|column| (row, column))
        }) else {
            return;
        };
        let preferred = self
            .library_keyboard
            .borrow()
            .get(&pane)
            .and_then(|state| state.preferred_column.as_ref())
            .filter(|(id, _)| id == current)
            .map_or(column, |(_, column)| *column);
        let last = rows[row].len() - 1;
        let (next_row, next_column, vertical) = match direction {
            "left" if column > 0 => (row, column - 1, false),
            "left" if row > 0 => (row - 1, rows[row - 1].len() - 1, false),
            "right" if column < last => (row, column + 1, false),
            "right" if row + 1 < rows.len() => (row + 1, 0, false),
            "up" if row > 0 => (row - 1, preferred.min(rows[row - 1].len() - 1), true),
            "down" if row + 1 < rows.len() => {
                (row + 1, preferred.min(rows[row + 1].len() - 1), true)
            }
            "home" => (row, 0, false),
            "end" => (row, last, false),
            _ => return,
        };
        let card = &rows[next_row][next_column];
        if let CardId::Instance(id) = &card.id
            && !self.select_library_instance(pane, id, cx)
        {
            return;
        }
        if let CardId::Environment(id) = &card.id {
            self.select_environment_card(pane, id, window, cx);
        }
        if let Some(scroll) = self.library_scrolls.borrow().get(&pane) {
            reveal_card(scroll, card.bounds);
        }
        if let Some(state) = self.library_keyboard.get_mut().get_mut(&pane) {
            state.preferred_column = vertical.then(|| (card.id.clone(), preferred));
            if let Some(focus) = state.focus.get(&card.id) {
                window.focus(focus, cx);
            }
        }
    }
}

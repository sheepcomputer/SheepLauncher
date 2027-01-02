pub(super) mod restoration;

use super::environments::Layout;
use std::cell::RefCell;
use std::path::PathBuf;

const GUTTER_WIDTH: f32 = super::view::TOOLBAR_EDGE;
pub(super) const MIN_PANE_EXTENT: f32 = 96.0;
const KEYBOARD_RESIZE_STEP: f32 = 0.05;
const SNAP_ENTER_DISTANCE: f32 = 8.0;
const SNAP_EXIT_DISTANCE: f32 = 14.0;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) enum Tab {
    Library(u64),
    Game(PathBuf),
    Console(PathBuf),
}

struct FloatingPane {
    tab: Tab,
    rect: PaneRect,
}

fn floating_index(floating: &[FloatingPane], tab: &Tab) -> Option<usize> {
    floating.iter().position(|pane| &pane.tab == tab)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Up | Self::Down => Axis::Vertical,
        }
    }

    fn forward(self) -> bool {
        matches!(self, Self::Right | Self::Down)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PaneRect {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

impl PaneRect {
    const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };

    fn span(self, axis: Axis) -> (f32, f32) {
        match axis {
            Axis::Horizontal => (self.x, self.width),
            Axis::Vertical => (self.y, self.height),
        }
    }

    fn with_span(self, axis: Axis, start: f32, extent: f32) -> Self {
        match axis {
            Axis::Horizontal => Self {
                x: start,
                width: extent,
                ..self
            },
            Axis::Vertical => Self {
                y: start,
                height: extent,
                ..self
            },
        }
    }

    fn crossing_span(self, axis: Axis) -> (f32, f32) {
        match axis {
            Axis::Horizontal => self.span(Axis::Vertical),
            Axis::Vertical => self.span(Axis::Horizontal),
        }
    }

    fn overlaps_across(self, other: Self, axis: Axis) -> bool {
        let (start, extent) = self.crossing_span(axis);
        let (other_start, other_extent) = other.crossing_span(axis);
        start.max(other_start) < (start + extent).min(other_start + other_extent)
    }

    pub(super) fn adjacent_dividers(
        self,
        axis: Axis,
        dividers: &[Divider],
    ) -> [Option<Divider>; 2] {
        let (start, extent) = self.span(axis);
        let edges = dividers
            .iter()
            .copied()
            .filter(|divider| divider.axis == axis && self.overlaps_across(divider.rect, axis));
        let mut backward = None;
        let mut forward = None;
        for divider in edges {
            let (divider_start, gutter) = divider.rect.span(axis);
            if (divider_start + gutter - start).abs() <= f32::EPSILON {
                backward = Some(divider);
            }
            if (start + extent - divider_start).abs() <= f32::EPSILON {
                forward = Some(divider);
            }
        }
        [backward, forward]
    }
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) struct Divider {
    pub(super) id: u64,
    pub(super) axis: Axis,
    pub(super) rect: PaneRect,
    pub(super) parent: PaneRect,
    pub(super) ratio: f32,
    resize_bounds: Option<(f32, f32)>,
}

impl Divider {
    pub(super) const SNAP_RATIO: f32 = 0.5;

    pub(super) fn limits(self) -> Option<(f32, f32)> {
        self.resize_bounds().filter(|(min, max)| min < max)
    }

    pub(super) fn apply_ratio(self, tabs: &mut Tabs, ratio: f32) -> bool {
        let Some((min, max)) = self.limits() else {
            return false;
        };
        ratio.is_finite() && tabs.resize(self.id, ratio.clamp(min, max))
    }

    pub(super) fn ratio_at(self, x: f32, y: f32) -> f32 {
        let pointer = match self.axis {
            Axis::Horizontal => x,
            Axis::Vertical => y,
        };
        let (start, _) = self.parent.span(self.axis);
        let (_, gutter) = self.rect.span(self.axis);
        let usable_extent = self.usable_extent();
        if usable_extent > 0.0 {
            (pointer - start - gutter / 2.0) / usable_extent
        } else {
            self.ratio
        }
    }

    pub(super) fn snap_ratio(
        self,
        raw_ratio: f32,
        [width, height]: [f32; 2],
        was_snapped: bool,
    ) -> bool {
        let Some((min_ratio, max_ratio)) = self.resize_bounds else {
            return false;
        };
        let viewport_extent = match self.axis {
            Axis::Horizontal => width,
            Axis::Vertical => height,
        };
        let usable_pixels = self.usable_extent() * viewport_extent;
        let snap_distance = if was_snapped {
            SNAP_EXIT_DISTANCE
        } else {
            SNAP_ENTER_DISTANCE
        };
        (min_ratio..=max_ratio).contains(&Self::SNAP_RATIO)
            && usable_pixels.is_finite()
            && usable_pixels > 0.0
            && (raw_ratio - Self::SNAP_RATIO).abs() * usable_pixels <= snap_distance
    }

    pub(super) fn resize_bounds(self) -> Option<(f32, f32)> {
        self.resize_bounds
    }

    fn usable_extent(self) -> f32 {
        let (_, extent) = self.parent.span(self.axis);
        let (_, gutter) = self.rect.span(self.axis);
        extent - gutter
    }
}

#[derive(Default)]
pub(super) struct PaneLayout<'a> {
    pub(super) panes: Vec<(&'a Tab, PaneRect)>,
    pub(super) dividers: Vec<Divider>,
}

impl<'a> PaneLayout<'a> {
    pub(super) fn rect(&self, selected: &Tab) -> Option<PaneRect> {
        self.panes
            .iter()
            .find_map(|(tab, rect)| (*tab == selected).then_some(*rect))
    }

    fn neighbor(
        &self,
        selected: &Tab,
        direction: Direction,
        wrap: bool,
        floating: &[FloatingPane],
    ) -> Option<&'a Tab> {
        let current = self.rect(selected)?;
        let axis = direction.axis();
        let (start, extent) = current.span(axis);
        let selected_floats = floating_index(floating, selected).is_some();
        let (crossing_start, crossing_extent) = current.crossing_span(axis);
        let crossing_center = crossing_start + crossing_extent / 2.0;
        self.panes
            .iter()
            .filter_map(|(tab, candidate)| {
                if *tab == selected {
                    return None;
                }
                let candidate_floats = floating_index(floating, tab).is_some();
                let (other_start, other_extent) = candidate.span(axis);
                let after = other_start - (start + extent);
                let before = start - (other_start + other_extent);
                let (distance, opposite_distance, edge_distance) = if direction.forward() {
                    (after, before, other_start)
                } else {
                    (before, after, 1.0 - (other_start + other_extent))
                };
                let (wrapped, distance) = if distance >= -f32::EPSILON {
                    (false, distance)
                } else if (selected_floats || candidate_floats) && opposite_distance < -f32::EPSILON
                {
                    let delta = other_start + other_extent / 2.0 - (start + extent / 2.0);
                    let delta = if direction.forward() { delta } else { -delta };
                    if delta > f32::EPSILON {
                        (false, delta)
                    } else if wrap && delta < -f32::EPSILON {
                        (true, edge_distance)
                    } else {
                        return None;
                    }
                } else if wrap && opposite_distance >= -f32::EPSILON {
                    (true, edge_distance)
                } else {
                    return None;
                };
                let overlaps = current.overlaps_across(*candidate, axis);
                let (other_crossing_start, other_crossing_extent) = candidate.crossing_span(axis);
                let offset =
                    (other_crossing_start + other_crossing_extent / 2.0 - crossing_center).abs();
                Some((*tab, wrapped, overlaps, distance, offset))
            })
            .min_by(
                |(_, wrapped, overlaps, gap, offset),
                 (_, other_wrapped, other_overlaps, other_gap, other_offset)| {
                    wrapped
                        .cmp(other_wrapped)
                        .then(other_overlaps.cmp(overlaps))
                        .then(gap.total_cmp(other_gap))
                        .then(offset.total_cmp(other_offset))
                },
            )
            .map(|(tab, ..)| tab)
    }
}

enum Pane {
    Leaf(Tab),
    Split {
        id: u64,
        axis: Axis,
        ratio: f32,
        first: Box<Pane>,
        second: Box<Pane>,
    },
}

impl Pane {
    fn leaves<'a>(&'a self, leaves: &mut Vec<&'a Tab>) {
        self.visit_leaves(&mut |tab| leaves.push(tab));
    }

    fn visit_leaves<'a>(&'a self, visit: &mut impl FnMut(&'a Tab)) {
        match self {
            Self::Leaf(tab) => visit(tab),
            Self::Split { first, second, .. } => {
                first.visit_leaves(visit);
                second.visit_leaves(visit);
            }
        }
    }

    fn first_library(&self) -> Option<&Tab> {
        match self {
            Self::Leaf(tab @ Tab::Library(_)) => Some(tab),
            Self::Leaf(_) => None,
            Self::Split { first, second, .. } => {
                first.first_library().or_else(|| second.first_library())
            }
        }
    }

    fn find(&self, tab: &Tab) -> bool {
        match self {
            Self::Leaf(candidate) => candidate == tab,
            Self::Split { first, second, .. } => first.find(tab) || second.find(tab),
        }
    }

    fn leaf_mut(&mut self, tab: &Tab) -> Option<&mut Self> {
        match self {
            Self::Leaf(candidate) if candidate == tab => Some(self),
            Self::Leaf(_) => None,
            Self::Split { first, second, .. } => {
                first.leaf_mut(tab).or_else(|| second.leaf_mut(tab))
            }
        }
    }

    fn already_beside(&self, source: &Tab, target: &Tab, direction: Direction) -> bool {
        let Self::Split {
            axis,
            first,
            second,
            ..
        } = self
        else {
            return false;
        };
        let (target_side, source_side) = if direction.forward() {
            (first, second)
        } else {
            (second, first)
        };
        (*axis == direction.axis()
            && matches!(source_side.as_ref(), Self::Leaf(tab) if tab == source)
            && matches!(target_side.as_ref(), Self::Leaf(tab) if tab == target))
            || first.already_beside(source, target, direction)
            || second.already_beside(source, target, direction)
    }

    fn edge_leaf(&self, first_edge: bool) -> &Tab {
        match self {
            Self::Leaf(tab) => tab,
            Self::Split { first, second, .. } => {
                if first_edge { first } else { second }.edge_leaf(first_edge)
            }
        }
    }

    fn remove(&mut self, tab: &Tab) -> Option<Tab> {
        let Self::Split { first, second, .. } = self else {
            return None;
        };
        let (sibling, use_first_edge) = if matches!(&**first, Self::Leaf(leaf) if leaf == tab) {
            (second, true)
        } else if matches!(&**second, Self::Leaf(leaf) if leaf == tab) {
            (first, false)
        } else {
            return first.remove(tab).or_else(|| second.remove(tab));
        };
        let neighbor = sibling.edge_leaf(use_first_edge).clone();
        *self = std::mem::replace(sibling.as_mut(), Self::Leaf(tab.clone()));
        Some(neighbor)
    }

    fn layout<'a>(
        &'a self,
        rect: PaneRect,
        width: f32,
        height: f32,
        gutter_width: f32,
        floating: &[FloatingPane],
        layout: &mut PaneLayout<'a>,
    ) {
        match self {
            Self::Leaf(tab) => {
                if floating_index(floating, tab).is_none() {
                    layout.panes.push((tab, rect));
                }
            }
            Self::Split {
                id,
                axis,
                ratio,
                first,
                second,
            } => {
                let first_min = first.min_extent(*axis, gutter_width, floating);
                let second_min = second.min_extent(*axis, gutter_width, floating);
                if first_min == 0.0 {
                    if second_min > 0.0 {
                        second.layout(rect, width, height, gutter_width, floating, layout);
                    }
                    return;
                }
                if second_min == 0.0 {
                    first.layout(rect, width, height, gutter_width, floating, layout);
                    return;
                }
                let (start, extent) = rect.span(*axis);
                let viewport_extent = match axis {
                    Axis::Horizontal => width,
                    Axis::Vertical => height,
                };
                let gutter = (gutter_width / viewport_extent).min(extent / 4.0);
                let usable_extent = extent - gutter;
                let first_min = first_min / viewport_extent;
                let second_min = second_min / viewport_extent;
                let resize_bounds = if usable_extent >= first_min + second_min {
                    let max_ratio = 1.0 - second_min / usable_extent;
                    Some(((first_min / usable_extent).min(max_ratio), max_ratio))
                } else {
                    None
                };
                let ratio = resize_bounds.map_or_else(
                    || first_min / (first_min + second_min),
                    |(min, max)| ratio.clamp(min, max),
                );
                let edge = start + usable_extent * ratio;
                let divider_start = if resize_bounds.is_some() {
                    (edge * viewport_extent).round() / viewport_extent
                } else {
                    edge
                };
                let first_extent = divider_start - start;
                layout.dividers.push(Divider {
                    id: *id,
                    axis: *axis,
                    rect: rect.with_span(*axis, divider_start, gutter),
                    parent: rect,
                    ratio,
                    resize_bounds,
                });
                first.layout(
                    rect.with_span(*axis, start, first_extent),
                    width,
                    height,
                    gutter_width,
                    floating,
                    layout,
                );
                second.layout(
                    rect.with_span(*axis, divider_start + gutter, usable_extent - first_extent),
                    width,
                    height,
                    gutter_width,
                    floating,
                    layout,
                );
            }
        }
    }

    fn min_extent(&self, axis: Axis, gutter_width: f32, floating: &[FloatingPane]) -> f32 {
        match self {
            Self::Leaf(tab) => {
                if floating_index(floating, tab).is_some() {
                    0.0
                } else {
                    MIN_PANE_EXTENT
                }
            }
            Self::Split {
                axis: split_axis,
                first,
                second,
                ..
            } => {
                let first = first.min_extent(axis, gutter_width, floating);
                let second = second.min_extent(axis, gutter_width, floating);
                if axis == *split_axis && first > 0.0 && second > 0.0 {
                    first + gutter_width + second
                } else {
                    first.max(second)
                }
            }
        }
    }

    fn resize(&mut self, divider: u64, new_ratio: f32, floating: &[FloatingPane]) -> bool {
        match self {
            Self::Split {
                id,
                axis,
                ratio,
                first,
                second,
            } if *id == divider => {
                if !floating.is_empty()
                    && (first.min_extent(*axis, 0.0, floating) == 0.0
                        || second.min_extent(*axis, 0.0, floating) == 0.0)
                {
                    return false;
                }
                let changed = *ratio != new_ratio;
                *ratio = new_ratio;
                changed
            }
            Self::Split { first, second, .. } => {
                first.resize(divider, new_ratio, floating)
                    || second.resize(divider, new_ratio, floating)
            }
            Self::Leaf(_) => false,
        }
    }

    fn swap(&mut self, one: &Tab, other: &Tab) {
        match self {
            Self::Leaf(tab) if tab == one => *tab = other.clone(),
            Self::Leaf(tab) if tab == other => *tab = one.clone(),
            Self::Split { first, second, .. } => {
                first.swap(one, other);
                second.swap(one, other);
            }
            Self::Leaf(_) => {}
        }
    }

    fn balance(&mut self, floating: &[FloatingPane]) -> bool {
        let Self::Split {
            axis,
            ratio,
            first,
            second,
            ..
        } = self
        else {
            return false;
        };
        let first_weight = first.balance_weight(*axis, floating);
        let second_weight = second.balance_weight(*axis, floating);
        let changed = if first_weight > 0.0 && second_weight > 0.0 {
            let balanced = first_weight / (first_weight + second_weight);
            let changed = *ratio != balanced;
            *ratio = balanced;
            changed
        } else {
            false
        };
        changed | first.balance(floating) | second.balance(floating)
    }

    fn balance_weight(&self, axis: Axis, floating: &[FloatingPane]) -> f32 {
        match self {
            Self::Split {
                axis: split_axis,
                first,
                second,
                ..
            } => {
                if floating.is_empty() && *split_axis != axis {
                    return 1.0;
                }
                let first = first.balance_weight(axis, floating);
                let second = second.balance_weight(axis, floating);
                if *split_axis == axis || first == 0.0 || second == 0.0 {
                    first + second
                } else {
                    1.0
                }
            }
            Self::Leaf(tab) => {
                if floating_index(floating, tab).is_some() {
                    0.0
                } else {
                    1.0
                }
            }
        }
    }
}

#[derive(Default)]
struct LayoutCache {
    dimensions: Option<[f32; 3]>,
    geometry: Option<CachedGeometry>,
}

struct CachedGeometry {
    rects: Vec<PaneRect>,
    dividers: Vec<Divider>,
}

struct Entry {
    id: u64,
    title: Option<String>,
    root: Pane,
    floating: Vec<FloatingPane>,
    focused: Tab,
    zoomed: bool,
    layout_cache: RefCell<LayoutCache>,
}

impl Entry {
    fn focus(&mut self, tab: Tab) {
        if self.focused != tab {
            self.zoomed = false;
        }
        if let Some(index) = floating_index(&self.floating, &tab)
            && index + 1 != self.floating.len()
        {
            self.floating[index..].rotate_left(1);
        }
        self.focused = tab;
    }

    fn has_split(&self) -> bool {
        matches!(self.root, Pane::Split { .. })
    }

    fn replace(&mut self, tab: &Tab, replacement: Tab) {
        if let Some(leaf) = self.root.leaf_mut(tab) {
            *leaf = Pane::Leaf(replacement.clone());
            if let Some(index) = floating_index(&self.floating, tab) {
                self.floating[index].tab = replacement.clone();
            }
            if &self.focused == tab {
                self.focused = replacement;
            }
        }
    }

    fn split_at(&mut self, target: &Tab, pane: Tab, direction: Direction, divider: u64) {
        let leaf = self
            .root
            .leaf_mut(target)
            .expect("the target pane is in its tab");
        let target = Box::new(Pane::Leaf(target.clone()));
        let added = Box::new(Pane::Leaf(pane.clone()));
        let (first, second) = if direction.forward() {
            (target, added)
        } else {
            (added, target)
        };
        *leaf = Pane::Split {
            id: divider,
            axis: direction.axis(),
            ratio: 0.5,
            first,
            second,
        };
        *self.layout_cache.get_mut() = LayoutCache::default();
        self.zoomed = false;
        self.focus(pane);
    }

    fn layout(&self, width: f32, height: f32, gutter_width: f32) -> PaneLayout<'_> {
        let mut layout = self.tiled_layout(width, height, gutter_width);
        layout
            .panes
            .extend(self.floating.iter().map(|pane| (&pane.tab, pane.rect)));
        layout
    }

    fn tiled_layout(&self, width: f32, height: f32, gutter_width: f32) -> PaneLayout<'_> {
        if let Pane::Leaf(tab) = &self.root {
            if !self.floating.is_empty() {
                return PaneLayout::default();
            }
            return PaneLayout {
                panes: vec![(tab, PaneRect::FULL)],
                dividers: Vec::new(),
            };
        }

        let dimensions = [width.max(1.0), height.max(1.0), gutter_width];
        let mut cache = self.layout_cache.borrow_mut();
        let repeated = cache.dimensions == Some(dimensions);
        if repeated && let Some(cached) = &cache.geometry {
            let mut panes = Vec::with_capacity(cached.rects.len());
            let mut rects = cached.rects.iter().copied();
            self.root.visit_leaves(&mut |tab| {
                if floating_index(&self.floating, tab).is_none() {
                    panes.push((
                        tab,
                        rects.next().expect("one cached rectangle per tiled pane"),
                    ));
                }
            });
            return PaneLayout {
                panes,
                dividers: cached.dividers.clone(),
            };
        }

        let [width, height, gutter_width] = dimensions;
        let mut layout = PaneLayout::default();
        self.root.layout(
            PaneRect::FULL,
            width,
            height,
            gutter_width,
            &self.floating,
            &mut layout,
        );
        cache.geometry = repeated.then(|| CachedGeometry {
            rects: layout.panes.iter().map(|(_, rect)| *rect).collect(),
            dividers: layout.dividers.clone(),
        });
        cache.dimensions = Some(dimensions);
        layout
    }

    fn visible_layout(&self, width: f32, height: f32, gutter_width: f32) -> PaneLayout<'_> {
        if self.zoomed {
            PaneLayout {
                panes: vec![(&self.focused, PaneRect::FULL)],
                dividers: Vec::new(),
            }
        } else {
            self.layout(width, height, gutter_width)
        }
    }
}

pub(super) struct Tabs {
    entries: Vec<Entry>,
    selected: usize,
    next_library: u64,
    next_entry: u64,
    next_divider: u64,
    gutter_width: f32,
    history: Vec<Tab>,
    history_index: usize,
}

impl Tabs {
    fn empty() -> Self {
        Self {
            entries: Vec::new(),
            selected: 0,
            next_library: 0,
            next_entry: 0,
            next_divider: 0,
            gutter_width: GUTTER_WIDTH,
            history: Vec::new(),
            history_index: 0,
        }
    }

    pub(super) fn new() -> Self {
        let mut tabs = Self::empty();
        tabs.add_library();
        tabs.record_focus();
        tabs
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &Tab> {
        self.entries.iter().map(|entry| &entry.focused)
    }

    pub(super) fn selected(&self) -> &Tab {
        &self.entries[self.selected].focused
    }

    pub(super) fn select(&mut self, tab: Tab) -> bool {
        let Some(index) = self.index(&tab) else {
            return false;
        };
        self.entries[index].focus(tab);
        self.selected = index;
        self.record_focus();
        true
    }

    fn record_focus(&mut self) {
        if self.history.get(self.history_index) != Some(self.selected()) {
            self.history.truncate(self.history_index + 1);
            self.history.push(self.selected().clone());
            self.history_index = self.history.len() - 1;
        }
    }

    pub(super) fn navigate_history(&mut self, forward: bool) -> bool {
        let mut position = self.history_index;
        while let Some(next) = if forward {
            Some(position + 1).filter(|index| *index < self.history.len())
        } else {
            position.checked_sub(1)
        } {
            position = next;
            let tab = &self.history[position];
            if tab != self.selected()
                && let Some(index) = self.index(tab)
            {
                self.entries[index].focus(tab.clone());
                self.selected = index;
                self.history_index = position;
                return true;
            }
        }
        false
    }

    fn index(&self, tab: &Tab) -> Option<usize> {
        self.entries.iter().position(|entry| entry.root.find(tab))
    }

    pub(super) fn tab_id(&self, tab: &Tab) -> Option<u64> {
        self.index(tab).map(|index| self.entries[index].id)
    }

    pub(super) fn pane_index(&self, tab: &Tab) -> Option<usize> {
        let mut leaves = Vec::new();
        self.entries[self.selected].root.leaves(&mut leaves);
        leaves.iter().position(|candidate| *candidate == tab)
    }

    pub(super) fn entry_index(&self, id: u64) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id == id)
    }

    pub(super) fn preview_entry(&mut self, id: u64) -> bool {
        let Some(index) = self.entry_index(id) else {
            return false;
        };
        self.selected = index;
        true
    }

    pub(super) fn tab_by_id(&self, id: u64) -> Option<&Tab> {
        self.entry_index(id)
            .map(|index| &self.entries[index].focused)
    }

    pub(super) fn move_tab(&mut self, source: u64, target: u64) -> bool {
        if source == target {
            return false;
        }
        let (Some(source), Some(target)) = (self.entry_index(source), self.entry_index(target))
        else {
            return false;
        };
        let selected_id = self.entries[self.selected].id;
        let entry = self.entries.remove(source);
        self.entries.insert(target, entry);
        self.selected = self
            .entry_index(selected_id)
            .expect("the selected tab is still in the strip");
        true
    }

    pub(super) fn custom_title(&self, tab: &Tab) -> Option<&str> {
        self.entries[self.index(tab)?].title.as_deref()
    }

    pub(super) fn set_title(&mut self, id: u64, title: Option<String>) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.title = title;
        }
    }

    pub(super) fn tab_members(&self, tab: &Tab) -> Vec<&Tab> {
        let mut members = Vec::new();
        if let Some(index) = self.index(tab) {
            self.entries[index].root.leaves(&mut members);
        }
        members
    }

    fn oldest_entry_library(&self) -> Option<&Tab> {
        self.entries
            .iter()
            .filter_map(|entry| entry.root.first_library().map(|tab| (entry.id, tab)))
            .min_by_key(|(id, _)| *id)
            .map(|(_, tab)| tab)
    }

    pub(super) fn cycle(&mut self, forward: bool) {
        self.selected = cyclic_index(self.selected, self.entries.len(), forward);
        self.record_focus();
    }

    fn library(&mut self) -> Tab {
        let tab = Tab::Library(self.next_library);
        self.next_library += 1;
        tab
    }

    fn add_entry(&mut self, tab: Tab) {
        self.entries.push(Entry {
            id: self.next_entry,
            title: None,
            root: Pane::Leaf(tab.clone()),
            floating: Vec::new(),
            focused: tab,
            zoomed: false,
            layout_cache: RefCell::default(),
        });
        self.next_entry += 1;
    }

    pub(super) fn add_library(&mut self) -> Tab {
        let tab = self.library();
        self.add_entry(tab.clone());
        tab
    }

    pub(super) fn split(&mut self, direction: Direction) -> Tab {
        let tab = self.library();
        let entry = &mut self.entries[self.selected];
        entry.split_at(
            &entry.focused.clone(),
            tab.clone(),
            direction,
            self.next_divider,
        );
        self.next_divider += 1;
        self.record_focus();
        tab
    }

    pub(super) fn relocate(&mut self, source: &Tab, target: &Tab, direction: Direction) -> bool {
        if source == target {
            return false;
        }
        let (Some(source_index), Some(target_index)) = (self.index(source), self.index(target))
        else {
            return false;
        };
        if source_index == target_index
            && floating_index(&self.entries[source_index].floating, source).is_none()
            && self.entries[source_index]
                .root
                .already_beside(source, target, direction)
        {
            return false;
        }

        let target_id = self.entries[target_index].id;
        self.entries[source_index].zoomed = false;
        self.detach(source);
        self.selected = self
            .entry_index(target_id)
            .expect("the target tab still exists");
        self.entries[self.selected].split_at(target, source.clone(), direction, self.next_divider);
        self.next_divider += 1;
        self.record_focus();
        true
    }

    pub(super) fn set_compact(&mut self, compact: bool) {
        self.gutter_width = if compact { 0. } else { GUTTER_WIDTH };
    }

    pub(super) fn is_sole_library_pane(&self) -> bool {
        self.entries.len() == 1 && !self.has_split() && matches!(self.selected(), Tab::Library(_))
    }

    pub(super) fn has_split(&self) -> bool {
        self.entries[self.selected].has_split()
    }

    pub(super) fn layout(&self, width: f32, height: f32) -> PaneLayout<'_> {
        self.entries[self.selected].visible_layout(width, height, self.gutter_width)
    }

    pub(super) fn floating_rect(&self, tab: &Tab) -> Option<PaneRect> {
        let floating = &self.entries[self.index(tab)?].floating;
        floating_index(floating, tab).map(|index| floating[index].rect)
    }

    pub(super) fn set_floating_rect(&mut self, tab: &Tab, rect: Option<PaneRect>) -> bool {
        let Some(index) = self.index(tab) else {
            return false;
        };
        let entry = &mut self.entries[index];
        match (floating_index(&entry.floating, tab), rect) {
            (Some(index), Some(rect)) => {
                let pane = &mut entry.floating[index];
                let changed = pane.rect != rect;
                pane.rect = rect;
                return changed;
            }
            (Some(index), None) => {
                entry.floating.remove(index);
            }
            (None, Some(rect)) => entry.floating.push(FloatingPane {
                tab: tab.clone(),
                rect,
            }),
            (None, None) => return false,
        }
        entry.zoomed = false;
        *entry.layout_cache.get_mut() = LayoutCache::default();
        true
    }

    pub(super) fn layout_for_tab(
        &self,
        id: u64,
        width: f32,
        height: f32,
    ) -> Option<(&Tab, PaneLayout<'_>)> {
        let entry = &self.entries[self.entry_index(id)?];
        Some((
            &entry.focused,
            entry.visible_layout(width, height, self.gutter_width),
        ))
    }

    pub(super) fn focus_direction(
        &mut self,
        direction: Direction,
        width: f32,
        height: f32,
    ) -> bool {
        let entry = &mut self.entries[self.selected];
        let neighbor = entry
            .layout(width, height, self.gutter_width)
            .neighbor(&entry.focused, direction, true, &entry.floating)
            .cloned();
        neighbor.is_some_and(|tab| self.select(tab))
    }

    pub(super) fn cycle_pane(&mut self, forward: bool) -> bool {
        let entry = &mut self.entries[self.selected];
        if !entry.has_split() {
            return false;
        }
        let mut leaves = Vec::new();
        entry.root.leaves(&mut leaves);
        let current = leaves
            .iter()
            .position(|tab| **tab == entry.focused)
            .expect("the focused pane is in its tab");
        entry.focus(leaves[cyclic_index(current, leaves.len(), forward)].clone());
        self.record_focus();
        true
    }

    pub(super) fn toggle_zoom(&mut self) -> bool {
        let entry = &mut self.entries[self.selected];
        if !entry.has_split() && entry.floating.is_empty() {
            return false;
        }
        entry.zoomed = !entry.zoomed;
        true
    }

    pub(super) fn is_zoomed(&self) -> bool {
        self.entries[self.selected].zoomed
    }

    pub(super) fn resize(&mut self, id: u64, ratio: f32) -> bool {
        let entry = &mut self.entries[self.selected];
        let changed = ratio.is_finite()
            && !entry.zoomed
            && entry
                .root
                .resize(id, ratio.clamp(0.0, 1.0), &entry.floating);
        if changed {
            *entry.layout_cache.get_mut() = LayoutCache::default();
        }
        changed
    }

    pub(super) fn resize_focused(&mut self, direction: Direction, width: f32, height: f32) -> bool {
        if self.floating_rect(self.selected()).is_some() {
            return false;
        }
        let layout = self.layout(width, height);
        let Some(rect) = layout.rect(self.selected()) else {
            return false;
        };
        let [backward, forward] = rect.adjacent_dividers(direction.axis(), &layout.dividers);
        let divider = if direction.forward() {
            forward.or(backward)
        } else {
            backward.or(forward)
        };
        let Some(divider) = divider else {
            return false;
        };
        let step = if direction.forward() {
            KEYBOARD_RESIZE_STEP
        } else {
            -KEYBOARD_RESIZE_STEP
        };
        divider.apply_ratio(self, divider.ratio + step)
    }

    pub(super) fn swap_focused(&mut self, direction: Direction, width: f32, height: f32) -> bool {
        let entry = &mut self.entries[self.selected];
        let neighbor = entry
            .tiled_layout(width, height, self.gutter_width)
            .neighbor(&entry.focused, direction, false, &[])
            .cloned();
        if let Some(neighbor) = neighbor {
            entry.root.swap(&entry.focused, &neighbor);
            entry.zoomed = false;
            true
        } else {
            false
        }
    }

    pub(super) fn balance(&mut self) -> bool {
        let entry = &mut self.entries[self.selected];
        let changed = entry.root.balance(&entry.floating);
        if changed {
            *entry.layout_cache.get_mut() = LayoutCache::default();
        }
        changed
    }

    pub(super) fn open_console(&mut self, console: Tab, game: &Tab) {
        let current = self.selected().clone();
        let target = self
            .index(game)
            .filter(|&index| self.entries[index].root.find(game))
            .map(|index| (index, game.clone()))
            .or_else(|| {
                self.entries[self.selected]
                    .root
                    .find(&current)
                    .then_some((self.selected, current))
            });
        if let Some((index, target)) = target {
            self.selected = index;
            self.entries[index].split_at(&target, console, Direction::Down, self.next_divider);
            self.next_divider += 1;
        } else {
            self.add_entry(console);
            self.selected = self.entries.len() - 1;
        }
        self.record_focus();
    }

    pub(super) fn arrange_environment(&mut self, games: &[Tab], layout: Layout) {
        let Some(primary) = games.first() else { return };
        let focus = if games.contains(self.selected()) {
            self.selected().clone()
        } else {
            primary.clone()
        };
        for game in games {
            self.detach(game);
        }
        if layout == Layout::Tabs {
            for game in games {
                self.add_entry(game.clone());
            }
        } else {
            let root = match layout {
                Layout::SideBySide => self.environment_row(games, Axis::Horizontal),
                Layout::Stacked => self.environment_row(games, Axis::Vertical),
                Layout::PrimaryWithSidebar if games.len() > 1 => {
                    let sidebar = self.environment_row(&games[1..], Axis::Vertical);
                    self.environment_split(
                        Pane::Leaf(primary.clone()),
                        sidebar,
                        Axis::Horizontal,
                        Layout::PRIMARY_WIDTH,
                    )
                }
                _ => {
                    let panes = Layout::grid_rows(games)
                        .map(|row| self.environment_row(row, Axis::Horizontal))
                        .collect();
                    self.environment_panes(panes, Axis::Vertical)
                }
            };
            self.add_entry(primary.clone());
            self.entries.last_mut().expect("new environment tab").root = root;
        }
        self.select(focus);
    }

    fn environment_row(&mut self, games: &[Tab], axis: Axis) -> Pane {
        self.environment_panes(games.iter().cloned().map(Pane::Leaf).collect(), axis)
    }

    fn environment_panes(&mut self, panes: Vec<Pane>, axis: Axis) -> Pane {
        let mut panes = panes.into_iter();
        let mut root = panes.next().expect("a row contains at least one game");
        for (index, pane) in panes.enumerate() {
            root =
                self.environment_split(root, pane, axis, (index + 1) as f32 / (index + 2) as f32);
        }
        root
    }

    fn environment_split(&mut self, first: Pane, second: Pane, axis: Axis, ratio: f32) -> Pane {
        let id = self.next_divider;
        self.next_divider += 1;
        Pane::Split {
            id,
            axis,
            ratio,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    pub(super) fn keeps_library_state<'a>(
        &self,
        pane: u64,
        mut replaced: impl Iterator<Item = &'a Tab>,
    ) -> bool {
        let library = Tab::Library(pane);
        self.tab_id(&library).is_some() || replaced.any(|tab| tab == &library)
    }

    pub(super) fn open_game(&mut self, game: Tab, source_pane: Option<u64>) -> Option<Tab> {
        let current = self.selected().clone();
        let replace_split_library = self.has_split() && matches!(current, Tab::Library(_));
        if let Some(index) = self.index(&game) {
            if !replace_split_library || index == self.selected {
                self.select(game);
                return None;
            }
            self.remove(&game);
        } else if !replace_split_library
            && !matches!(current, Tab::Library(id) if source_pane == Some(id))
        {
            let first = self.oldest_entry_library();
            if !matches!(current, Tab::Library(_)) || first == Some(&current) {
                self.add_entry(game);
                self.selected = self.entries.len() - 1;
                self.record_focus();
                return None;
            }
        }
        self.entries[self.selected].replace(&current, game);
        self.record_focus();
        Some(current)
    }

    pub(super) fn finish_game(&mut self, game: &Tab, replaced: Option<Tab>) {
        if let Some(library) = replaced {
            if let Some(index) = self.index(game) {
                self.entries[index].replace(game, library);
                self.record_focus();
            }
        } else {
            self.remove(game);
        }
    }

    pub(super) fn remove(&mut self, tab: &Tab) -> bool {
        let changed = self.detach(tab);
        if changed {
            self.record_focus();
        }
        changed
    }

    fn detach(&mut self, tab: &Tab) -> bool {
        let Some(index) = self.index(tab) else {
            return false;
        };
        if !self.entries[index].has_split() {
            return self.remove_entry(index);
        }
        let entry = &mut self.entries[index];
        let neighbor = entry.root.remove(tab);
        if let Some(index) = floating_index(&entry.floating, tab) {
            entry.floating.remove(index);
        }
        *entry.layout_cache.get_mut() = LayoutCache::default();
        if !entry.has_split() {
            entry.zoomed = false;
        }
        if &entry.focused == tab {
            entry.focus(neighbor.expect("a split pane has a sibling"));
            return index == self.selected;
        }
        false
    }

    pub(super) fn remove_tab(&mut self, representative: &Tab) -> bool {
        let changed = self
            .index(representative)
            .is_some_and(|index| self.remove_entry(index));
        if changed {
            self.record_focus();
        }
        changed
    }

    pub(super) fn dock_in_new_tab(&mut self, pane: &Tab) -> bool {
        if self.selected() != pane || self.floating_rect(pane).is_none() {
            return false;
        }
        self.set_floating_rect(pane, None);
        if self.has_split() {
            self.detach(pane);
        } else {
            let library = self.library();
            let entry = &mut self.entries[self.selected];
            entry.root = Pane::Leaf(library.clone());
            entry.focused = library;
        }
        self.add_entry(pane.clone());
        self.selected = self.entries.len() - 1;
        self.record_focus();
        true
    }

    pub(super) fn move_to_new_tab(&mut self) -> bool {
        if !self.has_split() {
            return false;
        }
        let pane = self.selected().clone();
        let rect = self.floating_rect(&pane);
        self.detach(&pane);
        self.add_entry(pane.clone());
        self.selected = self.entries.len() - 1;
        self.set_floating_rect(&pane, rect);
        true
    }

    fn remove_entry(&mut self, index: usize) -> bool {
        self.entries.remove(index);
        if self.entries.is_empty() {
            self.add_library();
        }
        if index == self.selected {
            self.selected = index.min(self.entries.len() - 1);
            return true;
        }
        if index < self.selected {
            self.selected -= 1;
        }
        false
    }
}

fn cyclic_index(index: usize, count: usize, forward: bool) -> usize {
    if forward {
        (index + 1) % count
    } else {
        (index + count - 1) % count
    }
}

#[cfg(test)]
mod floating_tests {
    use super::*;

    const SIZE: [f32; 2] = [800., 600.];

    #[test]
    fn environment_presets_keep_games_and_unrelated_panes() {
        let mut tabs = Tabs::new();
        let library = tabs.selected().clone();
        let games: Vec<_> = (0..4).map(|n| Tab::Game(n.to_string().into())).collect();
        for layout in [
            Layout::Grid,
            Layout::PrimaryWithSidebar,
            Layout::SideBySide,
            Layout::Stacked,
            Layout::Tabs,
        ] {
            tabs.arrange_environment(&games, layout);
            assert!(tabs.tab_id(&library).is_some());
            assert_eq!(
                tabs.iter().count(),
                if layout == Layout::Tabs { 5 } else { 2 }
            );
            let visible = tabs.layout(1200., 800.);
            assert_eq!(
                visible.panes.len(),
                if layout == Layout::Tabs { 1 } else { 4 }
            );
            for game in &games {
                assert!(tabs.tab_id(game).is_some());
            }
            let primary = visible.rect(&games[0]).unwrap();
            match layout {
                Layout::Grid => assert!(primary.width < 0.5 && primary.height < 0.5),
                Layout::PrimaryWithSidebar => assert!(primary.width > 0.6 && primary.height == 1.),
                Layout::SideBySide => assert!(primary.width < 0.25 && primary.height == 1.),
                Layout::Stacked => assert!(primary.height < 0.25 && primary.width == 1.),
                Layout::Tabs => assert_eq!(primary, PaneRect::FULL),
            }
        }
    }

    fn assert_layout_matches_tree(tabs: &Tabs, id: u64, [width, height]: [f32; 2]) {
        let entry = &tabs.entries[tabs.entry_index(id).unwrap()];
        let mut expected = PaneLayout::default();
        entry.root.layout(
            PaneRect::FULL,
            width.max(1.0),
            height.max(1.0),
            tabs.gutter_width,
            &entry.floating,
            &mut expected,
        );
        expected
            .panes
            .extend(entry.floating.iter().map(|pane| (&pane.tab, pane.rect)));
        for _ in 0..3 {
            let (focused, layout) = tabs.layout_for_tab(id, width, height).unwrap();
            assert_eq!(focused, &entry.focused);
            assert_eq!(layout.panes, expected.panes);
            assert_eq!(layout.dividers, expected.dividers);
        }
        if entry.has_split() {
            assert!(entry.layout_cache.borrow().geometry.is_some());
        }
    }

    const FLOAT: PaneRect = PaneRect {
        x: 0.15,
        y: 0.2,
        width: 0.5,
        height: 0.4,
    };

    #[test]
    fn toolbar_drop_preserves_source_tab_and_docks_the_moved_pane() {
        for split in [false, true] {
            let mut tabs = Tabs::new();
            let base = tabs.selected().clone();
            let id = tabs.tab_id(&base).unwrap();
            let pane = if split {
                tabs.split(Direction::Right)
            } else {
                base.clone()
            };
            assert!(!tabs.dock_in_new_tab(&pane));
            tabs.set_floating_rect(&pane, Some(PaneRect::FULL));
            assert!(tabs.dock_in_new_tab(&pane));
            assert_eq!(tabs.iter().count(), 2);
            assert_eq!(tabs.selected(), &pane);
            assert!(tabs.floating_rect(&pane).is_none());
            assert!(!tabs.has_split());
            let remaining = tabs.tab_by_id(id).unwrap();
            assert_ne!(remaining, &pane);
            if split {
                assert_eq!(remaining, &base);
            }
        }
    }

    #[test]
    fn floating_collapses_nested_tiles_and_docking_restores_their_geometry() {
        let mut tabs = Tabs::new();
        let base = tabs.selected().clone();
        let top = tabs.split(Direction::Right);
        let bottom = tabs.split(Direction::Down);
        let id = tabs.tab_id(&bottom).unwrap();
        let snapshot = |tabs: &Tabs| {
            let layout = tabs.layout(SIZE[0], SIZE[1]);
            (
                layout
                    .panes
                    .into_iter()
                    .map(|(tab, rect)| (tab.clone(), rect))
                    .collect::<Vec<_>>(),
                layout.dividers,
            )
        };
        let dividers = snapshot(&tabs).1;
        assert!(tabs.resize(dividers[1].id, 0.62));
        let original = snapshot(&tabs);
        assert_layout_matches_tree(&tabs, id, SIZE);

        assert!(tabs.set_floating_rect(&top, Some(FLOAT)));
        assert!(!tabs.resize(dividers[1].id, 0.7));
        assert_layout_matches_tree(&tabs, id, SIZE);
        let layout = tabs.layout(SIZE[0], SIZE[1]);
        assert_eq!(layout.dividers, original.1[..1]);
        assert_eq!(layout.rect(&bottom).unwrap().height, 1.0);
        assert_eq!(layout.panes.last(), Some(&(&top, FLOAT)));

        assert!(tabs.set_floating_rect(&bottom, Some(FLOAT)));
        assert_layout_matches_tree(&tabs, id, SIZE);
        assert_eq!(
            tabs.layout(SIZE[0], SIZE[1]).rect(&base),
            Some(PaneRect::FULL)
        );
        assert!(tabs.layout(SIZE[0], SIZE[1]).dividers.is_empty());
        assert!(!tabs.balance());

        assert!(tabs.set_floating_rect(&top, None));
        assert!(tabs.set_floating_rect(&bottom, None));
        assert_eq!(snapshot(&tabs), original);
        assert_layout_matches_tree(&tabs, id, SIZE);
    }

    #[test]
    fn floats_keep_bounds_across_focus_history_zoom_and_tab_switching() {
        let mut tabs = Tabs::new();
        let first = tabs.selected().clone();
        let id = tabs.tab_id(&first).unwrap();
        let moved = PaneRect { x: 0.4, ..FLOAT };
        assert!(tabs.set_floating_rect(&first, Some(FLOAT)));
        assert!(tabs.toggle_zoom());
        assert_eq!(
            tabs.layout(SIZE[0], SIZE[1]).rect(&first),
            Some(PaneRect::FULL)
        );
        assert!(tabs.toggle_zoom());
        assert_eq!(tabs.layout(SIZE[0], SIZE[1]).rect(&first), Some(FLOAT));

        let second = tabs.split(Direction::Right);
        assert_eq!(
            tabs.layout(SIZE[0], SIZE[1]).rect(&second),
            Some(PaneRect::FULL)
        );
        assert!(tabs.set_floating_rect(&second, Some(moved)));
        assert_layout_matches_tree(&tabs, id, SIZE);
        assert!(tabs.focus_direction(Direction::Left, SIZE[0], SIZE[1]));
        assert_eq!(tabs.selected(), &first);
        assert_eq!(
            tabs.layout(SIZE[0], SIZE[1]).panes,
            [(&second, moved), (&first, FLOAT)]
        );
        assert!(tabs.navigate_history(false));
        assert_eq!(
            tabs.layout(SIZE[0], SIZE[1]).panes,
            [(&first, FLOAT), (&second, moved)]
        );
        assert!(tabs.navigate_history(true));
        let other = tabs.add_library();
        assert!(tabs.select(other));
        assert_layout_matches_tree(&tabs, id, SIZE);
        assert_eq!(tabs.floating_rect(&first), Some(FLOAT));
        assert_eq!(tabs.floating_rect(&second), Some(moved));
    }

    #[test]
    fn forwarded_launch_preserves_the_second_library_until_preparation_finishes() {
        let mut tabs = Tabs::new();
        let original = tabs.selected().clone();
        let library = tabs.add_library();
        assert!(tabs.select(library.clone()));
        let Tab::Library(pane) = library else {
            unreachable!()
        };
        let game = Tab::Game("synthetic".into());
        let replaced = tabs.open_game(game.clone(), None);
        assert_eq!(replaced.as_ref(), Some(&library));
        assert_eq!(tabs.selected(), &game);
        assert!(tabs.tab_id(&original).is_some());
        assert!(tabs.keeps_library_state(pane, replaced.iter()));
        assert!(!tabs.keeps_library_state(pane, std::iter::empty()));

        tabs.finish_game(&game, replaced);
        assert_eq!(tabs.selected(), &library);
        assert!(tabs.keeps_library_state(pane, std::iter::empty()));
        assert!(tabs.remove(&library));
        assert!(!tabs.keeps_library_state(pane, std::iter::empty()));
        assert_eq!(tabs.selected(), &original);
    }

    #[test]
    fn a_wrapper_without_a_client_restores_its_split_library() {
        let mut tabs = Tabs::new();
        let first = tabs.selected().clone();
        let library = tabs.split(Direction::Right);
        let game = Tab::Game("synthetic".into());
        let replaced = tabs.open_game(game.clone(), None);
        assert_eq!(replaced.as_ref(), Some(&library));
        assert_eq!(tabs.selected(), &game);
        tabs.finish_game(&game, replaced);
        assert_eq!(tabs.selected(), &library);
        assert_eq!(tabs.tab_id(&first), tabs.tab_id(&library));
        assert_eq!(tabs.layout(SIZE[0], SIZE[1]).panes.len(), 2);
        assert!(tabs.tab_id(&game).is_none());

        assert_eq!(tabs.open_game(game.clone(), None), Some(library));
        tabs.finish_game(&game, None);
        assert_eq!(tabs.selected(), &first);
        assert_eq!(tabs.layout(SIZE[0], SIZE[1]).panes.len(), 1);
    }

    #[test]
    fn floating_game_replaces_its_library_and_docks_after_cross_tab_moves() {
        let mut tabs = Tabs::new();
        let base = tabs.selected().clone();
        let library = tabs.split(Direction::Right);
        assert!(tabs.set_floating_rect(&library, Some(FLOAT)));
        let game = Tab::Game("synthetic".into());
        let replaced = tabs.open_game(game.clone(), None);
        assert_eq!(replaced.as_ref(), Some(&library));
        assert_eq!(tabs.floating_rect(&game), Some(FLOAT));
        assert_eq!(tabs.floating_rect(&library), None);
        tabs.finish_game(&game, replaced);
        assert_eq!(tabs.floating_rect(&library), Some(FLOAT));
        assert!(tabs.move_to_new_tab());
        assert_eq!(tabs.floating_rect(&library), Some(FLOAT));
        assert_eq!(tabs.layout(SIZE[0], SIZE[1]).panes, [(&library, FLOAT)]);

        assert!(tabs.relocate(&library, &base, Direction::Right));
        assert_eq!(tabs.floating_rect(&library), None);
        assert_eq!(tabs.layout(SIZE[0], SIZE[1]).dividers.len(), 1);
        assert!(tabs.set_floating_rect(&library, Some(FLOAT)));
        assert!(tabs.remove(&library));
        assert_eq!(tabs.floating_rect(&library), None);
        assert_eq!(
            tabs.layout(SIZE[0], SIZE[1]).panes,
            [(&base, PaneRect::FULL)]
        );
    }
}

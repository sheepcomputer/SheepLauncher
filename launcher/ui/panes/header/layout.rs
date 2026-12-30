use super::PANE_BUTTON_SIZE;

pub(super) const ICON_WIDTH: f32 = 18.;
pub(super) const TITLE_PILL_PADDING: f32 = 11.;
pub(super) const CONTROLS_PILL_PADDING: f32 = 6.;

const TITLE_GAP: f32 = 6.;
const COMPACT_TITLE_GAP: f32 = 4.;
pub(super) const PILL_GAP: f32 = 16.;
const MIN_TITLE_TEXT_WIDTH: f32 = 24.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Title {
    Full,
    Icon,
    Hidden,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    pub title: Title,
    pub controls: usize,
    pub controls_width: f32,
}

impl Layout {
    pub fn new(available: f32, hover: bool, compact: bool, count: usize) -> Self {
        let button_width = f32::from(PANE_BUTTON_SIZE);
        let controls_padding = if hover && count > 0 {
            2. * CONTROLS_PILL_PADDING
        } else {
            0.
        };
        let controls_width = button_width * count as f32 + controls_padding;
        let title_padding = if hover {
            2. * TITLE_PILL_PADDING + if count > 0 { PILL_GAP } else { 0. }
        } else {
            4.
        };
        let title_width = ICON_WIDTH + title_padding;
        let title_gap = if compact {
            COMPACT_TITLE_GAP
        } else {
            TITLE_GAP
        };
        let extra = available - controls_width;
        let title = if extra >= title_width + title_gap + MIN_TITLE_TEXT_WIDTH {
            Title::Full
        } else if extra >= title_width {
            Title::Icon
        } else {
            Title::Hidden
        };
        let controls = ((available - controls_padding).max(0.) / button_width).floor() as usize;
        let controls = controls.min(count);
        let controls_width = if controls == 0 {
            0.
        } else {
            button_width * controls as f32 + controls_padding
        };
        Self {
            title,
            controls,
            controls_width,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct HoverLayout {
    pub left: f32,
    pub width: f32,
    pub spill: bool,
    pub content: Layout,
}

impl HoverLayout {
    pub fn new(
        local: [f32; 2],
        workspace: [f32; 2],
        shown: bool,
        compact: bool,
        count: usize,
    ) -> Self {
        let mut left = local[0];
        let mut width = (local[1] - local[0]).max(0.);
        let mut content = Layout::new(width, true, compact, count);
        let spill = content.controls < count;
        if spill {
            content = Layout::new(workspace[1] - workspace[0], true, compact, count);
            if shown {
                width = content.controls_width;
                left = left.clamp(workspace[0], (workspace[1] - width).max(workspace[0]));
            }
        }
        Self {
            left,
            width,
            spill,
            content,
        }
    }
}

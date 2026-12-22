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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_button_counts_reserve_only_visible_controls() {
        for count in 0..=5 {
            let width = 24. * count as f32;
            let fixed = Layout::new(width, false, false, count);
            assert_eq!(fixed.controls, count);
            assert_eq!(fixed.controls_width, width);
            let hover = HoverLayout::new([0., width + 12.], [0., 500.], true, false, count);
            assert!(!hover.spill);
            assert_eq!(hover.content.controls, count);
        }
        assert_eq!(Layout::new(72., true, false, 0).title, Title::Full);
    }

    #[test]
    fn always_header_keeps_whole_controls_in_order_when_narrow() {
        let layout = |width| Layout::new(width, false, false, 5);
        assert_eq!(layout(250.).title, Title::Full);
        assert_eq!(layout(170.).title, Title::Icon);
        assert_eq!(layout(141.).title, Title::Hidden);
        assert_eq!(layout(120.).controls, 5);
        assert_eq!(layout(119.9).controls, 4);
        assert_eq!(layout(119.9).controls_width, 96.);
        assert_eq!(layout(23.).controls, 0);
    }

    #[test]
    fn hover_header_uses_whole_pills_and_moves_left_only_at_the_workspace_edge() {
        let layout = |width| Layout::new(width, true, false, 5);
        assert_eq!(layout(240.).title, Title::Full);
        assert_eq!(layout(195.).title, Title::Icon);
        assert_eq!(layout(150.).title, Title::Hidden);
        assert_eq!(layout(131.9).controls, 4);
        let pill = |local, shown| HoverLayout::new(local, [13., 800.], shown, false, 5);
        let left = pill([13., 80.], true);
        assert_eq!(left.content.controls, 5);
        assert!(left.spill);
        assert_eq!(left.left, 13.);
        assert_eq!(left.width, 132.);
        let right = pill([760., 800.], true);
        assert_eq!(right.left, 668.);
        assert_eq!(right.left + right.width, 800.);
        let hidden = pill([760., 800.], false);
        assert_eq!(hidden.left, 760.);
        assert_eq!(hidden.width, 40.);
        let narrow_workspace = HoverLayout::new([50., 95.], [13., 95.], true, false, 5);
        assert_eq!(narrow_workspace.content.controls, 2);
        assert_eq!(narrow_workspace.left + narrow_workspace.width, 95.);
    }
}

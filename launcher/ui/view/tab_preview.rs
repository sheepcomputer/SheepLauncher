#[cfg(not(windows))]
use crate::platform::{self, GamePreview};
use crate::workspace::drag_preview::Grab;
#[cfg(not(windows))]
use std::collections::{HashMap, HashSet};
use std::{
    panic::Location,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, Context, Div, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId,
    ObjectFit, Pixels, Point, Render, ScrollHandle, Size, WeakEntity, Window, div, img, prelude::*,
    px, size,
};

use super::{
    PANE_BUTTON_SIZE, TAB_BUTTON_SIZE, TAB_PADDING, Tab, TabLabel, Workspace, color, number,
    pane_units,
    reveal::Reveal,
    tab_motion::{PILL_HEIGHT, tab_pull},
    tab_pill, theme,
};
use crate::workspace::panes::{pane_frame, surface_color};

const PREVIEW_BORDER: Pixels = px(4.);
const PREVIEW_TITLE_GAP: Pixels = px(8.);
const PREVIEW_SCALE: f32 = 0.25;
const GAME_REFRESH: Duration = Duration::from_millis(200);

fn preview_size([width, height]: [f32; 2], sidebar: f32) -> Size<Pixels> {
    size(
        px((width + sidebar) * PREVIEW_SCALE),
        px(height * PREVIEW_SCALE),
    )
}

struct ReturnToSlot {
    from: Point<Pixels>,
    to: Point<Pixels>,
    expansion: f32,
    ghost_fade: Option<LandingGhostFade>,
}

#[derive(Clone, Copy)]
pub(super) struct LandingGhostFade {
    pub duration: Duration,
    pub opacity: f32,
}

pub(in crate::workspace) struct DraggedTabPill {
    label: TabLabel,
    width: Pixels,
    grab: Grab,
    strip: ScrollHandle,
    preview: TabPreview,
    reveal: Reveal,
    last_origin: Point<Pixels>,
    returning: Option<ReturnToSlot>,
    game_refresh: Option<gpui::Task<()>>,
}

impl DraggedTabPill {
    fn position_pill(&self, pill: Div, origin: Point<Pixels>, at: Point<Pixels>) -> Div {
        #[cfg(not(windows))]
        platform::clear_tab_preview();
        div().relative().w(self.width).h(px(PILL_HEIGHT)).child(
            pill.absolute()
                .left(at.x - origin.x)
                .top(at.y - origin.y)
                .w_full(),
        )
    }

    pub(super) fn new(
        mut label: TabLabel,
        width: Pixels,
        grab: Grab,
        strip: ScrollHandle,
        preview: TabPreview,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(windows)]
        let _ = cx;

        #[cfg(not(windows))]
        cx.on_release(|this, app| {
            #[cfg(not(windows))]
            platform::clear_tab_preview();
            #[cfg(not(windows))]
            this.preview.release_game_images(app);
        })
        .detach();
        label.animate_appearance = false;
        Self {
            label,
            width,
            grab,
            strip,
            preview,
            reveal: Reveal::new(Instant::now()),
            last_origin: Point::default(),
            returning: None,
            game_refresh: None,
        }
    }
}

impl Render for DraggedTabPill {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pointer = window.mouse_position();
        let origin = if self.returning.is_some() {
            Point::default()
        } else {
            self.grab.gpui_origin(pointer)
        };
        let grabbed_origin = window.pixel_snap_point(self.grab.origin(pointer));
        let title_row_width =
            (self.width - TAB_PADDING - (TAB_BUTTON_SIZE - PANE_BUTTON_SIZE) / 2. - px(2.))
                .max(px(0.));
        let pill = tab_pill(true, 1.)
            .when_some(theme::font_family(), |pill, font| pill.font_family(font))
            .flex_none()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w(title_row_width)
                    .max_w_full()
                    .child(self.label.clone())
                    .child(div().size(PANE_BUTTON_SIZE).flex_none()),
            );

        let detached = self
            .preview
            .workspace
            .read_with(cx, |workspace, _| {
                workspace.tab_drag.is_some_and(|drag| drag.outside)
            })
            .unwrap_or(false);
        let pull = tab_pull(
            &self.strip,
            pointer,
            self.grab.offset(),
            self.width,
            self.preview.vertical,
            detached,
            window,
        );
        let opening = self.returning.is_none() && pull.outside;
        let expansion = self
            .reveal
            .step(opening, Instant::now(), cx.reduce_motion());
        if !opening && expansion == 0. {
            self.game_refresh = None;
            if let Some(landing) = &self.returning {
                self.finish(cx);
                return self.position_pill(pill, origin, landing.to);
            }
            return self.position_pill(pill, origin, grabbed_origin);
        }
        if !opening || expansion < 1. {
            window.request_animation_frame();
        }

        let pill_radius = number("tabs.borderRadius");
        let preview_radius = number("tabs.previewBorderRadius");
        let radius = px(pill_radius + (preview_radius - pill_radius) * expansion);
        let inner_radius = (radius - PREVIEW_BORDER).max(px(0.));
        let corner_inset = |r: Pixels| (r * (1. - std::f32::consts::FRAC_1_SQRT_2)).ceil();
        let inset = corner_inset(inner_radius);
        let expanded_inset = corner_inset((px(preview_radius) - PREVIEW_BORDER).max(px(0.)));
        let Some((body_size, body)) = self.preview.render(window, cx) else {
            if self.returning.is_some() {
                self.finish(cx);
                return div();
            }
            return self.position_pill(
                pill.when(theme::shadows(), |pill| pill.shadow_md()),
                origin,
                grabbed_origin,
            );
        };
        #[cfg(not(windows))]
        let has_game = !self.preview.games.is_empty();
        #[cfg(windows)]
        let has_game = self.preview.has_game;
        if has_game && self.game_refresh.is_none() {
            let timer = cx.background_executor().timer(GAME_REFRESH);
            self.game_refresh = Some(cx.spawn(async move |view, cx| {
                timer.await;
                let _ = view.update(cx, |this, cx| {
                    this.game_refresh = None;
                    cx.notify();
                });
            }));
        }
        let preview_width =
            (body_size.width + (PREVIEW_BORDER + expanded_inset) * 2.).max(self.width);
        let width = self.width + (preview_width - self.width) * expansion;
        let body_height = (body_size.height + expanded_inset) * expansion;
        let title_gap = PREVIEW_TITLE_GAP * expansion;
        let card_height = px(PILL_HEIGHT) + title_gap + body_height;
        let at = if let Some(landing) = &self.returning {
            landing.to + (landing.from - landing.to) * (expansion / landing.expansion)
        } else {
            grabbed_origin
        };
        self.last_origin = at;
        #[cfg(not(windows))]
        platform::set_tab_preview_bounds(Bounds::new(at, gpui::size(width, card_height)), radius);

        div().relative().w(width).h(card_height).child(
            div()
                .absolute()
                .left(at.x - origin.x)
                .top(at.y - origin.y)
                .w(width)
                .h(card_height)
                .rounded(radius)
                .overflow_hidden()
                .when(theme::shadows(), |preview| preview.shadow_md())
                .bg(theme::preset_color("workspace.canvas", "window.background").alpha(1.))
                .border(PREVIEW_BORDER)
                .border_color(color("tabs.activeBackground"))
                .child(
                    pill.w_full()
                        .pl(TAB_PADDING + px(1.) - PREVIEW_BORDER)
                        .h(px(PILL_HEIGHT) - PREVIEW_BORDER * 2. + title_gap)
                        .pb(title_gap)
                        .rounded_t(inner_radius)
                        .rounded_b((inner_radius - body_height).max(px(0.)))
                        .border_0(),
                )
                .child(
                    div()
                        .relative()
                        .mx(inset)
                        .h((body_height - inset).max(px(0.)))
                        .overflow_hidden()
                        .child(
                            body.absolute()
                                .top_0()
                                .left((width - body_size.width) * 0.5 - PREVIEW_BORDER - inset)
                                .w(body_size.width),
                        ),
                ),
        )
    }
}

impl DraggedTabPill {
    pub(super) fn landing_ghost_fade(&self) -> Option<LandingGhostFade> {
        self.returning.as_ref()?.ghost_fade
    }

    pub(super) fn retract(
        &mut self,
        to: Point<Pixels>,
        ghost_opacity: f32,
        cx: &mut Context<Self>,
    ) -> bool {
        if cx.reduce_motion() || self.reveal.is_closed() {
            return false;
        }
        let started = Instant::now();
        let expansion = self.reveal.step(false, started, false);
        if expansion == 0. {
            return false;
        }
        self.returning = Some(ReturnToSlot {
            from: self.last_origin,
            to,
            expansion,
            ghost_fade: (ghost_opacity > 0.).then(|| LandingGhostFade {
                duration: self.reveal.remaining_retraction(),
                opacity: ghost_opacity,
            }),
        });
        cx.notify();
        true
    }

    fn finish(&self, cx: &mut Context<Self>) {
        #[cfg(not(windows))]
        platform::clear_tab_preview();
        let owner = self.preview.workspace.clone();
        let id = cx.entity_id();
        cx.defer(move |cx| {
            let _ = owner.update(cx, |workspace, cx| workspace.finish_tab_preview(id, cx));
        });
    }
}

pub(super) struct TabPreview {
    workspace: WeakEntity<Workspace>,
    tab_id: u64,
    vertical: bool,
    #[cfg(not(windows))]
    games: HashMap<u32, GamePreview>,
    #[cfg(windows)]
    has_game: bool,
}

impl TabPreview {
    pub(super) fn new(workspace: WeakEntity<Workspace>, tab_id: u64, vertical: bool) -> Self {
        Self {
            workspace,
            tab_id,
            vertical,
            #[cfg(not(windows))]
            games: HashMap::new(),
            #[cfg(windows)]
            has_game: false,
        }
    }

    #[cfg(not(windows))]
    fn release_game_images(&mut self, cx: &mut App) {
        for (_, preview) in self.games.drain() {
            preview.release(cx);
        }
    }

    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<(Size<Pixels>, gpui::Stateful<Div>)> {
        let rendered = self
            .workspace
            .update(cx, |workspace, cx| {
                let [source_width, source_height] = workspace.content_size();
                let sidebar = workspace.sidebar_width();
                let body_size = preview_size([source_width, source_height], sidebar);
                let (focused, layout) =
                    workspace
                        .tabs
                        .layout_for_tab(self.tab_id, source_width, source_height)?;
                let layout = super::super::panes::WorkspaceLayout::new(
                    layout,
                    [source_width, source_height],
                    workspace.pane_appearance,
                );
                let split = layout.split.panes.len() > 1;
                let sidebar_seam = super::super::panes::sidebar_seam_color(
                    super::super::panes::SidebarEdge::Top,
                    &layout.split,
                    focused,
                    workspace.instance_sidebar_on_left(),
                    workspace.pane_appearance,
                );
                let mut content = div()
                    .relative()
                    .flex_none()
                    .w(px(source_width * PREVIEW_SCALE))
                    .h_full()
                    .overflow_hidden()
                    .bg(theme::launcher_color())
                    .when_some(theme::font_family(), |preview, font| {
                        preview.font_family(font)
                    })
                    .text_color(color("window.text"))
                    .text_size(pane_units(14.));

                #[cfg(not(windows))]
                let mut present_games = HashSet::new();
                #[cfg(windows)]
                {
                    self.has_game = layout
                        .split
                        .panes
                        .iter()
                        .any(|(pane, _)| matches!(pane, Tab::Game(_)));
                }
                for (leaf, rect, geometry) in layout.panes() {
                    let id = match leaf {
                        Tab::Library(id) => ElementId::from(("preview-library-pane", *id)),
                        Tab::Game(path) => ElementId::Path(path.as_path().into()),
                        Tab::Console(path) => ElementId::from((
                            ElementId::Path(path.as_path().into()),
                            "preview-console-pane",
                        )),
                    };
                    let [x, y] = geometry.padding;
                    let body = match leaf {
                        Tab::Library(id) => workspace
                            .library_preview(*id, geometry.bounds[2].max(1.), PREVIEW_SCALE)
                            .into_any_element(),
                        Tab::Console(_) => {
                            div().size_full().p_2().child("Console").into_any_element()
                        }
                        Tab::Game(_) => {
                            #[cfg(not(windows))]
                            let frame = workspace
                                .pane_session(leaf)
                                .and_then(|session| session.game.as_ref())
                                .and_then(|game| {
                                    let selection = workspace.selection.as_ref().ok()?;
                                    let pid = game.id();
                                    present_games.insert(pid);
                                    self.games
                                        .entry(pid)
                                        .or_insert_with(|| selection.game_preview(pid))
                                        .image(window, cx)
                                });
                            #[cfg(windows)]
                            let frame = workspace
                                .pane_session(leaf)
                                .and_then(|session| session.game.as_ref())
                                .map(|game| game.id())
                                .and_then(|pid| workspace.games.preview(pid, cx));
                            match frame {
                                Some(image) => img(image)
                                    .size_full()
                                    .object_fit(ObjectFit::Contain)
                                    .into_any_element(),
                                None => workspace.session_body(leaf, None),
                            }
                        }
                    };
                    let active = leaf == focused;
                    let surface = workspace.pane_appearance.surface_alpha(active);
                    let sample = workspace.pane_program_color(
                        workspace
                            .pane_session(leaf)
                            .and_then(|session| session.game.as_ref())
                            .map(|game| game.id()),
                    );
                    let pane =
                        pane_frame(rect, false, split, active, leaf, workspace.pane_appearance)
                            .when(
                                workspace.pane_appearance.style
                                    == super::super::pane_appearance::Style::Compact,
                                |pane| super::super::panes::compact_pane_borders(pane, rect),
                            )
                            .when(geometry.header_height > 0., |pane| {
                                pane.child(
                                    workspace
                                        .pane_heading(leaf, PREVIEW_SCALE)
                                        .opacity(workspace.pane_appearance.content_alpha(active)),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_hidden()
                                    .map(|body| {
                                        let x = px(x * PREVIEW_SCALE);
                                        let y = px(y * PREVIEW_SCALE);
                                        match sample {
                                            Some(fill) => body
                                                .border_l(x)
                                                .border_r(x)
                                                .border_t(y)
                                                .border_b(y)
                                                .border_color(surface_color(fill, surface)),
                                            None => body.px(x).py(y),
                                        }
                                    })
                                    .child(
                                        div()
                                            .size_full()
                                            .opacity(
                                                workspace.pane_appearance.content_alpha(active),
                                            )
                                            .child(body),
                                    ),
                            );
                    content = content.child(pane.id(id));
                }
                if workspace.pane_appearance.active_edges
                    && let Some(rect) = layout.split.rect(focused)
                {
                    use crate::workspace::pane_highlight::{Layer, outline};
                    content = content.child(outline(
                        Layer::new(rect),
                        workspace.pane_appearance,
                        0.,
                        !window.is_window_active(),
                    ));
                }
                #[cfg(not(windows))]
                for (_, preview) in self.games.extract_if(|pid, _| !present_games.contains(pid)) {
                    preview.release(cx);
                }
                let row = div()
                    .flex()
                    .size_full()
                    .when(workspace.instance_sidebar_on_left(), |row| {
                        row.flex_row_reverse()
                    })
                    .child(content)
                    .when(sidebar > 0., |row| {
                        row.child(workspace.sidebar_preview(PREVIEW_SCALE, sidebar_seam))
                    });
                Some((
                    body_size,
                    div()
                        .w(body_size.width)
                        .h(body_size.height)
                        .flex_none()
                        .overflow_hidden()
                        .id(("workspace-tab-preview", self.tab_id))
                        .accessibility_id(format!("workspace-tab-preview/{}", self.tab_id))
                        .role(gpui::Role::Image)
                        .aria_label("Tab preview")
                        .child(ScaledPaneContent {
                            element: row.into_any_element(),
                            rem_size: window.rem_size() * PREVIEW_SCALE,
                        }),
                ))
            })
            .ok()
            .flatten();
        if rendered.is_none() {
            #[cfg(not(windows))]
            self.release_game_images(cx);
        }
        rendered
    }
}

struct ScaledPaneContent {
    element: gpui::AnyElement,
    rem_size: Pixels,
}

impl Element for ScaledPaneContent {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some("tab-preview-content".into())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (
            window.with_rem_size(Some(self.rem_size), |window| {
                self.element.request_layout(window, cx)
            }),
            (),
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Some(self.rem_size), |window| {
            self.element.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Some(self.rem_size), |window| self.element.paint(window, cx));
    }
}

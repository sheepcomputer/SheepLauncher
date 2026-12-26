use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    time::Instant,
};

use gpui::{Context, Div, FontWeight, KeyDownEvent, Role, Window, div, prelude::*, px};

use super::{
    Workspace,
    preferences::{self, appearance, schemes, shell, translate},
    theme::{self, color},
    toolbar::{self, Layout},
    view,
};
use crate::{
    client::{self, WorkspaceStore},
    icons, macos,
};

const COMPLETE: &str = "OnboardingComplete";
const TITLE: &str = "Welcome to Sheep Launcher!";

pub(super) struct Onboarding {
    config: String,
    values: BTreeMap<&'static str, String>,
    appearance: bool,
    transition: Option<Instant>,
    themes: preferences::ColorThemeCache,
    slides: HashMap<&'static str, appearance::SelectionSlide>,
    error: Option<String>,
}

impl Onboarding {
    fn first_run(store: &WorkspaceStore, data: &Path) -> std::io::Result<Option<Self>> {
        let config = store.read_preferences()?;
        if !store.has_existing_settings() && !data.join("sheeplauncher.cfg").try_exists()? {
            client::save_global_preferences(store, &BTreeMap::from([(COMPLETE, "false".into())]))?;
        } else if client::setting(&config, COMPLETE).as_deref() != Some("false") {
            return Ok(None);
        }
        Ok(Some(Self::new(store, config, true)))
    }

    fn new(store: &WorkspaceStore, config: String, first_run: bool) -> Self {
        let mut values = schemes::theme_preferences(&config, &store.data.join("themes"));
        if first_run {
            values.insert("ColorScheme", "auto".into());
        }
        let layout = toolbar::Preferences::from_config(&config).layout;
        values.insert(toolbar::LAYOUT_KEY, layout.value().into());
        Self {
            config,
            values,
            appearance: false,
            transition: None,
            themes: Default::default(),
            slides: HashMap::new(),
            error: None,
        }
    }

    fn light(&self) -> bool {
        match self.values["ColorScheme"].as_str() {
            "auto" => macos::system_light(),
            "light" => true,
            _ => false,
        }
    }

    fn layout(&self) -> Layout {
        Layout::parse(&self.values[toolbar::LAYOUT_KEY])
    }

    fn changes(&self, skip: bool) -> BTreeMap<&'static str, String> {
        let mut changes = BTreeMap::from([(COMPLETE, "true".to_owned())]);
        if !skip {
            for key in [
                "ColorScheme",
                "InterfaceStyle",
                "LightTheme",
                "DarkTheme",
                toolbar::LAYOUT_KEY,
            ] {
                changes.insert(key, self.values[key].clone());
            }
            let theme = if self.values["ColorScheme"] == "auto" {
                "system".to_owned()
            } else {
                self.values[schemes::mode_key(self.light())].clone()
            };
            changes.insert("Theme", theme);
        }
        changes
    }
}

impl Workspace {
    pub(super) fn begin_first_run(
        &mut self,
        store: &WorkspaceStore,
        data: &Path,
        cx: &mut Context<Self>,
    ) {
        match Onboarding::first_run(store, data) {
            Ok(flow) => self.onboarding = flow,
            Err(error) => self.pending_errors.push_back(error.to_string()),
        }
        cx.notify();
    }

    pub(super) fn open_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.opening_preferences || self.busy || self.dialog.is_some() {
            return;
        }
        let environment = self.environment_preferences.is_some();
        if let Some(handle) = self
            .environment_preferences
            .take()
            .or_else(|| self.preferences.take())
        {
            let home = self.home;
            cx.defer(move |cx| {
                let closed = handle.update(cx, |prefs, window, cx| {
                    if !prefs.try_close(window, cx) {
                        window.activate_window();
                        return false;
                    }
                    window.remove_window();
                    true
                });
                let _ = home.update(cx, |workspace, window, cx| {
                    if matches!(closed, Ok(false)) {
                        if environment {
                            workspace.environment_preferences = Some(handle);
                        } else {
                            workspace.preferences = Some(handle);
                        }
                    } else {
                        workspace.open_onboarding(window, cx);
                    }
                });
            });
            return;
        }
        let Some(store) = self.launcher.as_ref() else {
            return;
        };
        let config = match store.read_preferences() {
            Ok(config) => config,
            Err(error) => {
                self.report_error(error.to_string(), cx);
                return;
            }
        };
        self.onboarding = Some(Onboarding::new(store, config, false));
        self.publish_launcher_focus();
        self.publish_game_layout(false);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn onboarding_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(flow) = &mut self.onboarding else {
            return;
        };
        if flow.appearance {
            self.finish_onboarding(false, window, cx);
        } else {
            flow.appearance = true;
            flow.transition = Some(Instant::now());
            window.focus(&self.focus, cx);
            self.preview_onboarding(cx);
        }
    }

    fn preview_onboarding(&mut self, cx: &mut Context<Self>) {
        let (Some(flow), Some(store)) = (&mut self.onboarding, &self.launcher) else {
            return;
        };
        flow.themes.load(store, &flow.values);
        preferences::apply_theme(&flow.config, &store.data.join("themes"), &flow.values, cx);
        cx.notify();
    }

    fn finish_onboarding(&mut self, skip: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(flow), Some(store)) = (&mut self.onboarding, &self.launcher) else {
            return;
        };
        let changes = flow.changes(skip);
        if let Err(error) = client::save_global_preferences(store, &changes) {
            flow.error = Some(format!("Couldn’t save your preferences. {error}"));
            cx.notify();
            return;
        }
        preferences::apply_appearance(store, cx);
        if !skip {
            let layout = flow.layout();
            self.set_toolbar_preferences(
                toolbar::Preferences {
                    layout,
                    ..self.toolbar
                },
                cx,
            );
        }
        self.onboarding = None;
        if !self.sheep.pending_launches.is_empty() {
            self.discover_sheep(cx);
        }
        self.handle_resource_open(cx);
        window.focus(&self.focus, cx);
        self.publish_game_layout(false);
        cx.notify();
    }

    fn onboarding_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(flow) = &mut self.onboarding {
            flow.appearance = false;
            flow.transition = Some(Instant::now());
            flow.error = None;
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    pub(super) fn render_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        let flow = self.onboarding.as_ref().expect("onboarding is open");
        theme::sync_appearance(window.appearance());
        let background = theme::launcher_background();
        if self.window_background != Some(background) {
            window.set_background_appearance(background);
            self.window_background = Some(background);
        }
        if let Some(glass) = theme::glass_effect() {
            macos::adjust_glass(glass.blur, glass.saturation, glass.brightness);
        }
        let appearance = flow.appearance;
        let layout = flow.layout();
        let light = theme::light_mode();
        let transition = flow
            .transition
            .filter(|_| !cx.reduce_motion())
            .map_or(1., |start| start.elapsed().as_secs_f32());
        let fade = |index: usize| {
            let t = ((transition - index as f32 * 0.045) / 0.22).clamp(0., 1.);
            1. - (1. - t).powi(3)
        };
        if fade(if appearance { 5 } else { 4 }) < 1. {
            window.request_animation_frame();
        }
        let heading = if appearance {
            "Customize Sheep Launcher"
        } else {
            TITLE
        };
        let description = if appearance {
            "Choose a color scheme, interface style, toolbar layout, and theme."
        } else {
            "Make Sheep Launcher your own. Choose how it looks and where your tabs appear."
        };
        let logo_size = if appearance { 56. } else { 144. };
        let mut page = div()
            .flex()
            .flex_col()
            .items_center()
            .flex_none()
            .w_full()
            .max_w(px(if appearance { 490. } else { 560. }))
            .gap_3()
            .child(
                div()
                    .opacity(fade(0))
                    .child(icons::onboarding_logo(px(logo_size), light)),
            )
            .child(
                div()
                    .opacity(fade(1))
                    .text_center()
                    .text_size(px(if appearance { 23. } else { 30. }))
                    .font_weight(FontWeight::BOLD)
                    .child(translate(heading)),
            )
            .child(
                div()
                    .opacity(fade(2))
                    .max_w(px(390.))
                    .text_center()
                    .text_size(px(14.))
                    .text_color(color("window.mutedText"))
                    .child(translate(description)),
            );
        if appearance {
            page = page
                .child(appearance_options(flow, window, cx).opacity(fade(3)))
                .child(div().w_full().opacity(fade(4)).child(flow.themes.picker(
                    flow.light(),
                    cx,
                    |this, id, cx| {
                        let Some(flow) = &mut this.onboarding else {
                            return;
                        };
                        flow.values
                            .insert(schemes::mode_key(flow.light()), id.to_owned());
                        flow.error = None;
                        this.preview_onboarding(cx);
                    },
                )));
        }
        let next = view::workspace_button_action(
            div()
                .id("onboarding-continue")
                .accessibility_id("onboarding-continue")
                .role(Role::Button)
                .aria_label(translate("Continue"))
                .flex()
                .items_center()
                .gap_2()
                .rounded_full()
                .h(px(34.))
                .px_4()
                .border_1()
                .border_color(color("window.accent"))
                .bg(color("window.accent"))
                .text_color(color("controls.primaryText"))
                .font_weight(FontWeight::SEMIBOLD)
                .hover(|b| b.bg(color("controls.primaryHover")))
                .child(translate("Continue"))
                .child(icons::inherited_glyph("chevron-right").size(px(15.))),
            cx,
            Self::onboarding_next,
        );
        let back = || {
            view::workspace_button_action(
                div()
                    .id("onboarding-back")
                    .accessibility_id("onboarding-back")
                    .role(Role::Button)
                    .aria_label(translate("Back"))
                    .size(px(34.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(color("window.control"))
                    .text_color(color("window.accent"))
                    .hover(|b| b.bg(color("window.hover")))
                    .child(icons::inherited_glyph("chevron-left").size(px(16.))),
                cx,
                Self::onboarding_back,
            )
        };
        page = page
            .child(
                div()
                    .flex()
                    .gap_2()
                    .mt_2()
                    .opacity(fade(if appearance { 5 } else { 3 }))
                    .when(appearance, |row| row.child(back()))
                    .child(next),
            )
            .when(!appearance, |page| {
                page.child(view::workspace_button_action(
                    div()
                        .id("onboarding-skip")
                        .opacity(fade(4))
                        .accessibility_id("onboarding-skip")
                        .role(Role::Button)
                        .aria_label(translate("Skip for now"))
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .text_size(px(13.))
                        .text_color(color("window.accent"))
                        .hover(|b| b.bg(color("window.hover")))
                        .child(translate("Skip for now")),
                    cx,
                    |this, window, cx| this.finish_onboarding(true, window, cx),
                ))
            })
            .when_some(flow.error.as_ref(), |page, message| {
                page.child(
                    div()
                        .id("onboarding-error")
                        .accessibility_id("onboarding-error")
                        .role(Role::Alert)
                        .aria_label(message.clone())
                        .text_color(color("window.danger"))
                        .child(message.clone()),
                )
            });
        let controls = window
            .is_fullscreen()
            .then(|| view::window_controls_position(self.pane_appearance));
        let tab = view::tab_pill(true, 1.)
            .gap(px(view::TITLE_GAP))
            .when(layout.is_vertical(), |tab| tab.w_full())
            .child(icons::onboarding_logo(
                px(super::tab_icons::SIDE as f32),
                light,
            ))
            .child(div().min_w_0().truncate().child(translate("Welcome!")));
        let [edge, top] = super::panes::frame_insets(self.pane_appearance);
        let max_width = toolbar::max_side_width(window.viewport_size().width.into(), layout);
        let side_width = self.side_toolbar_width(layout, max_width);
        let side_top = self.pane_chrome_top_inset() + top;
        let compact = self.pane_appearance.style == super::pane_appearance::Style::Compact;
        let bottom_overlap = if compact {
            0.
        } else {
            view::BELOW_TAB_BAR_OVERLAP
        };

        let toolbar = div()
            .id("onboarding-toolbar")
            .accessibility_id("onboarding-toolbar")
            .role(Role::Toolbar)
            .aria_label(translate("Toolbar"))
            .flex()
            .flex_none()
            .map(|bar| match layout {
                Layout::Above => bar
                    .relative()
                    .items_center()
                    .h(px(super::TAB_BAR_HEIGHT))
                    .pt(px(view::top_bar_padding(self.pane_appearance)))
                    .pl(px(88. + edge))
                    .pr_3()
                    .when_some(controls, |bar, position| {
                        bar.child(view::fullscreen_window_controls(position))
                    })
                    .child(tab)
                    .child(view::window_drag_space()),
                Layout::Below => bar
                    .items_center()
                    .h(px(view::BELOW_TAB_BAR_HEIGHT))
                    .mt(px(-bottom_overlap))
                    .px(px(view::BELOW_TAB_BAR_OVERLAP))
                    .child(tab)
                    .child(view::window_drag_space()),
                Layout::Left | Layout::Right => {
                    let right = layout == Layout::Right;
                    bar.flex_col()
                        .w(px(side_width))
                        .gap_2()
                        .child(self.onboarding_side_header(right, side_width, controls))
                        .child(
                            self.side_tab_strip(side_width, right).child(
                                div()
                                    .w_full()
                                    .px(px(view::SIDE_TAB_PADDING + 1.))
                                    .child(tab),
                            ),
                        )
                }
            });
        let content = div()
            .id("onboarding")
            .accessibility_id("onboarding")
            .role(Role::Group)
            .aria_label(translate(heading))
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::launcher_color())
            .text_color(color("window.text"))
            .text_size(px(14.))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "escape") {
                    return;
                }
                if event.keystroke.key == "escape" {
                    if this.onboarding.as_ref().is_some_and(|flow| flow.appearance) {
                        this.onboarding_back(window, cx);
                    } else {
                        this.finish_onboarding(true, window, cx);
                    }
                } else if event.keystroke.key == "enter" {
                    this.onboarding_next(window, cx);
                } else if event.keystroke.key == "tab" {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                } else {
                    return;
                }
                window.prevent_default();
                cx.stop_propagation();
            }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .map(|body| match layout {
                        Layout::Above => body.flex_col(),
                        Layout::Below => body.flex_col_reverse(),
                        Layout::Left => body,
                        Layout::Right => body.flex_row_reverse(),
                    })
                    .relative()
                    .child(toolbar)
                    .child(
                        super::panes::pane_surface(
                            &super::Tab::Library(0),
                            false,
                            true,
                            self.pane_appearance,
                        )
                        .id("onboarding-page")
                        .accessibility_id("onboarding-page")
                        .role(Role::Group)
                        .aria_label(translate(heading))
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .mx(px(edge))
                        .mb(px(edge))
                        .mt(px(if layout == Layout::Above {
                            top
                        } else {
                            side_top
                        }))
                        .overflow_scroll()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .min_h_full()
                                .when(appearance, |body| body.min_w(px(464.)))
                                .p_4()
                                .child(page),
                        ),
                    )
                    .when(matches!(layout, Layout::Right | Layout::Below), |row| {
                        row.child(self.onboarding_window_chrome(controls))
                    }),
            );
        div().size_full().child(content)
    }
}

fn appearance_options(flow: &Onboarding, window: &mut Window, cx: &Context<Workspace>) -> Div {
    let mut card = shell::preferences_card().w_full().text_size(px(12.));
    for (title, key, options) in [
        ("Theme", "ColorScheme", appearance::SCHEMES),
        ("Interface", "InterfaceStyle", appearance::STYLES),
        ("Toolbar layout", toolbar::LAYOUT_KEY, appearance::LAYOUTS),
    ] {
        let control = appearance::segments(
            (title, key),
            &flow.values[key],
            options,
            flow.slides.get(key).copied(),
            window,
            cx,
            move |this, value, slide, cx| {
                let Some(flow) = &mut this.onboarding else {
                    return;
                };
                if let Some(slide) = slide {
                    flow.slides.insert(key, slide);
                }
                flow.values.insert(key, value.into());
                flow.error = None;
                this.preview_onboarding(cx);
            },
        );
        let row = appearance::row(title, key, control);
        card = card.child(if key == toolbar::LAYOUT_KEY {
            shell::card_row(true).child(row)
        } else {
            row
        });
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_resumes_until_finished_and_skip_discards_draft() {
        let root = tempfile::tempdir().unwrap();
        let store = WorkspaceStore::open_at(root.path().join("workspace")).unwrap();
        let data = root.path();
        let mut flow = Onboarding::first_run(&store, data).unwrap().unwrap();
        assert_eq!(flow.values["ColorScheme"], "auto");
        std::fs::write(data.join("sheeplauncher.cfg"), "").unwrap();
        assert!(Onboarding::first_run(&store, data).unwrap().is_some());
        flow.values.insert("ColorScheme", "light".into());
        flow.values.insert("ToolbarLayout", "right".into());
        assert_eq!(flow.changes(false)["Theme"], "bright");
        assert_eq!(flow.changes(false)["ToolbarLayout"], "right");
        client::save_global_preferences(&store, &flow.changes(true)).unwrap();
        assert_eq!(
            store.read_preferences().unwrap(),
            "OnboardingComplete=true\n"
        );
        assert!(Onboarding::first_run(&store, data).unwrap().is_none());
    }

    #[test]
    fn existing_installations_keep_their_settings() {
        let root = tempfile::tempdir().unwrap();
        let store = WorkspaceStore::open_at(root.path().join("workspace")).unwrap();
        let data = root.path();
        std::fs::write(data.join("sheeplauncher.cfg"), "").unwrap();
        assert!(Onboarding::first_run(&store, data).unwrap().is_none());
        std::fs::remove_file(data.join("sheeplauncher.cfg")).unwrap();
        client::save_global_preferences(&store, &BTreeMap::from([("Theme", "dark".into())]))
            .unwrap();
        assert!(Onboarding::first_run(&store, data).unwrap().is_none());
    }
}

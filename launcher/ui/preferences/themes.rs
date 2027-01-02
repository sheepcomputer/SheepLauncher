use super::schemes::{self, default_id, mode_key};
use crate::workspace::{preferences::shell, scrollbar};
use std::{collections::BTreeMap, path::PathBuf};

use gpui::{
    AnyElement, Context, Div, FontWeight, PathPromptOptions, PromptLevel, Role, ScrollHandle,
    SharedString, Stateful, Window, div, prelude::*, px,
};

use super::{
    DEFAULT_ACCENT_COLOR, DEFAULT_THEME, Preferences, apply_appearance, custom_theme, translate,
};
use crate::{
    platform,
    workspace::{editor, theme, view::context_menu},
};
use custom_theme::Kind as ThemeKind;

#[derive(Default)]
pub(in crate::workspace) struct ColorThemeCache {
    loaded: bool,
    strips: [Strip; 2],
}

#[derive(Default)]
struct Strip {
    scroll: ScrollHandle,
    selected: String,
    items: Vec<ThemeSample>,
}

struct ThemeSample {
    id: String,
    name: SharedString,
    caption: Option<&'static str>,
    group: &'static str,
    colors: theme::Resolved,
}

impl Strip {
    fn load(&mut self, light: bool, installed: &BTreeMap<String, custom_theme::Definition>) {
        self.items.clear();
        self.selected.clear();
        self.items.push(ThemeSample {
            id: default_id(light).to_owned(),
            name: translate(if light { "Merino Light" } else { "Merino Dark" }),
            caption: None,
            group: "Default",
            colors: schemes::DEFAULT_PRESETS[light as usize].sample(),
        });
        const FAMILIES: [&str; 6] = [
            "Catppuccin",
            "Tokyo Night",
            "Rosé Pine",
            "Gruvbox",
            "Solarized",
            "Nord",
        ];
        let mut presets = Vec::new();
        for preset in schemes::PRESETS.iter().filter(|p| p.light == light) {
            let family = FAMILIES.iter().position(|&family| {
                preset.name == family
                    || preset
                        .name
                        .strip_prefix(family)
                        .is_some_and(|s| s.starts_with(' '))
            });
            presets.push((family.unwrap_or(FAMILIES.len()), preset));
        }
        presets.sort_by_key(|&(index, preset)| {
            (index, (index == FAMILIES.len()).then_some(preset.name))
        });
        let mut previous = None;
        for (index, preset) in presets {
            let family = FAMILIES.get(index).copied().unwrap_or("Built-in");
            let caption = match preset.name {
                "Tokyo Night" => Some("Night"),
                "Rosé Pine" => Some("Main"),
                name => name.strip_prefix(family).and_then(|s| s.strip_prefix(' ')),
            };
            self.items.push(ThemeSample {
                id: preset.id.to_owned(),
                name: preset.name.into(),
                caption,
                group: if previous == Some(index) { "" } else { family },
                colors: preset.sample(),
            });
            previous = Some(index);
        }
        for (i, (id, d)) in installed
            .iter()
            .filter(|(_, d)| schemes::is_light(d) == light)
            .enumerate()
        {
            let name = d
                .name
                .as_deref()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(id);
            self.items.push(ThemeSample {
                id: id.clone(),
                name: name.to_owned().into(),
                caption: None,
                group: if i == 0 { "Custom" } else { "" },
                colors: theme::resolve(&d.palette(), &d.launcher, light),
            });
        }
    }
}

#[derive(Clone, Copy)]
enum ThemeAction {
    Import,
    OpenFolder,
    OpenSelected,
    Edit,
    Duplicate,
    Export,
    Remove,
    Reload,
    ResetColors,
    ResetIcons,
}

impl ThemeAction {
    fn label(self) -> &'static str {
        match self {
            Self::Import => "Import Theme…",
            Self::OpenFolder => "Open Themes Folder",
            Self::OpenSelected => "Open Selected Theme Folder",
            Self::Edit => "Edit Theme…",
            Self::Duplicate => "Duplicate Theme",
            Self::Export => "Export Theme…",
            Self::Remove => "Remove Theme…",
            Self::Reload => "Reload Theme",
            Self::ResetColors => "Reset Color Theme and Accent",
            Self::ResetIcons => "Reset Icon Theme",
        }
    }
}

fn palette_preview(colors: &theme::Resolved) -> Div {
    let ink = colors.color("window.text");
    let paper = colors.preset_color("preview.background", "window.background");
    let accent = colors.color("window.accent");
    let swatches = colors.ansi().unwrap_or_else(|| {
        [
            ink,
            colors.color("window.danger"),
            colors.color("window.success"),
            colors.color("window.warning"),
            accent,
            colors.color("controls.link"),
            colors.color("window.mutedText"),
            colors.color("window.control"),
        ]
    });
    div()
        .size_full()
        .flex()
        .flex_col()
        .justify_between()
        .rounded(px(14.))
        .border_1()
        .border_color(paper.alpha(1.).blend(ink.opacity(0.34)))
        .bg(paper.alpha(1.))
        .text_color(ink)
        .pt_2()
        .pb(px(6.))
        .child(
            div()
                .px(px(10.))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(19.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Aa"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .rounded(px(4.))
                                .px_1()
                                .bg(colors.preset_color("preview.selection", "window.selection"))
                                .text_color(
                                    colors.preset_color("preview.selectedText", "window.text"),
                                )
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(14.))
                                .child("~/"),
                        )
                        .child(
                            div()
                                .w(px(12.))
                                .h(px(22.))
                                .rounded(px(4.))
                                .bg(accent)
                                .flex()
                                .justify_center()
                                .items_end()
                                .pb(px(2.))
                                .child(div().h(px(1.5)).w(px(7.)).rounded_full().bg(paper)),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .children(swatches.into_iter().rev().enumerate().map(|(i, color)| {
                    div()
                        .flex_none()
                        .size(px(18.))
                        .rounded_full()
                        .border_2()
                        .border_color(paper)
                        .bg(color)
                        .when(i > 0, |dot| dot.mr(px(-6.)))
                }))
                .flex_row_reverse(),
        )
}

impl ColorThemeCache {
    pub(in crate::workspace) fn picker<T: 'static>(
        &self,
        light: bool,
        cx: &Context<T>,
        activate: impl Fn(&mut T, &str, &mut Context<T>) + Clone + 'static,
    ) -> Div {
        let state = &self.strips[light as usize];
        let mode = if light { "Light Mode" } else { "Dark Mode" };
        let cards = scrollbar::Axis::Horizontal
            .region(("theme-strip", light as usize), &state.scroll)
            .accessibility_id(if light {
                "light-theme-options"
            } else {
                "dark-theme-options"
            })
            .role(Role::ListBox)
            .aria_label(translate(mode));
        shell::picker_panel(
            &state.scroll,
            if light { "light-themes" } else { "dark-themes" },
            cards,
            state
                .items
                .iter()
                .map(|item| theme_card(item, item.id == state.selected, cx, activate.clone())),
        )
    }
}

fn theme_card<T: 'static>(
    sample: &ThemeSample,
    selected: bool,
    cx: &Context<T>,
    activate: impl Fn(&mut T, &str, &mut Context<T>) + Clone + 'static,
) -> Stateful<Div> {
    let id = sample.id.clone();
    let name = sample.name.clone();
    let caption = sample
        .caption
        .map(SharedString::from)
        .unwrap_or_else(|| name.clone());
    let group = sample.group;
    let colors = &sample.colors;
    let ring = if selected {
        colors.color("window.accent")
    } else {
        gpui::transparent_black().into()
    };
    let divider = !group.is_empty() && group != "Default";
    let card_id = SharedString::from(format!("theme-card/{id}"));
    let keyboard = activate.clone();
    let keyboard_id = id.clone();
    let card = div()
        .id(card_id.clone())
        .accessibility_id(card_id.clone())
        .role(Role::ListBoxOption)
        .aria_label(name.clone())
        .aria_selected(selected)
        .focusable()
        .tab_stop(true)
        .cursor_pointer()
        .flex_none()
        .flex()
        .flex_col()
        .min_w_0()
        .rounded_md()
        .when(divider, |d| d.ml_2())
        .focus_visible(|card| card.bg(theme::color("window.selection")))
        .on_key_down(
            cx.listener(move |owner, event: &gpui::KeyDownEvent, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    if !event.is_held {
                        keyboard(owner, &keyboard_id, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }),
        )
        .child(shell::picker_heading(translate(group)))
        .child(
            shell::picker_preview(120., ring)
                .when(divider, |d| d.child(shell::picker_divider()))
                .child(palette_preview(colors)),
        )
        .child(shell::picker_caption(caption, selected).w(px(120.)));
    shell::action(card, card_id, true, cx, move |p, _, cx| {
        activate(p, &id, cx)
    })
}

impl ColorThemeCache {
    pub(in crate::workspace) fn load(
        &mut self,
        store: &crate::client::WorkspaceStore,
        values: &super::super::Edits,
    ) {
        if !self.loaded {
            let installed =
                custom_theme::installed_colors(&store.data.join(ThemeKind::Colors.directory()));
            for light in [false, true] {
                self.strips[light as usize].load(light, &installed);
            }
            self.loaded = true;
        }
        for light in [false, true] {
            let strip = &mut self.strips[light as usize];
            let id = &values[mode_key(light)];
            let index = strip
                .items
                .iter()
                .position(|item| item.id == *id)
                .unwrap_or(0);
            if strip.selected != strip.items[index].id {
                strip.selected.clone_from(&strip.items[index].id);
                strip
                    .scroll
                    .scroll_to_item(index + shell::PICKER_FIRST_ITEM);
            }
        }
    }
}

impl Preferences {
    pub(in crate::workspace::preferences) fn load_theme_gallery(&mut self) {
        self.color_themes.load(&self.launcher, &self.values);
    }

    pub(in crate::workspace::preferences) fn invalidate_theme_gallery(&mut self) {
        self.color_themes.loaded = false;
        self.icon_gallery.invalidate();
    }

    pub(in crate::workspace::preferences) fn theme_gallery(
        &self,
        light: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mode = if light { "Light Mode" } else { "Dark Mode" };
        let header = div()
            .flex()
            .items_center()
            .gap_1()
            .child(editor::section_title(mode))
            .child(shell::action(
                div()
                    .id(("new-theme", light as usize))
                    .role(Role::Button)
                    .aria_label(translate(if light {
                        "New light theme"
                    } else {
                        "New dark theme"
                    }))
                    .ml_auto()
                    .flex()
                    .gap_1()
                    .items_center()
                    .cursor_pointer()
                    .focusable()
                    .tab_stop(true)
                    .text_color(theme::color("window.accent"))
                    .rounded_md()
                    .focus_visible(|d| d.bg(theme::color("window.selection")))
                    .hover(|d| d.opacity(0.78))
                    .child(
                        div()
                            .size(px(12.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_1()
                            .border_color(theme::color("window.accent"))
                            .text_size(px(11.))
                            .child("+"),
                    )
                    .child(translate("New")),
                if light {
                    "new-light-theme"
                } else {
                    "new-dark-theme"
                },
                true,
                cx,
                move |p, _, cx| p.new_theme_editor(light, cx),
            ));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .min_w_0()
            .child(header)
            .child(
                self.color_themes
                    .picker(light, cx, move |p, id, cx| p.choose_theme(light, id, cx)),
            )
            .into_any_element()
    }

    pub(in crate::workspace::preferences) fn theme_tools(&self, cx: &Context<Self>) -> AnyElement {
        let selected = self.active_theme(cx);
        let has_built_in =
            matches!(selected.as_str(), "bright" | "dark") || schemes::preset(&selected).is_some();
        let has_custom = !has_built_in
            && self.color_themes.strips[self.light_mode(cx) as usize]
                .items
                .iter()
                .any(|item| item.id == selected);
        shell::preferences_card()
            .child(
                div()
                    .py_3()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(140.))
                            .text_color(theme::color("controls.secondary"))
                            .child(translate("Drop a theme ZIP here or choose a file.")),
                    )
                    .child(self.theme_button(
                        "import-theme",
                        ThemeKind::Colors,
                        ThemeAction::Import,
                        true,
                        cx,
                    )),
            )
            .child(
                shell::card_row(true).child(
                    shell::setting_row().child(translate("Active theme")).child(
                        div()
                            .flex()
                            .gap_2()
                            .child(self.theme_button(
                                "edit-theme",
                                ThemeKind::Colors,
                                ThemeAction::Edit,
                                has_custom || has_built_in,
                                cx,
                            ))
                            .child(self.color_theme_menu(
                                vec![
                                    (ThemeAction::Duplicate, has_custom || has_built_in),
                                    (ThemeAction::Export, has_custom),
                                    (ThemeAction::Remove, has_custom),
                                    (ThemeAction::OpenFolder, true),
                                    (ThemeAction::OpenSelected, has_custom),
                                    (ThemeAction::Reload, has_custom),
                                    (ThemeAction::ResetColors, true),
                                ],
                                cx,
                            )),
                    ),
                ),
            )
            .into_any_element()
    }

    fn icon_theme_actions(&self, cx: &Context<Self>) -> [(&'static str, ThemeAction, bool); 7] {
        let custom = self
            .icon_gallery
            .is_custom(&self.get(ThemeKind::Icons.key(), cx));
        [
            ("import", ThemeAction::Import, true),
            ("folder", ThemeAction::OpenFolder, true),
            ("viewfolder", ThemeAction::OpenSelected, custom),
            ("export", ThemeAction::Export, custom),
            ("delete", ThemeAction::Remove, custom),
            ("refresh", ThemeAction::Reload, custom),
            ("undo-2", ThemeAction::ResetIcons, true),
        ]
    }

    fn close_icon_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.icon_menu_trigger, cx);
        self.open_choice = None;
        self.highlighted_choice = None;
        cx.notify();
    }

    pub(in crate::workspace::preferences) fn icon_menu_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let actions = self.icon_theme_actions(cx);
        let enabled: Vec<_> = actions
            .iter()
            .enumerate()
            .filter_map(|(index, action)| action.2.then_some(index))
            .collect();
        let current = enabled
            .iter()
            .position(|index| Some(*index) == self.highlighted_choice)
            .unwrap_or(0);
        let count = enabled.len();
        let next = match event.keystroke.key.as_str() {
            "escape" => {
                self.close_icon_menu(window, cx);
                None
            }
            "enter" | "space" => {
                self.close_icon_menu(window, cx);
                self.theme_action(ThemeKind::Icons, actions[enabled[current]].1, window, cx);
                None
            }
            "up" => Some((current + count - 1) % count),
            "down" => Some((current + 1) % count),
            "home" => Some(0),
            "end" => Some(count - 1),
            "tab" => {
                self.close_icon_menu(window, cx);
                return;
            }
            _ => return,
        };
        if let Some(index) = next {
            window.focus(&self.icon_menu_rows[enabled[index]], cx);
            self.highlighted_choice = Some(enabled[index]);
            cx.notify();
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    pub(in crate::workspace::preferences) fn icon_theme_menu(&self, cx: &Context<Self>) -> Div {
        let id = "icon-theme-more";
        let open = self.open_choice == Some(id);
        let trigger = editor::button(id, "", true)
            .aria_label(translate("More"))
            .track_focus(&self.icon_menu_trigger)
            .aria_expanded(open)
            .size(px(29.))
            .px_0()
            .rounded_full()
            .child(crate::icons::inherited_glyph("more").size(px(16.)));
        let trigger = shell::action(trigger, id, true, cx, move |this, window, cx| {
            window.focus(&this.icon_menu_rows[0], cx);
            this.open_choice = Some(id);
            this.highlighted_choice = Some(0);
            cx.notify();
        });
        div().relative().child(trigger).when(open, |container| {
            let mut popup = context_menu::surface(
                "icon-theme-menu",
                "icon-theme-menu",
                translate("Icon Themes"),
                228.,
            )
            .text_color(theme::color("window.text"))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                this.close_icon_menu(window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }));
            for (index, (symbol, action, enabled)) in
                self.icon_theme_actions(cx).into_iter().enumerate()
            {
                let id = format!("icon-theme-menu/{symbol}");
                let label = translate(action.label());
                let row = context_menu::row(id.clone(), label.clone(), enabled)
                    .track_focus(&self.icon_menu_rows[index])
                    .tab_stop(false)
                    .aria_selected(self.highlighted_choice == Some(index))
                    .when(self.highlighted_choice == Some(index), |row| {
                        row.bg(theme::color("controls.controlHover"))
                    })
                    .child(crate::icons::inherited_glyph(symbol).size(px(14.)))
                    .child(div().flex_1().truncate().child(label))
                    .when(enabled, |row| {
                        row.on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                            if *hovered && !window.last_input_was_keyboard() {
                                window.focus(&this.icon_menu_rows[index], cx);
                                this.highlighted_choice = Some(index);
                                cx.notify();
                            }
                        }))
                    });
                popup = popup.child(shell::action(
                    row,
                    id,
                    enabled,
                    cx,
                    move |this, window, cx| {
                        this.close_icon_menu(window, cx);
                        this.theme_action(ThemeKind::Icons, action, window, cx);
                    },
                ));
            }
            container.child(
                div().absolute().right_0().top(gpui::relative(1.)).child(
                    gpui::deferred(
                        gpui::anchored()
                            .offset(gpui::point(px(0.), px(4.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(popup),
                    )
                    .with_priority(2),
                ),
            )
        })
    }

    fn theme_button(
        &self,
        id: &'static str,
        kind: ThemeKind,
        action: ThemeAction,
        enabled: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        shell::action(
            editor::button(id, action.label(), enabled),
            id,
            enabled,
            cx,
            move |this, window, cx| this.theme_action(kind, action, window, cx),
        )
    }

    fn color_theme_menu(
        &self,
        actions: Vec<(ThemeAction, bool)>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id = "theme-more";
        let button = editor::button(id, "More", true);
        context_menu::trigger(
            button,
            id,
            true,
            self.popup_menu.is_some(),
            cx,
            move |this, at, window, cx| {
                let items = actions
                    .iter()
                    .map(|&(action, enabled)| {
                        let symbol = match action {
                            ThemeAction::Duplicate => "copy",
                            ThemeAction::Export => "export",
                            ThemeAction::Remove => "delete",
                            ThemeAction::OpenFolder => "folder",
                            ThemeAction::OpenSelected => "viewfolder",
                            ThemeAction::Reload => "refresh",
                            ThemeAction::ResetColors => "undo-2",
                            _ => "appearance",
                        };
                        context_menu::Item::new(symbol, translate(action.label()), symbol, enabled)
                    })
                    .collect();
                let actions = actions.clone();
                this.popup_menu = context_menu::Popup::open(
                    "color-theme-menu",
                    translate("More"),
                    at,
                    items,
                    window,
                    cx,
                    move |this, index, window, cx| {
                        this.theme_action(ThemeKind::Colors, actions[index].0, window, cx);
                    },
                );
            },
        )
    }

    pub(in crate::workspace::preferences) fn drop_theme(
        &mut self,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) {
        let [source] = paths else {
            self.operation_error = Some(translate("Drop one theme ZIP at a time.").to_string());
            cx.notify();
            return;
        };
        let source = source.clone();
        let root = self.launcher.data.clone();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let kind = custom_theme::classify(&source)?;
                    let id = custom_theme::import(&root.join(kind.directory()), &source, kind)?;
                    Ok::<_, std::io::Error>((kind, id))
                })
                .await;
            let _ = weak.update(cx, |this, cx| match result {
                Ok((kind, id)) => {
                    this.invalidate_theme_gallery();
                    this.set(kind.key(), &id, cx);
                }
                Err(error) => {
                    this.operation_error = Some(error.to_string());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn theme_action(
        &mut self,
        kind: ThemeKind,
        action: ThemeAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.launcher.data.join(kind.directory());
        let key = kind.key();
        let id = if kind == ThemeKind::Colors {
            self.active_theme(cx)
        } else {
            self.get(key, cx)
        };
        match action {
            ThemeAction::Import => {
                let reply = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: None,
                });
                cx.spawn(async move |weak, cx| {
                    let Ok(Ok(Some(paths))) = reply.await else {
                        return;
                    };
                    let Some(path) = paths.into_iter().next() else {
                        return;
                    };
                    let result = cx
                        .background_executor()
                        .spawn(async move { custom_theme::import(&root, &path, kind) })
                        .await;
                    let _ = weak.update(cx, |this, cx| match result {
                        Ok(id) => {
                            this.invalidate_theme_gallery();
                            this.set(key, &id, cx);
                        }
                        Err(error) => {
                            this.operation_error = Some(error.to_string());
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            ThemeAction::OpenFolder => self.open_launcher_folder(Ok(root), "themes", cx),
            ThemeAction::OpenSelected => self.open_launcher_folder(
                custom_theme::folder(&root, &id, kind),
                "selected theme",
                cx,
            ),
            ThemeAction::Edit => self.open_theme_editor(id, cx),
            ThemeAction::Duplicate => {
                let system_light = platform::system_light();
                cx.spawn(async move |weak, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { custom_theme::duplicate(&root, &id, system_light) })
                        .await;
                    let _ = weak.update(cx, |this, cx| match result {
                        Ok(id) => {
                            this.invalidate_theme_gallery();
                            this.set(key, &id, cx);
                        }
                        Err(error) => {
                            this.operation_error = Some(error.to_string());
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            ThemeAction::Export => {
                let name = format!("{id}.zip");
                let reply = cx.prompt_for_new_path(&root, Some(&name));
                cx.spawn(async move |weak, cx| {
                    let Ok(Ok(Some(path))) = reply.await else {
                        return;
                    };
                    let result = cx
                        .background_executor()
                        .spawn(async move { custom_theme::export(&root, &id, &path, kind) })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        this.operation_error = result.err().map(|error| error.to_string());
                        cx.notify();
                    });
                })
                .detach();
            }
            ThemeAction::Remove => {
                let title = translate("Remove this custom theme?");
                let message = translate("The theme will be moved to the workspace’s theme trash.");
                let cancel = translate("Cancel");
                let remove = translate("Remove");
                let reply = window.prompt(
                    PromptLevel::Warning,
                    &title,
                    Some(&message),
                    &[cancel.as_ref(), remove.as_ref()],
                    cx,
                );
                cx.spawn(async move |weak, cx| {
                    if reply.await != Ok(1) {
                        return;
                    }
                    let removed_id = id.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move { custom_theme::remove(&root, &id, kind) })
                        .await;
                    let _ = weak.update(cx, |this, cx| match result {
                        Ok(()) => {
                            this.invalidate_theme_gallery();
                            if kind == ThemeKind::Colors {
                                for light in [false, true] {
                                    if this.get(mode_key(light), cx) == removed_id {
                                        this.update_value(mode_key(light), default_id(light), cx);
                                    }
                                }
                                this.choose_scheme(&this.color_scheme(cx), cx);
                            } else if this.get(key, cx) == removed_id {
                                this.set(key, kind.default(), cx);
                            } else {
                                cx.notify();
                            }
                        }
                        Err(error) => {
                            this.operation_error = Some(error.to_string());
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            ThemeAction::Reload => {
                self.invalidate_theme_gallery();
                if kind == ThemeKind::Icons {
                    crate::icons::invalidate_theme_images(cx);
                }
                apply_appearance(&self.launcher, cx);
                self.operation_error = None;
                cx.notify();
            }
            ThemeAction::ResetColors => {
                self.update_value("AccentSource", "theme", cx);
                self.update_value("AccentColor", DEFAULT_ACCENT_COLOR, cx);
                self.update_value("LightTheme", "bright", cx);
                self.update_value("DarkTheme", DEFAULT_THEME, cx);
                self.choose_scheme("dark", cx);
            }
            ThemeAction::ResetIcons => self.set(key, kind.default(), cx),
        }
    }
}

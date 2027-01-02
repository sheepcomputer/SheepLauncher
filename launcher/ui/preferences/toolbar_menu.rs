use super::{
    Edits, Workspace, launcher, pane_appearance,
    toolbar::{self, Button},
    translate,
};
use crate::{
    client::save_global_preferences,
    icons::glyph,
    keybindings::TabCommand,
    platform::GameShortcut,
    workspace::{
        theme::color,
        view::{ToolbarAction, context_menu, disabled_control, workspace_action},
    },
};
use gpui::{
    AnyElement, Context, FocusHandle, KeyDownEvent, Pixels, Point, Role, SharedString, Window,
    deferred, div, prelude::*, px,
};

#[derive(Clone)]
enum Command {
    Account(String),
    ManageAccounts,
    Overflow(ToolbarAction),
    NewTab,
    Theme,
    Set(&'static str, &'static str),
    Toggle(Button),
}

pub(in crate::workspace) struct ToolbarMenu {
    position: Point<Pixels>,
    was_active: bool,
    previous: FocusHandle,
    focus: Vec<FocusHandle>,
    menu: Menu,
    path: Vec<usize>,
    hover: Option<(usize, gpui::Task<()>)>,
    scroll: Vec<gpui::ScrollHandle>,
}

struct MenuItem {
    label: SharedString,
    id: String,
    symbol: &'static str,
    face: Option<std::sync::Arc<gpui::RenderImage>>,
    parent: Option<usize>,
    checked: bool,
    enabled: bool,
    shortcut: bool,
    command: Option<Command>,
}

#[derive(Default)]
struct Menu {
    overflow: Option<&'static str>,
    rows: Vec<MenuItem>,
}

impl Menu {
    fn add(
        &mut self,
        parent: Option<usize>,
        label: &str,
        symbol: &'static str,
        command: Option<Command>,
        checked: bool,
    ) -> usize {
        let index = self.rows.len();
        let id = match &command {
            Some(Command::Theme) => "change-theme".into(),
            Some(Command::Set("TintWithTheme", _)) => "TintWithTheme".into(),
            Some(Command::Set(key, value)) => format!("{key}/{value}"),
            Some(Command::Toggle(button)) => button.spec().0.into(),
            _ => label.to_ascii_lowercase().replace(' ', "-"),
        };
        self.rows.push(MenuItem {
            label: if label.is_empty() {
                SharedString::default()
            } else {
                translate(label)
            },
            id: format!("toolbar-menu/{id}"),
            symbol,
            face: None,
            parent,
            enabled: true,
            shortcut: false,
            checked,
            command,
        });

        index
    }

    fn submenu(&mut self, parent: usize, label: &str) -> usize {
        self.add(Some(parent), label, "", None, false)
    }

    fn divider(&mut self, parent: Option<usize>) {
        self.add(parent, "", "", None, false);
    }

    fn choices(
        &mut self,
        parent: usize,
        key: &'static str,
        selected: &str,
        options: &[(&'static str, &str, &'static str)],
    ) {
        for &(value, label, icon) in options {
            self.add(
                Some(parent),
                label,
                icon,
                Some(Command::Set(key, value)),
                selected == value,
            );
        }
    }

    fn buttons(&mut self, parent: Option<usize>, items: &[Button], buttons: &toolbar::Buttons) {
        for &button in items {
            let (_, label, icon) = button.spec();
            self.add(
                parent,
                label,
                icon,
                Some(Command::Toggle(button)),
                buttons.visible(button),
            );
        }
    }
}

impl Workspace {
    pub(in crate::workspace) fn show_toolbar_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() || self.tab_drag.is_some() || self.palette.is_some() {
            return;
        }
        let Some(store) = self.workspace_store() else {
            return;
        };
        let config = match store.read_preferences() {
            Ok(config) => config,
            Err(e) => {
                self.report_error(e.to_string(), cx);
                return;
            }
        };
        let theme = launcher::theme_preferences(&config, &store.data.join("themes"));
        let panes: Edits = self.pane_appearance.values().into_iter().collect();
        let mut menu = Menu::default();
        let new = menu.add(None, "New Tab", "new-tab", Some(Command::NewTab), false);
        if self
            .settings
            .keybindings
            .binding(TabCommand::New)
            .is_some_and(|binding| {
                binding.gpui_binding() == if cfg!(windows) { "ctrl-t" } else { "cmd-t" }
            })
        {
            menu.rows[new].shortcut = true;
        }
        menu.divider(None);
        let view = menu.add(None, "Customize View", "appearance", None, false);
        menu.add(Some(view), "Change Theme…", "", Some(Command::Theme), false);
        menu.divider(Some(view));
        let scheme = menu.submenu(view, "Color Scheme");
        menu.choices(
            scheme,
            "ColorScheme",
            &theme["ColorScheme"],
            &[
                ("auto", "Auto", ""),
                ("light", "Light", ""),
                ("dark", "Dark", ""),
            ],
        );
        let layout = menu.submenu(view, "Toolbar Layout");
        menu.choices(
            layout,
            toolbar::LAYOUT_KEY,
            self.toolbar.layout.value(),
            &[
                ("above", "Above", "toolbar-above"),
                ("left", "Left", "sidebar-left"),
                ("right", "Right", "sidebar-toggle"),
                ("below", "Below", "toolbar-below"),
            ],
        );
        menu.divider(Some(layout));
        menu.choices(
            layout,
            toolbar::BEHAVIOR_KEY,
            self.toolbar.behavior.value(),
            &[("always", "Always Show", ""), ("hidden", "Hidden", "")],
        );
        let style = menu.submenu(view, "Pane Style");
        menu.choices(
            style,
            pane_appearance::STYLE,
            &panes[pane_appearance::STYLE],
            &[
                ("comfortable", "Comfortable", ""),
                ("compact", "Compact", ""),
            ],
        );
        menu.divider(Some(style));
        let headers = menu.submenu(style, "Pane Headers");
        menu.choices(
            headers,
            pane_appearance::HEADER_BEHAVIOR,
            &panes[pane_appearance::HEADER_BEHAVIOR],
            &[
                ("always", "Always Show", ""),
                ("hover", "Show on Hover", ""),
                ("never", "Hidden", ""),
            ],
        );
        let interface = menu.submenu(view, "Interface Style");
        menu.choices(
            interface,
            "InterfaceStyle",
            &theme["InterfaceStyle"],
            &[("classic", "Classic", ""), ("glass", "Glass", "")],
        );
        menu.divider(Some(interface));
        let tint = theme["TintWithTheme"] != "false";
        menu.add(
            Some(interface),
            "Tint with Theme",
            "",
            Some(Command::Set(
                "TintWithTheme",
                if tint { "false" } else { "true" },
            )),
            tint,
        );
        menu.divider(Some(view));
        let tabs = menu.submenu(view, "Tab Buttons");
        menu.buttons(Some(tabs), &Button::TAB, &self.toolbar_buttons);
        let buttons = menu.submenu(view, "Pane Buttons");
        menu.buttons(Some(buttons), &Button::PANE, &self.toolbar_buttons);
        self.present_toolbar_menu(at, menu, window, cx);
    }

    pub(in crate::workspace) fn show_pane_controls_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some()
            || self.tab_drag.is_some()
            || self.moving_pane.is_some()
            || self.floating_drag.is_some()
            || self.palette.is_some()
            || self.workspace_store().is_none()
        {
            return;
        }
        let mut menu = Menu::default();
        menu.buttons(None, &Button::PANE, &self.toolbar_buttons);
        self.present_toolbar_menu(at, menu, window, cx);
    }

    pub(in crate::workspace) fn show_account_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.toolbar_menu_blocked() || self.tab_drag.is_some() {
            return;
        }
        if !window.is_window_active() {
            window.activate_window();
        }
        let mut menu = Menu {
            overflow: Some("account-manager"),
            ..Menu::default()
        };
        let enabled = self.can_select_toolbar_account("");
        let active = self.active_account();
        for profile in self
            .profiles()
            .iter()
            .filter(|p| p.owns_minecraft || p.offline)
        {
            let index = menu.add(
                None,
                "",
                "",
                Some(Command::Account(profile.id.clone())),
                enabled && active.is_some_and(|a| a.id == profile.id),
            );
            let row = &mut menu.rows[index];
            row.id = format!("account-manager/profile/{index}");
            row.label = profile.name.clone().into();
            row.face = profile.face();
            row.enabled = self.can_select_toolbar_account(&profile.id);
        }
        let ask = menu.add(
            None,
            "Ask Each Time",
            "accounts",
            Some(Command::Account(String::new())),
            enabled && active.is_none(),
        );
        menu.rows[ask].id = "account-manager/ask".into();
        menu.rows[ask].enabled = enabled;
        let manage = menu.add(
            None,
            "Manage Accounts",
            "settings",
            Some(Command::ManageAccounts),
            false,
        );
        menu.rows[manage].id = "account-manager/manage".into();
        self.present_toolbar_menu(at, menu, window, cx);
    }

    pub(in crate::workspace) fn show_side_toolbar_overflow(
        &mut self,
        id: &'static str,
        actions: &[ToolbarAction],
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut menu = Menu {
            overflow: Some(id),
            ..Menu::default()
        };
        for &action in actions {
            let (key, label, icon, enabled) = match action {
                ToolbarAction::Shortcut(key, label, icon, shortcut) => {
                    let navigation =
                        matches!(shortcut, GameShortcut::PreviousTab | GameShortcut::NextTab);
                    (
                        key,
                        label,
                        icon,
                        !navigation || self.tabs.iter().nth(1).is_some(),
                    )
                }
                ToolbarAction::RightRail(visible) => (
                    "toggle-right-sidebar",
                    if visible {
                        "Hide Right Sidebar"
                    } else {
                        "Show Right Sidebar"
                    },
                    "sidebar-toggle",
                    true,
                ),
                ToolbarAction::RightSidebar => {
                    let (label, icon, enabled) = self.sidebar_toggle_info();
                    ("toggle-instance-sidebar", label, icon, enabled)
                }
            };
            let index = menu.add(None, label, icon, Some(Command::Overflow(action)), false);
            menu.rows[index].id = format!("{id}/{key}");
            menu.rows[index].enabled = enabled;
        }
        self.present_toolbar_menu(at, menu, window, cx);
    }

    fn present_toolbar_menu(
        &mut self,
        at: Point<Pixels>,
        menu: Menu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_toolbar_menu(window, cx);
        let previous = window.focused(cx).unwrap_or_else(|| self.focus.clone());
        let focus: Vec<_> = menu.rows.iter().map(|_| cx.focus_handle()).collect();
        let first = menu
            .rows
            .iter()
            .position(|row| row.enabled && !row.label.is_empty())
            .unwrap_or(0);
        window.focus(&focus[first], cx);
        self.toolbar_menu = Some(ToolbarMenu {
            position: at,
            was_active: window.is_window_active() || menu.overflow != Some("account-manager"),
            previous,
            focus,
            menu,
            path: Vec::new(),
            hover: None,
            scroll: (0..4).map(|_| gpui::ScrollHandle::new()).collect(),
        });
        self.publish_launcher_focus();
        cx.notify();
    }

    pub(in crate::workspace) fn dismiss_toolbar_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(menu) = self.toolbar_menu.take() {
            self.publish_launcher_focus();
            if menu.focused(window) {
                window.focus(&menu.previous, cx);
            }
            cx.notify();
        }
    }

    fn select_toolbar_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = &mut self.toolbar_menu else {
            return;
        };
        state.hover = None;
        if !state.menu.rows[index].enabled {
            return;
        }
        let Some(command) = state.menu.rows[index].command.clone() else {
            state.open(index);
            if let Some(first) = state.children(Some(index)).next() {
                state.reveal(first);
                window.focus(&state.focus[first], cx);
            }
            cx.notify();
            return;
        };
        self.dismiss_toolbar_menu(window, cx);
        match command {
            Command::Account(id) => self.select_toolbar_account(id, cx),
            Command::ManageAccounts => self.open_accounts(cx),
            Command::Overflow(ToolbarAction::Shortcut(_, _, _, shortcut)) => {
                self.handle_shortcut(shortcut, window, cx)
            }
            Command::Overflow(ToolbarAction::RightRail(visible)) => {
                self.toggle_toolbar_rail(visible, window, cx)
            }
            Command::Overflow(ToolbarAction::RightSidebar) => self.toggle_instance_sidebar(cx),
            Command::NewTab => self.handle_shortcut(GameShortcut::NewTab, window, cx),
            Command::Theme => self.open_preferences_page(Some(&launcher::APPEARANCE_SETTINGS), cx),
            Command::Set(key, value) => self.set_view_option(key, value, cx),
            Command::Toggle(button) => self.set_view_option(
                button.spec().0,
                if self.toolbar_buttons.visible(button) {
                    "false"
                } else {
                    "true"
                },
                cx,
            ),
        }
    }

    fn set_view_option(&mut self, key: &'static str, value: &str, cx: &mut Context<Self>) {
        let Some(store) = self.workspace_store().cloned() else {
            return;
        };
        let mut edits = Edits::from([(key, value.to_owned())]);
        if key == "ColorScheme" {
            let config = match store.read_preferences() {
                Ok(config) => config,
                Err(e) => {
                    self.report_error(e.to_string(), cx);
                    return;
                }
            };
            let theme = launcher::theme_preferences(&config, &store.data.join("themes"));
            for k in ["LightTheme", "DarkTheme"] {
                edits.insert(k, theme[k].clone());
            }
            edits.insert(
                "Theme",
                match value {
                    "light" => theme["LightTheme"].clone(),
                    "dark" => theme["DarkTheme"].clone(),
                    _ => "system".into(),
                },
            );
        }
        if let Err(e) = save_global_preferences(&store, &edits) {
            self.report_error(e.to_string(), cx);
            return;
        }
        if let Some(handle) = self.preferences {
            let _ = handle.update(cx, |prefs, _, cx| {
                for (&k, v) in &edits {
                    if prefs.initial.contains_key(k) {
                        prefs.initial.insert(k, v.clone());
                        prefs.update_value(k, v, cx);
                    }
                }
                prefs.appearance_slides.clear();
                cx.notify();
            });
        }
        if matches!(key, "ColorScheme" | "TintWithTheme" | "InterfaceStyle") {
            launcher::apply_appearance(&store, cx);
        } else {
            let config = match store.read_preferences() {
                Ok(config) => config,
                Err(e) => {
                    self.report_error(e.to_string(), cx);
                    return;
                }
            };
            if toolbar::is_key(key) {
                self.side_toolbar_open = None;
                self.set_toolbar_preferences(toolbar::Preferences::from_config(&config), cx);
            } else if pane_appearance::is_key(key) {
                self.set_pane_appearance(pane_appearance::Preferences::from_config(&config), cx);
            } else {
                self.toolbar_buttons = toolbar::Buttons::from_config(&config);
            }
        }
        cx.notify();
    }
}

impl ToolbarMenu {
    pub(in crate::workspace) fn lost_activation(&mut self, window: &Window) -> bool {
        if window.is_window_active() {
            self.was_active = true;
            return false;
        }
        self.was_active
    }

    pub(in crate::workspace) fn is_overflow(&self, id: &str) -> bool {
        self.menu.overflow == Some(id)
    }

    pub(in crate::workspace) fn focused(&self, window: &Window) -> bool {
        self.focus.iter().any(|f| f.is_focused(window))
    }

    fn horizontal(&self) -> bool {
        cfg!(windows) && self.is_overflow("right-toolbar-overflow")
    }

    fn reveal(&self, index: usize) {
        let parent = self.menu.rows[index].parent;
        let offset = self.menu.rows[..index]
            .iter()
            .filter(|row| row.parent == parent)
            .count();
        self.scroll[self.path.len()].scroll_to_item(offset);
    }

    fn children(&self, parent: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        self.menu
            .rows
            .iter()
            .enumerate()
            .filter_map(move |(i, row)| {
                (row.parent == parent && row.enabled && !row.label.is_empty()).then_some(i)
            })
    }

    fn open(&mut self, index: usize) {
        let row = &self.menu.rows[index];
        let depth = row
            .parent
            .and_then(|p| self.path.iter().position(|i| *i == p))
            .map_or(0, |i| i + 1);
        self.path.truncate(depth);
        if row.command.is_none() {
            self.path.push(index);
        }
    }
}

impl Workspace {
    fn toolbar_menu_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &mut self.toolbar_menu else {
            return;
        };
        let Some(i) = state.focus.iter().position(|f| f.is_focused(window)) else {
            return;
        };
        state.hover = None;
        let row = &state.menu.rows[i];
        let key = match event.keystroke.key.as_str() {
            "left" if state.horizontal() => "up",
            "right" if state.horizontal() => "down",
            key => key,
        };
        match key {
            "escape" => self.dismiss_toolbar_menu(window, cx),
            "left" => {
                if let Some(parent) = row.parent {
                    state.open(parent);
                    state.path.pop();
                    window.focus(&state.focus[parent], cx);
                    cx.notify();
                }
            }
            "right" | "enter" | "space" => {
                if key != "right" || row.command.is_none() {
                    self.select_toolbar_row(i, window, cx);
                }
            }
            "up" | "down" | "tab" | "home" | "end" => {
                let siblings: Vec<_> = state.children(row.parent).collect();
                let count = siblings.len();
                if count == 0 {
                    if state.horizontal() {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    return;
                }
                let current = siblings.iter().position(|index| *index == i).unwrap_or(0);
                let next = match key {
                    "home" => 0,
                    "end" => count - 1,
                    "up" => (current + count - 1) % count,
                    "tab" if event.keystroke.modifiers.shift => (current + count - 1) % count,
                    _ => (current + 1) % count,
                };
                let has_children = row.command.is_none();
                state.open(i);
                if has_children {
                    state.path.pop();
                }
                state.reveal(siblings[next]);
                window.focus(&state.focus[siblings[next]], cx);
                cx.notify();
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    pub(in crate::workspace) fn toolbar_context_menu(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.toolbar_menu.as_ref()?;
        let accounts = state.is_overflow("account-manager");
        let horizontal = state.horizontal();
        const ACTION_SIZE: f32 = 32.;
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let mut x = f32::from(state.position.x);
        let mut y = f32::from(state.position.y);
        let left = x > width / 2.;
        let mut overlay = div().absolute().inset_0().child(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                    this.dismiss_toolbar_menu(window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                })),
        );
        for (depth, parent) in std::iter::once(None)
            .chain(state.path.iter().copied().map(Some))
            .enumerate()
        {
            let label = parent.map_or_else(
                || {
                    translate(if accounts {
                        "Minecraft Accounts"
                    } else if state.menu.overflow.is_some() {
                        "More Toolbar Actions"
                    } else {
                        "Toolbar"
                    })
                },
                |p| state.menu.rows[p].label.clone(),
            );
            let id = parent.map_or_else(
                || {
                    state
                        .menu
                        .overflow
                        .map_or_else(|| "toolbar-menu".to_owned(), |id| format!("{id}/menu"))
                },
                |p| format!("{}/options", state.menu.rows[p].id),
            );
            let rows = state
                .menu
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.parent == parent);
            let w = if horizontal {
                10. + ACTION_SIZE * state.menu.rows.len() as f32
            } else if accounts {
                228.
            } else if depth < 2 && state.menu.overflow.is_none() {
                192.0_f32
            } else {
                226.0_f32
            }
            .min(width - 16.);
            let h = 10.
                + rows
                    .clone()
                    .map(|(_, r)| {
                        if r.label.is_empty() {
                            9.
                        } else {
                            context_menu::ROW_HEIGHT
                        }
                    })
                    .sum::<f32>();
            let h = if horizontal { 10. + ACTION_SIZE } else { h };
            if horizontal {
                x -= w / 2. - 11.;
                y += 4.;
            }
            if accounts {
                x -= w;
                if self.toolbar.layout != toolbar::Layout::Above {
                    y -= h;
                }
            }
            x = x.clamp(8., (width - w - 8.).max(8.));
            y = y.clamp(8., (height - h - 8.).max(8.));
            let mut popup = context_menu::surface(id.clone(), id, label, w)
                .when(horizontal, |menu| menu.flex_row())
                .text_color(color("window.text"))
                .absolute()
                .left(px(x))
                .top(px(y))
                .max_h(px(height - 16.))
                .overflow_y_scroll()
                .track_scroll(&state.scroll[depth])
                .on_key_down(cx.listener(Self::toolbar_menu_key));
            let mut offset = 0.;
            for (index, row) in rows {
                if row.label.is_empty() {
                    popup = popup.child(
                        div()
                            .flex_none()
                            .h(px(9.))
                            .px_2()
                            .flex()
                            .items_center()
                            .child(div().w_full().h(px(1.)).bg(color("window.border"))),
                    );
                    offset += 9.;
                    continue;
                }
                let expanded = state.path.get(depth) == Some(&index);
                if expanded {
                    y += offset + f32::from(state.scroll[depth].offset().y);
                }
                offset += context_menu::ROW_HEIGHT;
                let icon = |name| glyph(name, color("window.text").into()).size(px(14.));
                let item = if horizontal {
                    use crate::workspace::view::{IconLocation, icon_button};
                    let button = if row.enabled {
                        icon_button(
                            row.id.clone(),
                            row.label.clone(),
                            icon(row.symbol),
                            IconLocation::Pane,
                            cx,
                        )
                        .role(Role::MenuItem)
                        .focusable()
                        .tab_stop(true)
                    } else {
                        disabled_control(
                            context_menu::row(row.id.clone(), row.label.clone(), false)
                                .accessibility_id(row.id.clone())
                                .justify_center()
                                .child(icon(row.symbol)),
                        )
                    };
                    button
                        .size(px(ACTION_SIZE))
                        .track_focus(&state.focus[index])
                        .when_some(
                            match row.command {
                                Some(Command::Overflow(ToolbarAction::RightSidebar)) => {
                                    Some(self.sidebar_width() > 0.)
                                }
                                Some(Command::Overflow(ToolbarAction::RightRail(visible))) => {
                                    Some(visible)
                                }
                                _ => None,
                            },
                            |button, checked| {
                                button
                                    .role(Role::MenuItemCheckBox)
                                    .aria_toggled(if checked {
                                        gpui::Toggled::True
                                    } else {
                                        gpui::Toggled::False
                                    })
                            },
                        )
                        .when(
                            row.enabled && state.focus[index].is_focused(window),
                            |button| button.bg(color("controls.controlHover")),
                        )
                } else {
                    context_menu::row(row.id.clone(), row.label.clone(), row.enabled)
                        .accessibility_id(row.id.clone())
                        .track_focus(&state.focus[index])
                        .when(row.command.is_none(), |r| r.aria_expanded(expanded))
                        .when(
                            matches!(row.command, Some(Command::Set(..) | Command::Toggle(_))),
                            |r| {
                                r.role(Role::MenuItemCheckBox)
                                    .aria_toggled(if row.checked {
                                        gpui::Toggled::True
                                    } else {
                                        gpui::Toggled::False
                                    })
                                    .child(
                                        div()
                                            .size(px(14.))
                                            .when(row.checked, |d| d.child(icon("check"))),
                                    )
                            },
                        )
                        .when(matches!(row.command, Some(Command::Account(_))), |r| {
                            let avatar = row.face.clone().map_or_else(
                                || {
                                    icon(if row.symbol.is_empty() {
                                        "noaccount"
                                    } else {
                                        row.symbol
                                    })
                                },
                                |face| div().overflow_hidden().child(gpui::img(face).size_full()),
                            );
                            r.role(Role::MenuItemRadio)
                                .aria_toggled(if row.checked {
                                    gpui::Toggled::True
                                } else {
                                    gpui::Toggled::False
                                })
                                .child(avatar.size(px(14.)).rounded(px(3.)).flex_none())
                        })
                        .when(
                            expanded || (accounts && state.focus[index].is_focused(window)),
                            |r| r.bg(color("controls.controlHover")),
                        )
                        .when(
                            !row.symbol.is_empty()
                                && !matches!(row.command, Some(Command::Account(_))),
                            |r| r.child(icon(row.symbol)),
                        )
                        .child(div().flex_1().truncate().child(row.label.clone()))
                        .when(accounts && row.checked, |r| r.child(icon("check")))
                        .when(row.command.is_none(), |r| r.child(icon("chevron-right")))
                        .when(row.shortcut, |r| {
                            r.child(if cfg!(windows) { "Ctrl+T" } else { "⌘T" })
                        })
                        .when(!row.enabled, disabled_control)
                };
                if !row.enabled {
                    popup = popup.child(item);
                    continue;
                }
                let item = item.on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                    let Some(state) = &mut this.toolbar_menu else {
                        return;
                    };
                    if *hovered
                        || state
                            .hover
                            .as_ref()
                            .is_some_and(|(pending, _)| *pending == index)
                    {
                        state.hover = None;
                    }
                    if !*hovered || window.last_input_was_keyboard() {
                        return;
                    }
                    if state.path.len() > depth && !expanded {
                        let delay = cx
                            .background_executor()
                            .timer(std::time::Duration::from_millis(180));
                        state.hover = Some((
                            index,
                            cx.spawn_in(window, async move |this, cx| {
                                delay.await;
                                let _ = cx.update(|window, app| {
                                    this.update(app, |this, cx| {
                                        if let Some(state) = &mut this.toolbar_menu {
                                            state.open(index);
                                            window.focus(&state.focus[index], cx);
                                            cx.notify();
                                        }
                                    })
                                });
                            }),
                        ));
                    } else {
                        state.open(index);
                        window.focus(&state.focus[index], cx);
                        cx.notify();
                    }
                }));
                popup = popup.child(workspace_action(
                    item,
                    move |this, window, cx| this.select_toolbar_row(index, window, cx),
                    cx,
                ));
            }
            overlay = overlay.child(popup);
            let next = if depth == 0 { 192. } else { 226. };
            x = submenu_x(width, x, w, next, left);
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .child(deferred(overlay).with_priority(2))
                .into_any_element(),
        )
    }
}

fn submenu_x(width: f32, x: f32, parent: f32, child: f32, prefer_left: bool) -> f32 {
    let left = x - 8.;
    let right = width - x - parent - 8.;
    let open_left = if left.min(right) >= child {
        prefer_left
    } else {
        left > right
    };
    if open_left {
        (x - child).max(8.)
    } else {
        (x + parent).min(width - 8. - child)
    }
}

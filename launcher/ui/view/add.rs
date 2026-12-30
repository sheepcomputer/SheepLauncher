mod archive_import;
mod catalog;
mod custom;
mod ftb_app;
mod identity;
pub(in crate::workspace) use identity::{
    GroupEdit, GroupPicker, GroupPickerKind, identity_card, overview_identity_card,
};
pub(in crate::workspace) use layout::section;
mod layout;
mod notifications;
use super::*;
use crate::icons::monochrome_glyph;
use crate::workspace::creation::{
    CURSEFORGE_NOTICE, Creation, CreationRoot, FILTERS, INITIAL_PACK_VERSIONS, Project, SOURCES,
    Template, pack_sorts,
};
use crate::workspace::preferences::{shell, translate};
use crate::workspace::table;

const ROOT_MENU_WIDTH: f32 = 500.;

fn folder_label(root: &CreationRoot) -> SharedString {
    let name = if root.primary {
        translate("Default")
    } else {
        std::path::Path::new(&root.path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&root.path)
            .to_owned()
            .into()
    };
    format!("{name} ({})", root.path).into()
}

fn folder_content(label: SharedString) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            crate::icons::inherited_glyph("folder")
                .size(px(16.))
                .flex_none(),
        )
        .child(div().min_w_0().child(label))
}

impl Workspace {
    pub(in crate::workspace) fn creation_template_control(
        &self,
        state: &Creation,
        cx: &Context<Self>,
    ) -> Div {
        let id = "creation-use-template";
        let label = translate("Use instance template");
        let checked = matches!(state.template, Template::Ready(true));
        let enabled = matches!(state.template, Template::Ready(_)) && !self.busy;
        let toggle =
            shell::launcher_toggle(id, label.clone(), checked, enabled).accessibility_id(id);
        let toggle = if enabled {
            workspace_button_action(toggle, cx, |workspace, _, cx| {
                if let Some(Dialog::Add { creation, .. }) = workspace.creation_dialog_mut()
                    && let Template::Ready(checked) = &mut creation.template
                {
                    *checked = !*checked;
                    cx.notify();
                }
            })
        } else {
            let reason = match state.template {
                Template::Loading => "Checking the configured template…",
                Template::Unavailable => "The configured template is unavailable.",
                Template::Ready(_) => "Creating instance…",
            };
            disabled_control(toggle.aria_description(translate(reason)))
        };
        shell::setting_row().child(label).child(toggle)
    }

    pub(in crate::workspace) fn creation_root_control(
        &self,
        state: &Creation,
        cx: &Context<Self>,
    ) -> Div {
        let title = translate("Instance Folder");
        let roots = state.roots.as_deref().unwrap_or_default();
        let Some(root) = roots.get(state.selected_root) else {
            if self.creation_window.is_some() && state.roots.is_some() {
                return div();
            }
            let message = translate(if state.roots.is_some() {
                "No configured instance folder is available."
            } else {
                "Loading instance folders…"
            });
            return div().child(
                div()
                    .id("creation-root-status")
                    .accessibility_id("creation-root-status")
                    .role(Role::Status)
                    .aria_label(message.clone())
                    .child(message),
            );
        };
        let label = folder_label(root);
        let trigger = dropdown_trigger_content(
            "creation-root",
            title.clone(),
            label.clone(),
            state.choosing_root,
            folder_content(label),
        );
        let trigger = if self.busy {
            disabled_control(trigger.opacity(crate::workspace::theme::DISABLED_OPACITY))
        } else {
            workspace_button_action(trigger, cx, |this, _, cx| {
                if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                    creation.choosing_group = false;
                    creation.ftb_app.choosing_sort = false;
                    creation.choosing_root = !creation.choosing_root;
                    cx.notify();
                }
            })
        };
        let menu = state.choosing_root.then(|| {
            let rows = roots.iter().enumerate().map(|(index, root)| {
                let label = folder_label(root);
                let row = menu_choice_content(
                    format!("creation-root/{index}"),
                    label.clone(),
                    index == state.selected_root,
                    folder_content(label),
                )
                .min_h(px(30.))
                .py_0();
                workspace_button_action(row, cx, move |this, _, cx| {
                    if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                        creation.selected_root = index;
                        creation.choosing_root = false;
                        this.clear_creation_error();
                        cx.notify();
                    }
                })
            });
            let choices = div()
                .id("creation-root-choices")
                .accessibility_id("creation-root-choices")
                .role(Role::RadioGroup)
                .aria_label(translate("Instance Folder"))
                .flex()
                .flex_col()
                .gap_1()
                .when(
                    roots.len() > 2 || state.root_scroll.max_offset().y > px(0.),
                    |list| list.pr_3(),
                )
                .max_h(px(220.))
                .overflow_y_scroll()
                .track_scroll(&state.root_scroll)
                .children(rows);
            with_scrollbar("creation-root-scrollbar", &state.root_scroll, choices).flex_none()
        });
        let dropdown = dropdown_menu(trigger, menu, ROOT_MENU_WIDTH, cx, |this, cx| {
            if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                creation.choosing_root = false;
                cx.notify();
            }
        });
        shell::setting_row()
            .child(title)
            .child(dropdown.w(px(ROOT_MENU_WIDTH)))
    }
}

pub(in crate::workspace) fn dropdown_trigger(
    id: impl Into<SharedString>,
    title: SharedString,
    value: SharedString,
    open: bool,
) -> Stateful<Div> {
    dropdown_trigger_content(id, title, value.clone(), open, value)
}

pub(in crate::workspace) fn dropdown_trigger_content(
    id: impl Into<SharedString>,
    title: SharedString,
    value: SharedString,
    open: bool,
    contents: impl IntoElement,
) -> Stateful<Div> {
    let id = id.into();
    div()
        .id(id.clone())
        .accessibility_id(id)
        .role(Role::Button)
        .aria_label(title)
        .aria_description(value)
        .aria_expanded(open)
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .h(px(30.))
        .min_w_0()
        .px_2()
        .rounded(px(6.))
        .border_1()
        .border_color(color("window.border"))
        .bg(color("window.control"))
        .hover(|style| style.bg(color("controls.controlHover")))
        .child(div().min_w_0().truncate().child(contents))
        .child(
            glyph("chevron-down", color("window.mutedText").into())
                .size(px(12.))
                .flex_none(),
        )
}

pub(in crate::workspace) fn menu_choice(
    id: String,
    label: SharedString,
    selected: bool,
) -> Stateful<Div> {
    menu_choice_content(id, label.clone(), selected, div().truncate().child(label))
}

pub(in crate::workspace) fn menu_choice_content(
    id: String,
    label: SharedString,
    selected: bool,
    contents: impl IntoElement,
) -> Stateful<Div> {
    div()
        .id(id.clone())
        .accessibility_id(id)
        .role(Role::RadioButton)
        .aria_label(label.clone())
        .aria_toggled(toggled(selected))
        .flex()
        .items_center()
        .flex_none()
        .min_w_0()
        .gap_2()
        .px_2()
        .py_1()
        .rounded(px(6.))
        .border_1()
        .border_color(gpui::transparent_black())
        .when(selected, |s| {
            s.bg(color("sidebar.selection"))
                .font_weight(FontWeight::SEMIBOLD)
        })
        .when(!selected, |s| s.hover(|s| s.bg(color("window.hover"))))
        .child(div().flex_1().min_w_0().child(contents))
        .child(div().size(px(14.)).flex_none().when(selected, |d| {
            d.child(glyph("check", color("window.text").into()).size_full())
        }))
}

pub(in crate::workspace) fn dropdown_menu<V: 'static>(
    trigger: impl IntoElement,
    menu: Option<Div>,
    width: f32,
    cx: &Context<V>,
    dismiss: fn(&mut V, &mut Context<V>),
) -> Div {
    div()
        .relative()
        .min_w_0()
        .child(trigger)
        .when_some(menu, |container, menu| {
            let popup = popup_card(menu, width, cx, move |this, _, cx| dismiss(this, cx));
            container.child(
                div().absolute().left_0().top(gpui::relative(1.)).child(
                    gpui::deferred(
                        gpui::anchored()
                            .offset(point(px(0.), px(4.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(popup),
                    )
                    .with_priority(2),
                ),
            )
        })
}

pub(in crate::workspace) fn popup_card<V: 'static>(
    menu: impl IntoElement,
    width: f32,
    cx: &Context<V>,
    dismiss: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Div {
    div()
        .w(px(width))
        .flex()
        .flex_col()
        .p_1()
        .rounded(px(10.))
        .border_1()
        .border_color(color("window.border"))
        .bg(color("window.surface"))
        .text_color(color("window.text"))
        .when(theme::shadows(), |d| d.shadow_lg())
        .occlude()
        .on_mouse_down_out(cx.listener(move |this, _, window, cx| {
            dismiss(this, window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }))
        .child(menu)
}

fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(px(10.))
        .border_1()
        .border_color(color("controls.divider"))
        .bg(color("controls.card"))
}

fn toggled(checked: bool) -> gpui::Toggled {
    if checked {
        gpui::Toggled::True
    } else {
        gpui::Toggled::False
    }
}

fn radio(
    id: String,
    label: impl Into<SharedString>,
    checked: bool,
    icon: Option<Div>,
) -> Stateful<Div> {
    pick(id.clone(), label, checked, icon)
        .accessibility_id(id)
        .role(Role::RadioButton)
        .aria_toggled(toggled(checked))
}

pub(super) fn control(id: &'static str, label: &'static str, enabled: bool) -> Button {
    let element = super::super::editor::button(id, label, enabled)
        .accessibility_id(id)
        .when(!enabled, disabled_control);
    Button::new(element, enabled)
}

pub(super) fn primary(id: &'static str, label: &'static str, enabled: bool) -> Button {
    let element = super::super::editor::primary(id, label, enabled)
        .accessibility_id(id)
        .when(!enabled, disabled_control);
    Button::new(element, enabled)
}

fn refresh_button(id: &'static str, loading: bool, enabled: bool) -> Button {
    use crate::workspace::preferences::translate;

    let label = translate(if loading { "Refreshing…" } else { "Refresh" });
    let enabled = enabled && !loading;
    let button = div()
        .id(id)
        .accessibility_id(id)
        .role(Role::Button)
        .aria_label(label)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(30.))
        .rounded(px(6.))
        .border_1()
        .border_color(gpui::transparent_black())
        .text_color(color("window.text"))
        .child(monochrome_glyph("refresh"))
        .when(enabled, |button| {
            button.hover(|style| style.bg(color("window.hover")))
        })
        .when(!enabled, disabled_control);
    Button::new(button, enabled)
}

fn pick(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    icon: Option<Div>,
) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .min_w_0()
        .rounded(px(6.))
        .px_2()
        .py_1()
        .cursor_pointer()
        .border_1()
        .border_color(color("window.border"))
        .bg(color(if active {
            "window.selection"
        } else {
            "window.control"
        }))
        .when(active, |s| {
            s.text_color(color("window.accentText"))
                .font_weight(FontWeight::SEMIBOLD)
        })
        .when(!active, |s| s.hover(|s| s.bg(color("window.hover"))))
        .when_some(icon, |row, icon| row.gap_2().child(icon))
        .child(div().min_w_0().truncate().child(label))
}

impl Workspace {
    pub(in crate::workspace) fn pack_search_enter(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog() else {
            return false;
        };
        let Some(input) = creation.focused_pack_input(window, cx) else {
            return false;
        };
        if creation.source == crate::workspace::creation::ftb_app::SOURCE {
            if !input.read(cx).is_composing()
                && let Some(index) = creation.ftb_app.visible(cx).first()
            {
                self.select_ftb_app(*index, cx);
            }
            return true;
        }
        if !creation.has_catalog() || creation.project.is_some() {
            return false;
        }
        if !input.read(cx).is_composing() {
            self.search_packs(cx);
        }
        true
    }

    pub(in crate::workspace) fn creation_sources(
        &self,
        state: &Creation,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_wrap()
            .gap_1()
            .text_size(px(12.))
            .children(SOURCES.into_iter().map(|(id, label)| {
                let active = state.source == id;
                self.creation_source_button(pick(id, label, active, None), id, label, active, cx)
            }))
    }

    pub(in crate::workspace) fn creation_picker(
        &self,
        state: &Creation,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let mut body = div().flex().flex_col().gap_2().text_size(px(13.));
        if state.source == crate::workspace::creation::archive_import::SOURCE {
            return self.archive_import_picker(&state.archive_import, compact, cx);
        }
        if state.source == crate::workspace::creation::ftb_app::SOURCE {
            return body.child(self.ftb_app_picker(&state.ftb_app, compact, cx));
        }
        if state.source == "curseforge" {
            return body.child(
                div()
                    .id("creation-curseforge-notice")
                    .accessibility_id("creation-curseforge-notice")
                    .role(Role::Status)
                    .aria_label(CURSEFORGE_NOTICE)
                    .py_3()
                    .text_color(color("window.mutedText"))
                    .child(CURSEFORGE_NOTICE),
            );
        }
        let custom = state.source == "custom";
        if custom && compact {
            body = body.child(self.loader_choices(state, cx));
            if state.loader.is_none() {
                return body;
            }
        } else if let Some(project) = &state.project {
            body = body.child(self.pack_details(state, project, compact, cx));
        } else if !custom {
            return body.child(self.pack_browser(state, compact, cx));
        }
        let label = if custom {
            "Loader Version"
        } else {
            "Pack Version"
        };
        let separate = !custom && !compact;
        let has_game = matches!(
            self.creation_dialog(),
            Some(Dialog::Add {
                version: Some(_),
                ..
            })
        );
        let header = div()
            .flex()
            .flex_none()
            .min_h(pane_units(30.))
            .items_center()
            .justify_between()
            .gap_2()
            .when(separate, |bar| {
                bar.child(super::super::editor::section_title(label))
            })
            .when(!separate, |bar| {
                bar.child(div().min_w_0().truncate().child(match state.choice() {
                    Some(v) if custom => format!("{label} · {}", v.label()),
                    _ => label.to_owned(),
                }))
            })
            .when(!custom || state.loader.is_some(), |bar| {
                bar.child(
                    refresh_button(
                        "refresh-choices",
                        state.fetching,
                        !self.busy && (!custom || has_game),
                    )
                    .on_workspace_action(cx, |this, _, cx| this.fetch_choices(true, cx)),
                )
            });
        let mut versions = if separate {
            table::card().flex_none().pt_2()
        } else {
            div().flex().flex_col().gap_2().min_w_0()
        };
        if separate && state.fetching {
            let rows = if state.expanded_versions {
                9
            } else {
                INITIAL_PACK_VERSIONS
            };
            let height = table::row_size(cx, 31., 26.) * rows as f32;
            versions = versions.child(
                super::loading::centered_loading(
                    "pack-loading",
                    translate("Loading modpack versions…"),
                    cx,
                )
                .flex_none()
                .h(height),
            );
            versions = if state.expanded_versions {
                versions.pb_2()
            } else {
                versions.child(table::toolbar().child(div().h(px(29.))))
            };
        } else if !state.choices.is_empty() {
            let collapsed = !custom && !state.expanded_versions;
            let count = if collapsed {
                state.choices.len().min(INITIAL_PACK_VERSIONS)
            } else {
                state.choices.len()
            };
            let rows = if collapsed {
                INITIAL_PACK_VERSIONS
            } else if compact && custom {
                4
            } else {
                9
            };
            versions = versions.child(self.creation_choice_rows(state, count, rows, cx));
            if count < state.choices.len() {
                let more = control(
                    "pack-show-more-versions",
                    "+ Show more versions",
                    !self.busy,
                )
                .on_workspace_action(cx, |this, _, cx| {
                    if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                        creation.expanded_versions = true;
                        cx.notify();
                    }
                });
                versions = versions.child(table::toolbar().child(more.w_full()));
            } else if separate {
                versions = versions.pb_2();
            }
        }
        let status = if state.fetching {
            custom.then_some("Loading…")
        } else if custom && state.loader.is_none() {
            Some("No mod loader is selected.")
        } else if custom && !has_game {
            Some("Choose a Minecraft version.")
        } else if self.creation_window.is_none() {
            state.message.as_deref()
        } else {
            None
        };
        versions = versions.when_some(status, |panel, msg| {
            let id = if custom {
                "creation-loader-status"
            } else {
                "pack-status"
            };
            panel.child(
                div()
                    .id(id)
                    .accessibility_id(id)
                    .role(Role::Status)
                    .aria_label(msg.to_owned())
                    .text_color(color("window.mutedText"))
                    .child(msg.to_owned()),
            )
        });
        body.child(header).child(versions)
    }

    fn creation_choice_rows(
        &self,
        state: &Creation,
        count: usize,
        visible: usize,
        cx: &Context<Self>,
    ) -> Div {
        let rows = gpui::uniform_list(
            "creation-choices",
            count,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let Some(Dialog::Add { creation, .. }) = this.creation_dialog() else {
                    return Vec::new();
                };
                range
                    .filter_map(|i| {
                        let choice = creation.choices.get(i)?;
                        let label = if choice.recommended {
                            format!("{}  ·  {}", choice.label(), translate("Recommended"))
                        } else {
                            choice.label().to_owned()
                        };
                        let selected = creation.selected == Some(i);
                        let prefix = if creation.source == "custom" {
                            "creation-loader-version"
                        } else {
                            "pack-version"
                        };
                        let id = format!("{prefix}/{i}");
                        let version = version_list::version_column(
                            choice.label().to_owned(),
                            choice.recommended,
                        );
                        let row = table::row(cx, [version])
                            .id(id.clone())
                            .accessibility_id(id)
                            .role(Role::RadioButton)
                            .aria_label(label)
                            .aria_toggled(toggled(selected))
                            .rounded(px(5.))
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .when(selected, |row| {
                                row.bg(color("controls.button"))
                                    .text_color(color("window.accentText"))
                            });
                        let content = if this.busy {
                            disabled_control(row)
                        } else {
                            workspace_button_action(row, cx, move |this, _, cx| {
                                this.select_creation_choice(i, cx)
                            })
                        };
                        Some(
                            table::entry(("creation-choice", i), i > 0, content)
                                .h(table::row_size(cx, 31., 26.)),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&state.choice_scroll)
        .w_full()
        .h(table::row_size(cx, 31., 26.) * count.min(visible) as f32);
        table::scroll_rows(
            "choices-scroll",
            &state.choice_scroll.0.borrow().base_handle,
            rows,
        )
        .flex_none()
    }

    fn select_creation_choice(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.busy
            && let Some(Dialog::Add { creation, .. }) = self.creation_dialog_mut()
            && index < creation.choices.len()
        {
            creation.selected = Some(index);
            creation.automatic_loader = false;
            self.clear_creation_error();
            cx.notify();
        }
    }
}

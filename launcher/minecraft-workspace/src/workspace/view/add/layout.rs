use super::*;
use crate::workspace::{
    creation::{
        CreationPage, archive_import::SOURCE as ARCHIVE_IMPORT, ftb_app::SOURCE as FTB_APP,
    },
    editor,
    preferences::{shell, translate},
};

impl Workspace {
    pub(in crate::workspace) fn creation_body(&self, cx: &Context<Self>) -> Stateful<Div> {
        let title = translate("Create Instance");
        let root = div()
            .id("creation-dialog")
            .accessibility_id("creation-dialog")
            .role(Role::Group)
            .aria_label(title.clone())
            .size_full()
            .flex();
        let Some(Dialog::Add {
            creation: state,
            version,
            ..
        }) = self.creation_dialog()
        else {
            return root;
        };
        let root = root.child(self.creation_navigation(state, cx));
        if state.source == "curseforge" {
            return root.child(shell::page(
                div()
                    .h(px(48.))
                    .px_4()
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(self.creation_history(cx))
                    .child(
                        div()
                            .h_full()
                            .flex_1()
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.start_window_move()
                            }),
                    ),
                div()
                    .px_4()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .pb(px(48.))
                    .id("creation-curseforge-notice")
                    .accessibility_id("creation-curseforge-notice")
                    .role(Role::Status)
                    .aria_label(CURSEFORGE_NOTICE)
                    .child(CURSEFORGE_NOTICE),
            ));
        }
        let custom = state.source == "custom";
        let ftb_app = state.source == FTB_APP;
        let archive = state.source == ARCHIVE_IMPORT;
        let title = match (state.source, state.page) {
            (ARCHIVE_IMPORT, _) => translate("Import Instance"),
            (FTB_APP, _) => translate("Import from FTB App"),
            (_, CreationPage::Minecraft) => translate("Minecraft Version"),
            (_, CreationPage::Loader) => translate("Mod Loader"),
            (_, CreationPage::Modpack) => translate(super::catalog::provider_name(state.source)),
            _ => title,
        };
        let browsing = state.page == CreationPage::Modpack && state.project.is_none();
        let content = div()
            .id("dialog-body")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .when(browsing, |body| body.flex().flex_col().overflow_hidden())
            .when(!browsing, |body| {
                body.overflow_y_scroll().track_scroll(&state.body_scroll)
            })
            .px(px(20.))
            .pt(px(11.))
            .pb(px(20.))
            .child(match state.page {
                CreationPage::Minecraft => self.creation_versions_panel(cx),
                CreationPage::Loader => self.creation_loaders_panel(state, cx),
                CreationPage::Modpack if browsing => self.pack_browser(state, false, cx),
                CreationPage::Modpack => self.creation_picker(state, false, cx),
                CreationPage::Summary => div()
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .when(archive, |body| {
                        body.child(self.creation_picker(state, false, cx))
                    })
                    .child(section("Instance", self.creation_identity(cx)))
                    .child(section(
                        "Instance Folder",
                        shell::card()
                            .child(
                                shell::card_row(false).child(self.creation_root_control(state, cx)),
                            )
                            .when(!ftb_app && !archive, |card| {
                                card.child(
                                    shell::card_row(true)
                                        .child(self.creation_template_control(state, cx)),
                                )
                            }),
                    ))
                    .when(custom, |body| {
                        let game = version
                            .as_deref()
                            .map(SharedString::from)
                            .unwrap_or_else(|| translate("None"));
                        let loader = state
                            .loader
                            .as_ref()
                            .map(|loader| match state.choice() {
                                Some(choice) => {
                                    format!("{} {}", loader.name, choice.label()).into()
                                }
                                None => loader.name.clone().into(),
                            })
                            .unwrap_or_else(|| translate("None"));
                        body.child(section(
                            "Version and Loader",
                            shell::card()
                                .px_0()
                                .child(
                                    self.page_row(
                                        "creation-minecraft-version",
                                        translate("Minecraft Version"),
                                        game,
                                        CreationPage::Minecraft,
                                        cx,
                                    )
                                    .rounded_t(px(10.)),
                                )
                                .child(div().mx_3().h(px(1.)).bg(color("controls.divider")))
                                .child(
                                    self.page_row(
                                        "creation-mod-loader",
                                        translate("Mod Loader"),
                                        loader,
                                        CreationPage::Loader,
                                        cx,
                                    )
                                    .rounded_b(px(10.)),
                                ),
                        ))
                    })
                    .when(state.has_catalog(), |body| {
                        let value = match (&state.project, state.choice()) {
                            (Some(project), Some(choice)) => {
                                format!("{} · {}", project.name, choice.label()).into()
                            }
                            (Some(project), None) => project.name.clone().into(),
                            _ => translate("None"),
                        };
                        body.child(section(
                            "Modpacks",
                            shell::card().px_0().child(
                                self.page_row(
                                    "creation-modpack",
                                    translate("Browse {vendor} modpacks")
                                        .replace(
                                            "{vendor}",
                                            super::catalog::provider_name(state.source),
                                        )
                                        .into(),
                                    value,
                                    CreationPage::Modpack,
                                    cx,
                                )
                                .rounded(px(10.)),
                            ),
                        ))
                    })
                    .when(ftb_app, |body| {
                        body.child(self.creation_picker(state, false, cx))
                    }),
            });
        let (action_id, action_label, enabled) = match state.page {
            CreationPage::Minecraft => (
                "creation-save-version",
                "Save Version",
                state.can_save_selection(version.as_deref()),
            ),
            CreationPage::Loader => (
                "creation-save-loader",
                "Save Loader",
                state.can_save_selection(version.as_deref()),
            ),
            CreationPage::Modpack => (
                "creation-save-modpack",
                "Save Modpack",
                state.can_save_selection(version.as_deref()),
            ),
            CreationPage::Summary => (
                match state.source {
                    ARCHIVE_IMPORT => "creation-import-submit",
                    FTB_APP => "ftb-app-import",
                    _ => "confirm-dialog",
                },
                if ftb_app || archive {
                    "Import Instance"
                } else {
                    "Create Instance"
                },
                !state.editing_group && state.ready(version.as_deref(), cx),
            ),
        };
        let header = div()
            .h(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .pl_4()
            .pr_5()
            .child(self.creation_history(cx))
            .child(
                div()
                    .flex_none()
                    .ml_1()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(15.))
                    .child(title),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .px_2()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            )
            .child(
                control(
                    match state.source {
                        ARCHIVE_IMPORT => "creation-import-cancel",
                        FTB_APP => "ftb-app-cancel",
                        _ => "close-dialog",
                    },
                    "Cancel",
                    true,
                )
                .on_workspace_action(cx, |this, window, cx| this.cancel_creation(window, cx)),
            )
            .child(
                primary(action_id, action_label, !self.busy && enabled)
                    .on_workspace_action(cx, |this, _, cx| this.submit_creation(cx)),
            );
        let body = if browsing {
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(content)
        } else {
            with_scrollbar("creation-dialog-scrollbar", &state.body_scroll, content)
        };
        root.child(shell::page(
            header,
            body.when(self.busy, |d| d.child(div().absolute().inset_0().occlude())),
        ))
    }

    fn page_row(
        &self,
        id: &'static str,
        label: SharedString,
        value: SharedString,
        page: CreationPage,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let row = shell::setting_row()
            .id(id)
            .accessibility_id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .aria_description(value.clone())
            .px_3()
            .min_h(px(45.))
            .child(label)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_color(color("window.mutedText"))
                    .child(value),
            )
            .child(
                crate::icons::inherited_glyph("chevron-right")
                    .size(px(16.))
                    .flex_none(),
            );
        if self.busy {
            return disabled_control(row);
        }
        workspace_button_action(
            row.hover(|row| row.bg(color("window.hover")))
                .active(|row| row.opacity(0.55))
                .focus_visible(|row| row.underline()),
            cx,
            move |this, _, cx| this.open_creation_page(page, cx),
        )
    }

    fn creation_history(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .flex_none()
            .h(px(29.))
            .rounded_full()
            .border_1()
            .border_color(color("controls.divider"))
            .bg(color("controls.navigation"))
            .children([false, true].map(|forward| {
                let (id, title, icon) = if forward {
                    ("creation-forward", "Forward", "chevron-right")
                } else {
                    ("creation-back", "Back", "chevron-left")
                };
                let enabled = !self.busy
                    && self
                        .creation_window
                        .as_ref()
                        .is_some_and(|draft| draft.can_navigate(forward));
                let button = div()
                    .id(id)
                    .accessibility_id(id)
                    .aria_label(translate(title))
                    .role(Role::Button)
                    .w(px(29.))
                    .h_full()
                    .rounded_full()
                    .items_center()
                    .justify_center()
                    .flex()
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .child(glyph(icon, color("controls.text").into()).size(px(14.)));
                if !enabled {
                    return disabled_control(
                        button.opacity(crate::workspace::theme::DISABLED_OPACITY),
                    );
                }
                workspace_button_action(
                    button.hover(|s| s.bg(color("controls.navHover"))),
                    cx,
                    move |this, _, cx| {
                        this.navigate_creation(forward, cx);
                    },
                )
            }))
    }

    fn creation_navigation(&self, state: &Creation, cx: &Context<Self>) -> Div {
        let mut nav = theme::settings_sidebar()
            .child(
                div()
                    .h(px(50.))
                    .flex_none()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            )
            .child(caption("Create From"));
        for (id, label) in SOURCES {
            if id == "modrinth" {
                nav = nav.child(caption("Modpacks").mt_2());
            }
            let active = state.source == id;
            let artwork = match id {
                "custom" => "grass",
                FTB_APP => "ftb",
                _ => id,
            };
            let row = div()
                .id(id)
                .flex()
                .items_center()
                .gap_2()
                .flex_none()
                .rounded(px(number("sidebar.rowRadius")))
                .mx_2()
                .px_2()
                .h(px(34.))
                .border_1()
                .border_color(gpui::transparent_black())
                .text_color(color(if active {
                    "sidebar.text"
                } else {
                    "sidebar.mutedText"
                }))
                .when(active, |row| {
                    row.bg(color("sidebar.selection"))
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!active, |row| {
                    row.hover(|style| style.bg(color("window.hover")))
                })
                .child(if id == ARCHIVE_IMPORT {
                    glyph("download", color("sidebar.mutedText").into())
                        .size(px(18.))
                        .flex_none()
                        .into_any_element()
                } else {
                    self.creation_source_artwork(artwork)
                        .size(px(18.))
                        .flex_none()
                        .into_any_element()
                })
                .child(label);
            nav = nav.child(self.creation_source_button(row, id, label, active, cx));
        }
        nav
    }

    pub(super) fn creation_source_button(
        &self,
        button: Stateful<Div>,
        id: &'static str,
        label: &'static str,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let button = button
            .accessibility_id(format!("creation-source/{id}"))
            .role(Role::Button)
            .aria_selected(active)
            .aria_label(if active {
                format!("{label}, {}", translate("selected"))
            } else {
                label.to_owned()
            });
        if self.busy {
            return disabled_control(button);
        }
        workspace_button_action(button, cx, move |this, window, cx| {
            if active && !matches!(id, ARCHIVE_IMPORT | FTB_APP | "curseforge") {
                this.open_creation_page(CreationPage::Summary, cx);
            } else if !active {
                this.record_creation_navigation(cx);
                this.set_source(id, cx);
                if id == ARCHIVE_IMPORT
                    && this.creation_window.is_none()
                    && let Some(Dialog::Add { creation, .. }) = this.creation_dialog()
                {
                    window.focus(&creation.archive_import.input.read(cx).focus_handle(), cx);
                }
            }
        })
    }
}

pub(in crate::workspace) fn section(
    title: impl Into<SharedString>,
    content: impl IntoElement,
) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_3()
        .child(editor::section_title(title))
        .child(content)
}

fn caption(text: &'static str) -> Div {
    div()
        .px_4()
        .py_1()
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color("sidebar.mutedText"))
        .child(translate(text))
}

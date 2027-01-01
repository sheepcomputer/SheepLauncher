use super::*;
use crate::workspace::{
    TextInput,
    export::{ExportDialog, Selection},
    preferences::translate,
};

impl Workspace {
    pub(in crate::workspace) fn export_body(
        &self,
        export: &ExportDialog,
        cx: &Context<Self>,
    ) -> Div {
        let enabled = !self.busy;
        form()
            .child(self.export_controls(export, cx))
            .child(div().flex().items_center().justify_between().h(px(30.))
                .child(section_title(translate("Files to Include")))
                .when(export.selection.as_ref().is_some_and(Selection::changed), |row| {
                    row.child(button("export-preview", "Reset file selection", enabled, Style::Control)
                        .on_workspace_action(cx, |this, _, cx| this.reset_export_selection(cx)))
                }))
            .child(
                form().gap_2()
                    .when_some(export.selection.as_ref(), |section, selection| {
                        section.child(export_tree(selection, &export.file_scroll, enabled, cx))
                    })
                    .when(enabled && export.selection.is_none(), |section| {
                        section.child(
                            div()
                                .text_xs()
                                .text_color(color("window.mutedText"))
                                .child(translate("File list unavailable. Saving will use the default file selection.")),
                        )
                    })
                    .when(enabled && (export.selection.is_none() || self.dialog_error.as_deref()
                        .is_some_and(|error| error.contains("Refresh the file list"))), |section| {
                        section.child(
                            button("export-retry", "Retry file list", true, Style::Control)
                                .on_workspace_action(cx, |this, _, cx| this.preview_export(cx)),
                        )
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(color("window.mutedText"))
                    .child(translate(
                        "Check selected files for private information before sharing.",
                    )),
            )
    }

    fn export_controls(&self, export: &ExportDialog, cx: &Context<Self>) -> Div {
        const IDS: &str =
            "Original IDs are unchanged. Exclude duplicate local files before sharing.";
        const REFERENCES: &str = "Include original IDs from curseforge-files.json";
        let enabled = !self.busy;
        let curseforge = export.format == "curseforge";
        form()
            .gap_2()
            .child(export_formats(export, enabled, cx))
            .when(export.format != "instance", |body| {
                body.child(field(
                    "Pack name",
                    export_input(
                        "export-pack-name",
                        "Pack name",
                        &export.pack_name,
                        enabled,
                        cx,
                    ),
                ))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(field(
                            "Pack version",
                            export_input(
                                "export-version",
                                "Pack version",
                                &export.version,
                                enabled,
                                cx,
                            ),
                        ))
                        .when(curseforge, |row| {
                            row.child(field(
                                "Author",
                                export_input(
                                    "export-author",
                                    "Pack author",
                                    &export.author,
                                    enabled,
                                    cx,
                                ),
                            ))
                        }),
                )
                .when(export.format == "modrinth", |body| {
                    body.child(field(
                        "Pack summary",
                        export_input(
                            "export-summary",
                            "Pack summary",
                            &export.summary,
                            enabled,
                            cx,
                        ),
                    ))
                })
            })
            .when(curseforge, |body| {
                let references =
                    toggle("export-references", REFERENCES, export.references, enabled)
                        .element
                        .accessibility_id("export-references")
                        .role(Role::CheckBox)
                        .aria_label(translate(REFERENCES))
                        .aria_description(translate(IDS))
                        .aria_toggled(checked_state(export.references))
                        .min_h(px(24.))
                        .px_1()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(gpui::transparent_black());
                body.child(export_action(references, enabled, cx, |export| {
                    export.references = !export.references;
                }))
                .child(
                    div()
                        .text_xs()
                        .text_color(color("window.mutedText"))
                        .child(translate(IDS)),
                )
            })
    }
}

fn export_formats(export: &ExportDialog, enabled: bool, cx: &Context<Workspace>) -> Div {
    let formats = [
        ("instance", "Instance ZIP", "format-instance"),
        ("modrinth", "Modrinth (.mrpack)", "format-modrinth"),
        ("curseforge", "CurseForge (.zip)", "format-curseforge"),
    ];
    let tabs = formats.into_iter().map(|(format, label, id)| {
        let selected = export.format == format;
        let tab = div()
            .id(id)
            .accessibility_id(id)
            .role(Role::RadioButton)
            .aria_label(translate(label))
            .aria_toggled(checked_state(selected))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_center()
            .gap_1()
            .h(px(32.))
            .rounded(px(6.))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_sm()
            .text_color(color("window.mutedText"))
            .when(selected, |tab| {
                tab.bg(color("window.hover"))
                    .border_color(color("window.accent").opacity(0.65))
                    .text_color(color("window.text"))
            })
            .child(export_icon(format).size(px(16.)).flex_none())
            .child(div().min_w_0().truncate().child(translate(label)));
        export_action(tab, enabled, cx, move |export| export.format = format)
    });
    div().child(
        div()
            .id("export-format")
            .accessibility_id("export-format")
            .role(Role::RadioGroup)
            .aria_label(translate("Export format"))
            .flex()
            .w_full()
            .p(px(3.))
            .rounded(px(8.))
            .bg(color("window.control"))
            .gap(px(3.))
            .children(tabs),
    )
}

fn export_icon(format: &str) -> Div {
    use crate::icons::tinted_svg;
    const ANVIL: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M1 5h22l-2 4h-2c-3 0-4 2-4 4s1 3 4 4v2H6v-2c3-1 4-2 4-5C5 12 2 9 1 5Z"/></svg>"#;
    match format {
        "modrinth" => crate::icons::icon("providers/modrinth"),
        "curseforge" => div().child(tinted_svg(
            "export-anvil.svg",
            ANVIL,
            Some(gpui::rgb(0xf57842).into()),
        )),
        _ => div().child(tinted_svg(
            "lucide/package.svg",
            include_bytes!("../../src/icons/lucide/package.svg"),
            None,
        )),
    }
}

fn export_file_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KiB", bytes as f64 / 1024.),
        _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.),
    }
}

fn checked_state(checked: bool) -> gpui::Toggled {
    if checked {
        gpui::Toggled::True
    } else {
        gpui::Toggled::False
    }
}

fn export_action(
    element: Stateful<Div>,
    enabled: bool,
    cx: &Context<Workspace>,
    update: impl Fn(&mut ExportDialog) + Clone + 'static,
) -> Stateful<Div> {
    if enabled {
        workspace_button_action(
            element.hover(|row| row.bg(color("window.hover"))),
            cx,
            move |this, _, cx| this.change_export(cx, &update),
        )
    } else {
        disabled_control(element.opacity(crate::workspace::theme::DISABLED_OPACITY))
    }
}

fn export_input(
    id: &'static str,
    label: &'static str,
    input: &gpui::Entity<TextInput>,
    enabled: bool,
    cx: &Context<Workspace>,
) -> AnyElement {
    if enabled {
        return input.clone().into_any_element();
    }
    let value = input.read(cx).value().to_owned();
    disabled_control(
        div()
            .id(id)
            .accessibility_id(id)
            .role(if id == "export-summary" {
                Role::MultilineTextInput
            } else {
                Role::TextInput
            })
            .aria_label(translate(label))
            .aria_value(value.clone())
            .min_w_0()
            .truncate()
            .rounded(px(5.))
            .border_1()
            .border_color(color("controls.inputBorder"))
            .bg(color("window.background"))
            .px_2()
            .py_1()
            .opacity(crate::workspace::theme::DISABLED_OPACITY)
            .child(value),
    )
    .into_any_element()
}

fn export_tree(
    selection: &Selection,
    scroll: &ScrollHandle,
    enabled: bool,
    cx: &Context<Workspace>,
) -> Stateful<Div> {
    let count = format!(
        "{} of {} files selected",
        selection.selected.len(),
        selection.files.len()
    );
    div()
        .id("export-file-tree")
        .accessibility_id("export-file-tree")
        .role(Role::Group)
        .aria_label(translate("Individual files"))
        .flex()
        .flex_col()
        .rounded(px(7.))
        .border_1()
        .border_color(color("window.border"))
        .bg(color("controls.card"))
        .overflow_hidden()
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .h(px(24.))
                .pl_2()
                .pr(px(18.))
                .border_b_1()
                .border_color(color("window.border"))
                .bg(color("window.control"))
                .text_xs()
                .child(div().flex_1().child(translate("Name")))
                .child(div().w(px(84.)).text_right().child(translate("Size"))),
        )
        .child(
            with_scrollbar(
                "export-file-scrollbar",
                scroll,
                div()
                    .id("export-file-rows")
                    .size_full()
                    .track_scroll(scroll)
                    .pr(px(10.))
                    .overflow_y_scroll()
                    .children(
                        selection
                            .nodes
                            .iter()
                            .enumerate()
                            .filter(|(_, (path, _))| selection.visible(path))
                            .enumerate()
                            .map(|(visible_index, (index, (path, files)))| {
                                let folder = path.ends_with('/');
                                let path = path.trim_end_matches('/');
                                let depth = path.matches('/').count();
                                let label = path.rsplit('/').next().unwrap_or(path).to_owned();
                                let size = selection
                                    .sizes
                                    .get(path)
                                    .copied()
                                    .map_or_else(|| "—".to_owned(), export_file_size);
                                let total = files.len();
                                let count = selection.files[files.clone()]
                                    .iter()
                                    .filter(|file| selection.selected.contains(*file))
                                    .count();
                                let (mark, toggled) = match count {
                                    0 => ("☐", gpui::Toggled::False),
                                    count if count == total => ("☑", gpui::Toggled::True),
                                    _ => ("−", gpui::Toggled::Mixed),
                                };
                                let checkbox = div()
                                    .id(("export-file", index))
                                    .accessibility_id(if !folder && path == "debug-profile.json" {
                                        "export-debug-profile".to_owned()
                                    } else {
                                        format!("export-file-{index}")
                                    })
                                    .role(Role::CheckBox)
                                    .aria_label(label.clone())
                                    .aria_toggled(toggled)
                                    .aria_description(if folder {
                                        format!("{count} of {total} files selected")
                                    } else {
                                        size.clone()
                                    })
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1()
                                    .px_1()
                                    .child(div().w(px(14.)).flex_none().child(mark))
                                    .child(
                                        glyph(
                                            if folder { "folder" } else { "log" },
                                            color("window.mutedText").into(),
                                        )
                                        .size(px(14.)),
                                    )
                                    .child(div().min_w_0().truncate().child(label.clone()));
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_none()
                                    .h(px(23.))
                                    .pr_2()
                                    .pl(px(4. + 12. * depth.min(12) as f32))
                                    .when(visible_index % 2 == 1, |row| {
                                        row.bg(color("window.control"))
                                    })
                                    .when(folder, |row| {
                                        let (path, _) = &selection.nodes[index];
                                        row.child(export_disclosure(
                                            index,
                                            &label,
                                            selection.expanded(path),
                                            enabled,
                                            cx,
                                        ))
                                    })
                                    .when(!folder, |row| row.child(div().w(px(22.)).flex_none()))
                                    .child(export_action(checkbox, enabled, cx, move |export| {
                                        if let Some(tree) = &mut export.selection {
                                            tree.toggle_selected(index);
                                        }
                                    }))
                                    .child(
                                        div()
                                            .w(px(84.))
                                            .flex_none()
                                            .text_right()
                                            .text_xs()
                                            .text_color(color("window.mutedText"))
                                            .child(size),
                                    )
                            }),
                    ),
            )
            .flex_none()
            .h(px(230.)),
        )
        .child(
            div()
                .id("export-file-selection-count")
                .accessibility_id("export-file-selection-count")
                .role(Role::Status)
                .aria_label(count.clone())
                .text_xs()
                .text_color(color("window.mutedText"))
                .px_2()
                .py_1()
                .child(count),
        )
}

fn export_disclosure(
    index: usize,
    name: &str,
    expanded: bool,
    enabled: bool,
    cx: &Context<Workspace>,
) -> Stateful<Div> {
    let workspace = cx.weak_entity();
    let disclosure = div()
        .id(("export-folder", index))
        .accessibility_id(format!("export-folder-{index}"))
        .role(Role::Button)
        .aria_label(if expanded {
            format!("Collapse {name}")
        } else {
            format!("Expand {name}")
        })
        .aria_expanded(expanded)
        .flex()
        .flex_none()
        .w(px(22.))
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .border_1()
        .border_color(gpui::transparent_black())
        .child(if expanded { "▾" } else { "▸" })
        .when(enabled, |button| {
            button.on_a11y_action(
                if expanded {
                    AccessibleAction::Collapse
                } else {
                    AccessibleAction::Expand
                },
                move |_, _, cx| {
                    let _ = workspace.update(cx, |this, cx| {
                        this.change_export(cx, |export| {
                            if let Some(tree) = &mut export.selection {
                                tree.set_expanded(index, !expanded);
                            }
                        });
                    });
                },
            )
        });
    export_action(disclosure, enabled, cx, move |export| {
        if let Some(tree) = &mut export.selection {
            tree.set_expanded(index, !expanded);
        }
    })
}

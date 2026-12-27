use super::*;
use crate::workspace::account_window::hint_below;
use crate::workspace::notification::Notification;
use crate::workspace::view::add::{dropdown_menu, dropdown_trigger, menu_choice};
use std::io::{self, Write};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Html,
    Markdown,
    Text,
    Json,
    Csv,
    Custom,
}

impl Format {
    const ALL: [Self; 6] = [
        Self::Html,
        Self::Markdown,
        Self::Text,
        Self::Json,
        Self::Csv,
        Self::Custom,
    ];

    fn info(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Html => ("html", "HTML", "html"),
            Self::Markdown => ("markdown", "Markdown", "md"),
            Self::Text => ("text", "Plain Text", "txt"),
            Self::Json => ("json", "JSON", "json"),
            Self::Csv => ("csv", "CSV", "csv"),
            Self::Custom => ("custom", "Custom Template", "txt"),
        }
    }
}

const FIELDS: [(u8, &str, &str); 4] = [
    (1, "authors", "Authors"),
    (2, "url", "URL"),
    (4, "version", "Version"),
    (8, "filename", "Filename"),
];

pub(super) struct ModExport {
    section: Section,
    directory: PathBuf,
    ids: Vec<String>,
    count: u64,
    format: Format,
    format_open: Option<usize>,
    preview_scroll: ScrollHandle,
    fields: u8,
    template: Entity<TextInput>,
    preview_template: String,
    result: Option<String>,
    busy: bool,
    saving: bool,
    notice: Option<(bool, String)>,
    dismissed: Option<Notification>,
}

impl ModExport {
    pub(super) fn notification(&self) -> Option<Notification> {
        let id = "mod-metadata-export-status";
        let message = if let Some((error, text)) = &self.notice {
            if *error {
                Notification::new(id, text.clone())
            } else {
                Notification::status(id, text.clone())
            }
        } else if self.saving {
            Notification::status(id, "Saving mod metadata…")
        } else {
            return None;
        };
        (self.dismissed.as_ref() != Some(&message)).then_some(message)
    }

    pub(super) fn dismiss(&mut self, message: &Notification) {
        self.dismissed = Some(message.clone());
    }

    fn current_template(&self, cx: &Context<Editor>) -> String {
        if self.format == Format::Custom {
            self.template.read(cx).value().to_owned()
        } else {
            String::new()
        }
    }

    fn preview(&self, cx: &Context<Editor>) -> Option<&str> {
        (!self.busy && self.preview_template == self.current_template(cx))
            .then_some(self.result.as_deref())
            .flatten()
    }
}

fn write_export(path: &Path, data: &str) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Choose an export destination."))?;
    let mut output = tempfile::NamedTempFile::new_in(parent)?;
    output.write_all(data.as_bytes())?;
    output.as_file().sync_all()?;
    output.persist(path).map_err(|error| error.error)?;
    Ok(())
}

impl Editor {
    pub(super) fn begin_mod_export(&mut self, cx: &mut Context<Self>) {
        let c = &mut self.content;
        if !self.available
            || c.loading
            || c.saving
            || !c.section.is_mod()
            || c.listing.items.is_empty()
        {
            return;
        }
        let ids: Vec<_> = c.selection().map(|item| item.id.clone()).collect();
        let template = cx.new(|cx| {
            TextInput::new("{name}", "Template", cx)
                .visible_rows(3.)
                .accessible_label("Export template")
                .accessible_id("mod-metadata-export-template")
        });
        c.mod_export = Some(ModExport {
            section: c.section,
            directory: c.listing.directory.clone(),
            ids,
            count: 0,
            format: Format::Html,
            format_open: None,
            preview_scroll: ScrollHandle::new(),
            fields: 0,
            template: template.clone(),
            preview_template: String::new(),
            result: None,
            busy: false,
            saving: false,
            notice: None,
            dismissed: None,
        });
        cx.observe(&template, |editor, _, cx| {
            if let Some(export) = &mut editor.content.mod_export {
                export.dismissed = None;
                export.notice = None;
            }
            cx.notify();
        })
        .detach();
        self.select(Page::ModExport, cx);
        self.preview_mod_export(cx);
    }

    fn preview_mod_export(&mut self, cx: &mut Context<Self>) {
        let c = &mut self.content;
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let Some(export) = &mut c.mod_export else {
            return;
        };
        if export.busy || export.saving {
            return;
        }
        export.format_open = None;
        let template = export.current_template(cx);
        if template.encode_utf16().count() > 4096 {
            export.result = None;
            export.dismissed = None;
            export.notice = Some((true, "The export template is too long.".into()));
            cx.notify();
            return;
        }
        let params = json!({
            "instanceId": self.instance.id,
            "section": export.section.key(),
            "export": {
                "ids": export.ids, "format": export.format.info().0,
                "fields": export.fields, "template": template,
            },
        });
        export.busy = true;
        export.preview_scroll.set_offset(Default::default());
        export.result = None;
        export.dismissed = None;
        export.notice = None;
        c.export_generation += 1;
        let generation = c.export_generation;
        cx.spawn(async move |view, cx| {
            let response = backend
                .request("instances.content", params)
                .await
                .and_then(|value| {
                    let text = value["text"].as_str();
                    let count = value["count"].as_u64();
                    text.zip(count)
                        .map(|(text, count)| (text.to_owned(), count))
                        .ok_or_else(|| {
                            "The metadata export did not return a complete preview.".to_owned()
                        })
                });
            let _ = view.update(cx, |editor, cx| {
                if editor.content.export_generation != generation {
                    return;
                }
                let Some(export) = &mut editor.content.mod_export else {
                    return;
                };
                export.busy = false;
                match response {
                    Ok((text, count)) => {
                        export.count = count;
                        export.preview_template = template;
                        export.result = Some(text);
                    }
                    Err(message) => export.notice = Some((true, message)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn save_mod_export(&mut self, cx: &mut Context<Self>) {
        let c = &mut self.content;
        let Some(export) = &mut c.mod_export else {
            return;
        };
        let Some(data) = export.preview(cx).map(str::to_owned) else {
            return;
        };
        let file_name = format!("mod-list.{}", export.format.info().2);
        let reply = cx.prompt_for_new_path(&export.directory, Some(&file_name));
        export.format_open = None;
        export.saving = true;
        export.dismissed = None;
        export.notice = None;
        let generation = c.export_generation;
        cx.spawn(async move |view, cx| {
            let mut message = None;
            match reply.await {
                Ok(Ok(Some(path))) => {
                    if !view
                        .update(cx, |editor, _| {
                            editor.content.export_generation == generation
                                && editor
                                    .content
                                    .mod_export
                                    .as_ref()
                                    .is_some_and(|export| export.saving)
                        })
                        .unwrap_or(false)
                    {
                        return;
                    }
                    let result = cx
                        .background_executor()
                        .spawn(async move { write_export(&path, &data) })
                        .await;
                    message = Some(match result {
                        Ok(()) => (false, "Mod metadata saved.".into()),
                        Err(error) => (true, format!("Could not save the mod metadata. {error}")),
                    });
                }
                Ok(Err(error)) => message = Some((true, error.to_string())),
                _ => {}
            }
            let _ = view.update(cx, |editor, cx| {
                if editor.content.export_generation == generation
                    && let Some(export) = &mut editor.content.mod_export
                {
                    export.saving = false;
                    export.notice = message;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::workspace::editor) fn mod_export_page(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px_5()
            .pt_2()
            .pb_4()
            .when_some(self.content.mod_export.as_ref(), |page, export| {
                page.child(self.mod_export_panel(export, cx))
            })
    }

    pub(in crate::workspace::editor) fn close_mod_export_menu(&mut self) -> bool {
        self.content
            .mod_export
            .as_mut()
            .and_then(|export| export.format_open.take())
            .is_some()
    }

    fn choose_export_format(&mut self, format: Format, cx: &mut Context<Self>) {
        let Some(export) = &mut self.content.mod_export else {
            return;
        };
        export.format_open = None;
        if export.busy || export.saving {
            return;
        }
        if export.format != format {
            export.format = format;
            self.preview_mod_export(cx);
        }
        cx.notify();
    }

    fn export_format_dropdown(&self, export: &ModExport, cx: &Context<Self>) -> Div {
        let id = "mod-metadata-export-format";
        let width = 225.;
        let enabled = !export.busy && !export.saving;
        let highlighted = export.format_open;
        let open = highlighted.is_some();
        let selected = export.format;
        let trigger = shell::dropdown_action(
            dropdown_trigger(id, translate("Format"), translate(selected.info().1), open)
                .w(px(width))
                .when(!enabled, |trigger| {
                    disabled_control(trigger).opacity(theme::DISABLED_OPACITY)
                }),
            id,
            enabled,
            open,
            cx,
            move |editor, _, cx| {
                if let Some(export) = &mut editor.content.mod_export {
                    export.format_open = if open {
                        None
                    } else {
                        Format::ALL.iter().position(|&format| format == selected)
                    };
                    cx.notify();
                }
            },
        )
        .on_key_down(
            cx.listener(move |editor, event: &gpui::KeyDownEvent, window, cx| {
                let Some(index) = highlighted else { return };
                let Some(export) = &mut editor.content.mod_export else {
                    return;
                };
                match event.keystroke.key.as_str() {
                    "up" => {
                        export.format_open =
                            Some((index + Format::ALL.len() - 1) % Format::ALL.len())
                    }
                    "down" => export.format_open = Some((index + 1) % Format::ALL.len()),
                    "enter" | "return" | "space" => {
                        editor.choose_export_format(Format::ALL[index], cx)
                    }
                    "escape" => export.format_open = None,
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }),
        );
        let menu = highlighted.map(|highlighted| {
            div().child(
                div()
                    .id("mod-metadata-export-format-options")
                    .accessibility_id("mod-metadata-export-format-options")
                    .role(Role::RadioGroup)
                    .aria_label(translate("Format"))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(Format::ALL.into_iter().enumerate().map(|(index, format)| {
                        let (key, label, _) = format.info();
                        let row_id = format!("{id}-{key}");
                        let row = menu_choice(row_id.clone(), translate(label), selected == format)
                            .when(index == highlighted && selected != format, |row| {
                                row.bg(color("window.hover"))
                            });
                        shell::dropdown_action(
                            row,
                            row_id,
                            true,
                            false,
                            cx,
                            move |editor, _, cx| {
                                editor.choose_export_format(format, cx);
                            },
                        )
                    })),
            )
        });
        dropdown_menu(trigger, menu, width, cx, |editor, cx| {
            editor.close_mod_export_menu();
            cx.notify();
        })
    }

    fn export_options(&self, export: &ModExport, cx: &Context<Self>) -> Div {
        let enabled = !export.busy && !export.saving;
        if export.format == Format::Custom {
            let ready = enabled && !export.current_template(cx).trim().is_empty();
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .child(translate("Template"))
                .child(export.template.clone())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            muted("{name} · {mod_id} · {url} · {version} · {authors} · {filename}")
                                .flex_1(),
                        )
                        .child(self.resource_button(
                            "mod-metadata-export-preview".into(),
                            "Refresh Preview".into(),
                            ready,
                            cx,
                            |editor, _, cx| editor.preview_mod_export(cx),
                        )),
                );
        }
        div()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .children(FIELDS.map(|(bit, key, label)| {
                let id = format!("mod-metadata-export-field-{key}");
                let state = if export.fields & bit != 0 {
                    accesskit::Toggled::True
                } else {
                    accesskit::Toggled::False
                };
                let checkbox = resource_checkbox(&id, state, enabled)
                    .aria_label(translate(label))
                    .px_2()
                    .h(px(29.))
                    .rounded(px(7.))
                    .border_color(color("controls.divider"))
                    .when(enabled, |row| {
                        row.hover(|style| style.bg(color("controls.controlHover")))
                    })
                    .child(translate(label));
                self.resource_control(checkbox, id, enabled, cx, move |editor, _, cx| {
                    if let Some(export) = &mut editor.content.mod_export {
                        export.fields ^= bit;
                        editor.preview_mod_export(cx);
                    }
                })
            }))
    }

    fn mod_export_panel(&self, export: &ModExport, cx: &Context<Self>) -> Stateful<Div> {
        let label = |text: &'static str| div().flex_none().child(translate(text));
        let options = self.export_options(export, cx);
        let options = if export.format == Format::Custom {
            options.py_2()
        } else {
            shell::setting_row()
                .child(label("Include"))
                .child(options.flex_1().min_w_0())
        };
        let settings = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_3()
            .child(section_title("Export Settings"))
            .child(
                shell::card()
                    .child(
                        shell::card_row(false).child(
                            shell::setting_row()
                                .child(label("Format"))
                                .child(self.export_format_dropdown(export, cx)),
                        ),
                    )
                    .child(shell::card_row(true).child(options)),
            );
        let preview = export.preview(cx);
        let enabled = !export.saving && preview.is_some();
        let copy_id = "mod-metadata-export-copy";
        let copy = self.resource_control(
            hint_below(
                button(copy_id, "", enabled)
                    .aria_label(translate("Copy"))
                    .w(px(29.))
                    .px_0()
                    .child(crate::icons::inherited_glyph("copy").size(px(15.))),
                translate("Copy"),
            ),
            copy_id.into(),
            enabled,
            cx,
            |editor, _, cx| {
                if let Some(export) = &mut editor.content.mod_export
                    && let Some(text) = export.preview(cx)
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
                    export.dismissed = None;
                    export.notice = Some((false, "Mod metadata copied.".into()));
                    cx.notify();
                }
            },
        );
        let save_id = "mod-metadata-export-save";
        let save = self.resource_control(
            primary(save_id, "Save…", enabled),
            save_id.into(),
            enabled,
            cx,
            |editor, _, cx| editor.save_mod_export(cx),
        );
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .child(section_title("Preview"))
            .when(export.count > 0, |header| {
                let count = if export.count == 1 {
                    "1 mod".to_owned()
                } else {
                    format!("{} mods", export.count)
                };
                header.child(
                    muted(count.clone())
                        .id("mod-metadata-export-count")
                        .accessibility_id("mod-metadata-export-count")
                        .role(Role::Label)
                        .aria_label(count),
                )
            })
            .child(div().flex_1())
            .child(copy)
            .child(save);
        let (font, points) = theme::console_font();
        let output = div()
            .flex_1()
            .min_h_0()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(color("controls.divider"))
            .child(with_scrollbar(
                "mod-metadata-export-scrollbar",
                &export.preview_scroll,
                div()
                    .id("mod-metadata-export-scroll")
                    .track_scroll(&export.preview_scroll)
                    .overflow_y_scroll()
                    .size_full()
                    .pr_3()
                    .when_some(preview, |body, text| {
                        let mut excerpt: String = text.chars().take(16_384).collect();
                        if excerpt.len() < text.len() {
                            excerpt.push('…');
                        }
                        body.child(
                            div()
                                .id("mod-metadata-export-output")
                                .accessibility_id("mod-metadata-export-output")
                                .role(Role::Label)
                                .aria_label(excerpt.clone())
                                .font_family(font)
                                .text_size(px(points))
                                .line_height(px(points + 6.))
                                .child(excerpt),
                        )
                    }),
            ));
        div()
            .id("mod-metadata-export")
            .accessibility_id("mod-metadata-export")
            .role(Role::Group)
            .aria_label("Export mod metadata")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_4()
            .child(settings)
            .child(card().flex_1().min_h_0().child(header).child(output))
    }
}

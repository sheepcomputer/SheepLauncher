use super::*;
use crate::workspace::{
    creation::{Creation, CreationIconPicker, PackLogo},
    preferences::{shell, translate},
    scrollbar,
};

impl Workspace {
    pub(super) fn creation_source_artwork(&self, source: &str) -> Div {
        match source {
            "modrinth" => crate::icons::icon("providers/modrinth"),
            "atlauncher" => crate::icons::icon("providers/atlauncher"),
            "technic" => crate::icons::icon("providers/technic"),
            "ftb" => crate::icons::icon("providers/ftb"),
            "grass" => div().child(library_icon(None, "grass").size_full()),
            _ => crate::icons::icon("mods"),
        }
    }

    pub(in crate::workspace) fn creation_icon_control(
        &self,
        creation: &Creation,
        cx: &Context<Self>,
    ) -> Div {
        let options = creation_icon_options(creation, cx);
        let label = match creation.icon.as_deref() {
            None if options.artwork.is_some() => options.artwork_label.as_str(),
            None | Some("grass") => options.grass,
            Some(key) => crate::icons::gradient_label(key).unwrap_or(key),
        };
        let preview = match (&creation.icon, options.artwork) {
            (None, Some(PackLogo::Ready(image))) => {
                crate::icons::instance_thumbnail(image.into(), px(6.).into())
            }
            _ => library_thumbnail(
                self.launcher.as_ref(),
                creation.icon.as_deref().unwrap_or("grass"),
                px(6.),
            ),
        };
        let enabled = !self.busy;
        let palette = self.creation_window.is_none();
        let image = editable_icon_frame(preview, palette)
            .when(!palette, |frame| frame.size(px(53.)).p_0().border_0())
            .id("creation-icon-open")
            .accessibility_id("creation-icon-open")
            .role(Role::Button)
            .aria_label(format!("Instance icon: {label}"))
            .aria_description(super::super::preferences::translate(
                "Choose an instance icon",
            ))
            .aria_expanded(creation.icon_picker.is_some());
        let image = if enabled && creation.icon_picker.is_none() {
            let image = if palette {
                editable_icon_hover(image)
            } else {
                image.group(EDIT_ICON_GROUP)
            };
            workspace_button_action(image, cx, |this, window, cx| {
                if !this.busy
                    && let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut()
                    && creation.icon_picker.is_none()
                {
                    creation.choosing_group = false;
                    creation.choosing_root = false;
                    let previous_focus = window.focused(cx);
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    creation.icon_picker = Some(CreationIconPicker {
                        focus,
                        previous_focus,
                        importing: false,
                        error: None,
                        selected: creation.icon.clone().filter(|key| {
                            key != "grass" || creation.selected_pack_artwork(cx).is_some()
                        }),
                        built_in_scroll: ScrollHandle::new(),
                        custom_scroll: ScrollHandle::new(),
                    });
                    this.clear_creation_error();
                    cx.notify();
                }
            })
            .when(!palette, |button| {
                button.focus_visible(|frame| frame.border_1().border_color(color("controls.focus")))
            })
        } else {
            disabled_control(image)
        };
        div().flex_none().child(image)
    }

    pub(in crate::workspace) fn creation_icon_dialog(
        &self,
        viewport_height: Pixels,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let Some(Dialog::Add { creation, .. }) = self.creation_dialog() else {
            return None;
        };
        let picker = creation.icon_picker.as_ref()?;
        let enabled = !self.busy && !picker.importing;
        let options = creation_icon_options(creation, cx);
        let has_pack = options.artwork.is_some();
        let mut built_in = Vec::with_capacity(crate::icons::GRADIENTS.len() + 2);
        if has_pack {
            built_in.push(self.creation_icon_choice(
                format!("creation-icon-{}", creation.source),
                None,
                &options.artwork_label,
                options.artwork,
                picker,
                cx,
            ));
        }
        built_in.push(self.creation_icon_choice(
            "creation-icon-default".into(),
            has_pack.then_some("grass"),
            options.grass,
            None,
            picker,
            cx,
        ));
        built_in.extend(crate::icons::GRADIENTS.iter().map(|(key, label, _)| {
            self.creation_icon_choice(
                format!("creation-icon-built-in/{key}"),
                Some(key),
                label,
                None,
                picker,
                cx,
            )
        }));

        let custom_keys = self.installed_icon_keys();
        let mut custom = Vec::with_capacity(custom_keys.len() + 1);
        custom.push(self.creation_icon_import_tile(picker, cx));
        custom.extend(custom_keys.iter().enumerate().map(|(index, key)| {
            self.creation_icon_choice(
                format!("creation-icon-custom/{index}"),
                Some(key),
                key,
                None,
                picker,
                cx,
            )
        }));

        if let Some(key) = picker.selected.as_deref() {
            if let Some(index) = crate::icons::GRADIENTS
                .iter()
                .position(|(id, _, _)| *id == key)
            {
                let position = 1 + usize::from(has_pack) + index;
                reveal_initial_icon(&picker.built_in_scroll, position);
            } else if let Some(index) = custom_keys.iter().position(|id| *id == key) {
                reveal_initial_icon(&picker.custom_scroll, 1 + index);
            }
        }
        let choices = div()
            .id("creation-icon-choices")
            .accessibility_id("creation-icon-choices")
            .role(Role::Group)
            .aria_label("Instance icons")
            .flex()
            .flex_col()
            .gap_2()
            .child(icon_picker_row(
                &picker.built_in_scroll,
                "creation-icon-built-in-row",
                "creation-icon-built-in-scrollbar",
                "Default instance icons",
                built_in,
                enabled,
            ))
            .child(icon_picker_row(
                &picker.custom_scroll,
                "creation-icon-custom-row",
                "creation-icon-custom-scrollbar",
                "Custom instance icons",
                custom,
                enabled,
            ));
        let focus = picker.focus.clone();
        let menu =
            div()
                .id("creation-icon-dialog")
                .accessibility_id("creation-icon-dialog")
                .role(Role::Dialog)
                .aria_label(super::super::preferences::translate("Instance Icon"))
                .track_focus(&picker.focus)
                .tab_group()
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            this.finish_creation_icon(false, window, cx);
                        }
                        "enter" if !event.is_held && !event.keystroke.modifiers.modified() => {
                            this.finish_creation_icon(true, window, cx);
                        }
                        "tab" => {
                            if event.keystroke.modifiers.shift {
                                window.focus_prev(cx);
                            } else {
                                window.focus_next(cx);
                            }
                            if !focus.contains_focused(window, cx) {
                                window.focus(&focus, cx);
                            }
                        }
                        _ => {}
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }))
                .flex()
                .flex_col()
                .gap_2()
                .p_1()
                .child(
                    div()
                        .px_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(super::super::preferences::translate("Instance Icon")),
                )
                .child(choices)
                .when_some(picker.error.as_ref(), |menu, error| {
                    menu.child(
                        error_box(error)
                            .id("creation-icon-error")
                            .accessibility_id("creation-icon-error")
                            .role(Role::Alert)
                            .aria_label(error.clone())
                            .a11y_synthetic_children(|tree| {
                                tree.parent_node().set_live(accesskit::Live::Assertive)
                            }),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(
                            add::control("creation-icon-cancel", "Cancel", enabled)
                                .on_workspace_action(cx, |this, window, cx| {
                                    this.finish_creation_icon(false, window, cx);
                                }),
                        )
                        .child(
                            add::primary("creation-icon-use", "Use Icon", enabled)
                                .on_workspace_action(cx, |this, window, cx| {
                                    this.finish_creation_icon(true, window, cx);
                                }),
                        ),
                );
        let popup = add::popup_card(menu, ICON_PICKER_WIDTH, cx, |this, window, cx| {
            this.finish_creation_icon(false, window, cx);
        });
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .occlude()
                .child(
                    popup
                        .max_w_full()
                        .max_h((viewport_height - px(32.)).max(px(0.)))
                        .id("creation-icon-popup")
                        .overflow_y_scroll(),
                ),
        )
    }

    fn creation_icon_import_tile(
        &self,
        picker: &CreationIconPicker,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let label = super::super::preferences::translate(if picker.importing {
            "Importing icon…"
        } else {
            "Import Icon…"
        });
        let tile = div()
            .id("creation-icon-import")
            .accessibility_id("creation-icon-import")
            .role(Role::Button)
            .aria_label(label)
            .size(px(ICON_PICKER_TILE_SIZE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_color(color("window.text"))
            .child(
                div()
                    .size(px(ICON_PICKER_PREVIEW_SIZE))
                    .rounded(px(8.))
                    .bg(color("controls.card"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(crate::icons::monochrome_glyph("new-tab").size(px(24.))),
            );
        if self.busy
            || picker.importing
            || self.sheep_backend().is_none()
            || self.launcher.is_none()
        {
            return disabled_control(tile.opacity(theme::DISABLED_OPACITY));
        }
        super::instance_icons::icon_upload_hint(workspace_button_action(
            tile.hover(|style| style.bg(color("window.hover"))),
            cx,
            |this, _, cx| {
                this.import_creation_icon(cx);
            },
        ))
    }

    fn creation_icon_choice(
        &self,
        id: String,
        choice: Option<&str>,
        label: &str,
        artwork: Option<PackLogo>,
        picker: &CreationIconPicker,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let checked = picker.selected.as_deref() == choice;
        let tile = div()
            .id(id.clone())
            .accessibility_id(id)
            .role(Role::RadioButton)
            .aria_label(label.to_owned())
            .aria_toggled(if checked {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
            .flex()
            .items_center()
            .justify_center()
            .size(px(ICON_PICKER_TILE_SIZE))
            .flex_none()
            .px_1()
            .rounded(px(10.))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(checked, |tile| {
                tile.bg(color("sidebar.selection"))
                    .border_color(color("window.accent"))
            })
            .when(!checked, |tile| tile.hover(|s| s.bg(color("window.hover"))))
            .child(
                match artwork {
                    Some(PackLogo::Ready(image)) => {
                        crate::icons::instance_thumbnail(image.into(), px(8.).into())
                    }
                    Some(PackLogo::Loading) => {
                        div().flex().items_center().justify_center().child("…")
                    }
                    _ => {
                        library_thumbnail(self.launcher.as_ref(), choice.unwrap_or("grass"), px(8.))
                    }
                }
                .size(px(ICON_PICKER_PREVIEW_SIZE)),
            );
        if self.busy || picker.importing {
            return disabled_control(tile);
        }
        let choice = choice.map(str::to_owned);
        workspace_button_action(tile, cx, move |this, _, cx| {
            if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut()
                && let Some(picker) = &mut creation.icon_picker
            {
                picker.error = None;
                picker.selected.clone_from(&choice);
                cx.notify();
            }
        })
    }

    pub(in crate::workspace) fn installed_icon_keys(&self) -> Vec<&str> {
        let mut keys: Vec<_> = self
            .launcher
            .iter()
            .flat_map(|store| store.custom_icons.keys().map(String::as_str))
            .collect();
        keys.sort_by_cached_key(|key| (key.to_lowercase(), *key));
        keys
    }
}

fn reveal_initial_icon(scroll: &ScrollHandle, index: usize) {
    if scroll.bounds().size.width == px(0.) {
        scroll.scroll_to_item(shell::PICKER_FIRST_ITEM + index);
    }
}

fn icon_picker_row(
    scroll: &ScrollHandle,
    id: &'static str,
    track: &'static str,
    label: &'static str,
    cards: Vec<Stateful<Div>>,
    enabled: bool,
) -> Div {
    let region = scrollbar::Axis::Horizontal
        .region(id, scroll)
        .accessibility_id(id)
        .role(Role::Group)
        .aria_label(translate(label));
    let count = cards.len();
    shell::picker_panel(
        scroll,
        track,
        region,
        cards.into_iter().enumerate().map(|(index, tile)| {
            icon_navigation(
                tile,
                scroll,
                index,
                count,
                shell::PICKER_FIRST_ITEM,
                enabled,
            )
        }),
    )
}

const EDIT_ICON_GROUP: &str = "instance-edit-icon";

pub(super) fn editable_icon_frame(preview: Div, compact: bool) -> Div {
    div()
        .relative()
        .size(px(if compact { 32. } else { 50. }))
        .flex_none()
        .p_1()
        .rounded(px(9.))
        .border_1()
        .border_color(gpui::transparent_black())
        .child(
            preview
                .size_full()
                .group_hover(EDIT_ICON_GROUP, |style| style.opacity(0.22)),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_color(color("window.text"))
                .opacity(0.)
                .group_hover(EDIT_ICON_GROUP, |style| style.opacity(1.))
                .child(
                    crate::icons::monochrome_glyph("rename").size(px(if compact {
                        16.
                    } else {
                        20.
                    })),
                ),
        )
}

pub(super) fn editable_icon_hover(button: Stateful<Div>) -> Stateful<Div> {
    button
        .group(EDIT_ICON_GROUP)
        .hover(|style| style.bg(color("controls.buttonHover")))
}

struct IconOptions {
    artwork: Option<PackLogo>,
    artwork_label: String,
    grass: &'static str,
}

fn creation_icon_options(creation: &Creation, cx: &Context<Workspace>) -> IconOptions {
    let artwork = creation.selected_pack_artwork(cx);
    let artwork_label = match &artwork {
        Some(PackLogo::Ready(_)) => {
            let provider = crate::workspace::creation::SOURCES
                .iter()
                .find(|(source, _)| *source == creation.source)
                .map_or("Modpack", |(_, name)| *name);
            format!("{provider} artwork")
        }
        Some(PackLogo::Loading) => "Loading modpack artwork".to_owned(),
        _ => String::new(),
    };
    let grass = if artwork.is_some() {
        "Sheep"
    } else {
        "Sheep · Default"
    };
    IconOptions {
        artwork,
        artwork_label,
        grass,
    }
}

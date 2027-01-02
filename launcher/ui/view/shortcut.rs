use gpui::{Context, Div, Role, SharedString, Stateful, div, prelude::*, px};

use super::{
    add::{dropdown_menu, dropdown_trigger, menu_choice},
    color,
    copy::{copy_action, copy_option},
    field, form, section_title,
};
use crate::workspace::{
    Dialog, Workspace,
    shortcut::{Destination, QuickPlayChoice, ShortcutDialog},
};

impl Workspace {
    pub(in crate::workspace) fn shortcut_body(
        &self,
        shortcut: &ShortcutDialog,
        cx: &Context<Self>,
    ) -> Div {
        if let Some(path) = &shortcut.created {
            return form().child(
                div()
                    .id("shortcut-created")
                    .accessibility_id("shortcut-created")
                    .role(Role::Status)
                    .aria_label("Shortcut created")
                    .a11y_synthetic_children(|tree| {
                        tree.parent_node().set_live(accesskit::Live::Polite)
                    })
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_title("Shortcut created"))
                    .child(subtitle(path.clone())),
            );
        }
        let options = match &shortcut.options {
            None => {
                return form().child(shortcut_status(
                    "shortcut-options-loading",
                    "Loading shortcut options…",
                ));
            }
            Some(Err(error)) => {
                return form()
                    .child(
                        div()
                            .id("shortcut-options-error")
                            .accessibility_id("shortcut-options-error")
                            .role(Role::Alert)
                            .aria_label(error.clone())
                            .a11y_synthetic_children(|tree| {
                                tree.parent_node().set_live(accesskit::Live::Assertive)
                            })
                            .text_color(color("window.danger"))
                            .child(error.clone()),
                    )
                    .child(shortcut_button(
                        "shortcut-options-retry",
                        "Retry".into(),
                        !self.busy,
                        cx,
                        |this, _, cx| this.load_shortcut_options(cx),
                    ));
            }
            Some(Ok(options)) => options,
        };
        let enabled = !self.busy && !shortcut.choosing_directory;
        let destination_choices = [
            (Destination::Desktop, "shortcut-desktop", "Desktop"),
            (
                Destination::Applications,
                "shortcut-applications",
                if cfg!(windows) {
                    "Start Menu"
                } else {
                    "Applications"
                },
            ),
            (Destination::Other, "shortcut-other", "Other Folder…"),
        ];
        let destination = div()
            .id("shortcut-destination")
            .accessibility_id("shortcut-destination")
            .role(Role::RadioGroup)
            .aria_label("Destination")
            .flex()
            .flex_wrap()
            .gap_2()
            .children(destination_choices.into_iter().map(|(value, id, label)| {
                copy_option(
                    id,
                    label.into(),
                    shortcut.destination == value,
                    true,
                    enabled && value.available(options),
                    cx,
                    move |this, _, cx| this.select_shortcut_destination(value, cx),
                )
            }));
        let icon = shortcut
            .icon
            .as_ref()
            .unwrap_or(&shortcut.instance.icon_key);
        let icon_button = self.draft_icon_button(
            "shortcut-icon",
            "Choose an icon for the shortcut",
            icon,
            enabled,
            cx,
        );
        form()
            .child(field("Destination", destination))
            .when(shortcut.destination == Destination::Other, |body| {
                body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(shortcut_button(
                            "shortcut-choose-folder",
                            "Choose Folder…".into(),
                            enabled,
                            cx,
                            |this, _, cx| this.choose_shortcut_directory(cx),
                        ))
                        .when_some(shortcut.directory.as_ref(), |row, path| {
                            row.child(
                                subtitle(path.clone())
                                    .min_w_0()
                                    .id("shortcut-directory")
                                    .accessibility_id("shortcut-directory")
                                    .role(Role::Label)
                                    .aria_label(path.clone())
                                    .truncate(),
                            )
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(field("Icon", icon_button))
                    .child(field(
                        "Account",
                        self.shortcut_account_button(shortcut, enabled, cx),
                    )),
            )
            .child(self.shortcut_quick_play(shortcut, &options.worlds, enabled, cx))
    }

    fn shortcut_account_button(
        &self,
        shortcut: &ShortcutDialog,
        enabled: bool,
        cx: &Context<Self>,
    ) -> Div {
        let account = match &shortcut.profile_id {
            None => "Default Account".into(),
            Some(id) => self
                .profiles()
                .iter()
                .find(|profile| &profile.id == id)
                .map_or_else(
                    || "Account unavailable".into(),
                    |profile| profile.display_name(),
                ),
        };
        let open = enabled && shortcut.choosing_profile;
        let trigger =
            dropdown_trigger("shortcut-account", "Account".into(), account.into(), open).w_full();
        let trigger = if enabled {
            super::workspace_button_action(trigger, cx, |this, _, cx| {
                this.update_shortcut(cx, |shortcut| {
                    shortcut.choosing_profile = !shortcut.choosing_profile;
                })
            })
        } else {
            super::disabled_control(trigger.opacity(crate::workspace::theme::DISABLED_OPACITY))
        };
        let menu = open.then(|| {
            let profiles = std::iter::once((None, "Default Account".into())).chain(
                self.profiles()
                    .iter()
                    .filter(|profile| !profile.id.is_empty())
                    .map(|profile| (Some(profile.id.clone()), profile.display_name())),
            );
            div().child(
                div()
                    .id("shortcut-accounts")
                    .accessibility_id("shortcut-accounts")
                    .role(Role::RadioGroup)
                    .aria_label("Account")
                    .flex()
                    .flex_col()
                    .max_h(px(200.))
                    .overflow_y_scroll()
                    .children(profiles.enumerate().map(|(index, (id, label))| {
                        super::workspace_button_action(
                            menu_choice(
                                format!("shortcut-profile/{index}"),
                                label.into(),
                                shortcut.profile_id == id,
                            ),
                            cx,
                            move |this, window, cx| {
                                this.update_shortcut(cx, |shortcut| {
                                    shortcut.profile_id = id.clone();
                                    shortcut.choosing_profile = false;
                                });
                                if let Some(Dialog::Shortcut(shortcut)) = &this.dialog {
                                    window.focus(&shortcut.name.read(cx).focus_handle(), cx);
                                }
                            },
                        )
                    })),
            )
        });
        dropdown_menu(trigger, menu, 220., cx, Self::dismiss_shortcut_accounts)
    }

    pub(super) fn dismiss_shortcut_accounts(&mut self, cx: &mut Context<Self>) {
        if let Some(Dialog::Shortcut(shortcut)) = &mut self.dialog {
            shortcut.choosing_profile = false;
            cx.notify();
        }
    }

    fn shortcut_quick_play(
        &self,
        shortcut: &ShortcutDialog,
        worlds: &[crate::workspace::shortcut::ShortcutWorld],
        enabled: bool,
        cx: &Context<Self>,
    ) -> Div {
        let modes = [
            (QuickPlayChoice::None, "shortcut-quick-play-none", "None"),
            (QuickPlayChoice::World, "shortcut-quick-play-world", "World"),
            (
                QuickPlayChoice::Server,
                "shortcut-quick-play-server",
                "Server",
            ),
        ];
        let choices = div()
            .id("shortcut-quick-play")
            .accessibility_id("shortcut-quick-play")
            .role(Role::RadioGroup)
            .aria_label("Quick Play")
            .flex()
            .gap_2()
            .children(modes.into_iter().map(|(mode, id, label)| {
                copy_option(
                    id,
                    label.into(),
                    shortcut.quick_play == mode,
                    true,
                    enabled,
                    cx,
                    move |this, _, cx| {
                        this.update_shortcut(cx, |shortcut| shortcut.quick_play = mode)
                    },
                )
            }));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(field("Quick Play", choices))
            .map(|body| match shortcut.quick_play {
                QuickPlayChoice::None => body,
                QuickPlayChoice::World if worlds.is_empty() => body.child(shortcut_status(
                    "shortcut-worlds-empty",
                    "No compatible saved worlds are available.",
                )),
                QuickPlayChoice::World => {
                    body.child(choice_list("shortcut-worlds", "Saved worlds").children(
                        worlds.iter().enumerate().map(|(index, world)| {
                            let folder = world.folder.clone();
                            copy_option(
                                format!("shortcut-world/{index}"),
                                format!("{} [{}]", world.name, folder).into(),
                                shortcut.world.as_ref() == Some(&folder),
                                true,
                                enabled,
                                cx,
                                move |this, _, cx| {
                                    this.update_shortcut(cx, |shortcut| {
                                        shortcut.world = Some(folder.clone());
                                    });
                                },
                            )
                        }),
                    ))
                }
                QuickPlayChoice::Server => {
                    body.child(field("Server address", shortcut.server.clone()))
                }
            })
    }

    fn update_shortcut(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut ShortcutDialog),
    ) {
        if !self.busy
            && let Some(Dialog::Shortcut(shortcut)) = &mut self.dialog
        {
            update(shortcut);
            self.refresh_shortcut_suggestion(cx);
            self.dialog_error = None;
            cx.notify();
        }
    }
}

fn choice_list(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .accessibility_id(id)
        .role(Role::RadioGroup)
        .aria_label(label)
        .flex()
        .flex_col()
        .gap_1()
        .p_1()
        .max_h(px(110.))
        .overflow_y_scroll()
        .rounded(px(6.))
        .border_1()
        .border_color(color("window.border"))
}

fn subtitle(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(color("window.mutedText"))
        .child(text.into())
}

fn shortcut_status(id: &'static str, label: &'static str) -> Stateful<Div> {
    subtitle(label)
        .id(id)
        .accessibility_id(id)
        .role(Role::Status)
        .aria_label(label)
        .a11y_synthetic_children(|tree| tree.parent_node().set_live(accesskit::Live::Polite))
}

fn shortcut_button(
    id: &'static str,
    label: SharedString,
    enabled: bool,
    cx: &Context<Workspace>,
    activate: impl Fn(&mut Workspace, &mut gpui::Window, &mut Context<Workspace>) + Clone + 'static,
) -> Stateful<Div> {
    copy_action(
        div()
            .id(id)
            .accessibility_id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .flex()
            .flex_none()
            .min_w_0()
            .items_center()
            .gap_2()
            .h(px(30.))
            .px_2()
            .rounded(px(5.))
            .border_1()
            .border_color(color("window.border"))
            .bg(color("controls.field"))
            .child(div().flex_1().min_w_0().truncate().child(label)),
        enabled,
        cx,
        activate,
    )
}

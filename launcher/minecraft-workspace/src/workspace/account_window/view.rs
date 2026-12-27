use gpui::{
    AccessibleAction, Context, Div, ElementId, FontWeight, MouseButton, PromptLevel, Role,
    SharedString, Stateful, Window, div, img, prelude::*, px,
};

use super::{
    AccountsWindow, Page,
    chrome::{self, Symbol, tool},
    session::Notice,
};
use crate::{
    backend::{Account, AccountRecovery},
    icons::{glyph, icon},
    workspace::{
        drag_preview::{DragWithGrab, Grab, insertion_line},
        editor::{button, history_buttons},
        preferences::{shell, translate},
        scrollbar::with_scrollbar,
        theme::{self, color},
        view::disabled_control,
    },
};

const ACCOUNT_SIDEBAR_TITLEBAR_HEIGHT: f32 = 45.;

#[derive(Clone)]
struct AccountDrag {
    id: String,
    index: usize,
    name: SharedString,
    face: Option<std::sync::Arc<gpui::RenderImage>>,
    grab: Grab,
}

impl gpui::Render for AccountDrag {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let top = self.grab.origin(window.mouse_position()).y;
        let clearance = (px(ACCOUNT_SIDEBAR_TITLEBAR_HEIGHT) - top).max(px(0.));
        self.grab.preview_translated(
            div()
                .flex()
                .items_center()
                .gap_2()
                .rounded(px(8.))
                .border_1()
                .border_color(color("window.accent"))
                .bg(color("window.surface"))
                .text_color(color("window.text"))
                .px_3()
                .py_2()
                .child(account_avatar(self.face.clone()).size(px(24.)))
                .child(self.name.clone()),
            gpui::point(px(0.), clearance),
        )
    }
}

impl AccountsWindow {
    fn reorderable_row(
        &self,
        row: Stateful<Div>,
        index: usize,
        profile: &Account,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        if !self.session.can_reorder() {
            return row;
        }
        let target = profile.id.clone();
        let source = profile.id.clone();
        row.aria_keyshortcuts("Alt+ArrowUp Alt+ArrowDown")
            .on_grab_drag(
                AccountDrag {
                    id: profile.id.clone(),
                    index,
                    name: profile.name.clone().into(),
                    face: profile.face(),
                    grab: Grab::default(),
                },
                |drag, grab, _, cx| {
                    cx.new(|_| AccountDrag {
                        grab,
                        ..drag.clone()
                    })
                },
            )
            .drag_over::<AccountDrag>(move |style, drag, _, _| {
                if drag.index == index {
                    return style;
                }
                insertion_line(style, drag.index, index)
            })
            .on_drop(cx.listener(move |this, drag: &AccountDrag, _, cx| {
                this.move_account(&drag.id, &target, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                let mods = event.keystroke.modifiers;
                if !mods.alt || mods.platform || mods.control || mods.shift {
                    return;
                }
                let destination = match event.keystroke.key.as_str() {
                    "up" => index.checked_sub(1),
                    "down" => Some(index + 1),
                    _ => return,
                };
                cx.stop_propagation();
                if let Some(profile) = destination.and_then(|i| this.session.profiles().get(i)) {
                    let target = profile.id.clone();
                    this.move_account(&source, &target, cx);
                }
            }))
    }

    pub(super) fn account_sidebar(&self, cx: &Context<Self>) -> Div {
        let list = div()
            .id("account-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(5.))
            .overflow_y_scroll()
            .track_scroll(&self.session.scroll)
            .px(px(6.))
            .children(
                self.session
                    .profiles()
                    .iter()
                    .enumerate()
                    .map(|(index, profile)| {
                        let status = profile_status(profile);
                        let row = self.sidebar_row(
                            profile,
                            format!("account-profile/{index}").into(),
                            status,
                            cx,
                        );
                        self.reorderable_row(row, index, profile, cx)
                    }),
            );
        let add_enabled = self.session.can_sign_in();
        let offline_enabled = self.session.can_navigate() && self.session.accounts.is_some();
        theme::settings_sidebar()
            .child(
                div()
                    .h(px(ACCOUNT_SIDEBAR_TITLEBAR_HEIGHT))
                    .flex_none()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            )
            .child(with_scrollbar(
                "accounts-scroll",
                &self.session.scroll,
                list,
            ))
            .child(
                div()
                    .mx(px(10.))
                    .pb(px(22.))
                    .pt_2()
                    .flex_none()
                    .border_t_1()
                    .border_color(color("window.border"))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(control(
                        sidebar_add_button(
                            "add-offline-account",
                            "Add Offline Profile",
                            offline_enabled,
                            false,
                        ),
                        "add-offline-account",
                        offline_enabled,
                        cx,
                        |this, window, cx| {
                            this.open_page(Page::Offline, cx);
                            window.focus(&this.offline_name.read(cx).focus_handle(), cx);
                        },
                    ))
                    .child(control(
                        sidebar_add_button("add-account", "Add Account", add_enabled, true),
                        "add-account",
                        add_enabled,
                        cx,
                        |this, _, cx| this.start_sign_in(cx),
                    )),
            )
    }

    fn sidebar_row(
        &self,
        profile: &Account,
        accessibility_id: SharedString,
        status: &str,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let name: SharedString = profile.name.clone().into();
        let page = Page::Profile(profile.id.clone());
        let is_default = profile.id == self.session.active_id();
        let selected = self.page == page;
        let hint = if self.session.can_reorder() {
            format!(
                "{} · {}",
                name,
                translate("Drag to reorder or press Option + ↑ or ↓")
            )
            .into()
        } else {
            name.clone()
        };
        let description = if is_default {
            format!("{}, {}", translate(status), translate("Default Account")).into()
        } else {
            translate(status)
        };
        let color_key = match status {
            "Signed In" => "controls.signedIn",
            "Expired"
            | "Sign In Required"
            | "Sign In Unavailable"
            | "Offline"
            | "Timed Out"
            | "Refresh Failed" => "window.warning",
            _ => "window.mutedText",
        };
        div()
            .id((ElementId::from("account"), profile.id.clone()))
            .accessibility_id(accessibility_id)
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_description(description)
            .tooltip(chrome::hint(hint))
            .aria_selected(selected)
            .when(
                !self.session.can_navigate(),
                crate::workspace::view::disabled_control,
            )
            .flex()
            .flex_none()
            .h(px(58.))
            .items_center()
            .gap(px(10.))
            .pl(px(13.))
            .pr(px(9.))
            .rounded(px(9.))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(selected, |row| row.bg(color("sidebar.selection")))
            .when(self.session.can_navigate(), |row| {
                let view = cx.weak_entity();
                let click_page = page.clone();
                row.focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .when(!selected, |row| {
                        row.hover(|row| row.bg(color("controls.rowHover")))
                    })
                    .focus_visible(|row| row.border_color(color("window.accent")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.session.can_navigate() {
                            this.open_page(click_page.clone(), cx);
                        }
                    }))
                    .on_a11y_action(gpui::AccessibleAction::Click, move |_, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            if this.session.can_navigate() {
                                this.open_page(page.clone(), cx);
                            }
                        });
                    })
            })
            .child(avatar(profile))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(if name.chars().count() > 11 { 13. } else { 16. }))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .size(px(9.))
                                    .flex_none()
                                    .rounded_full()
                                    .bg(color(color_key)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_color(color("window.mutedText"))
                                    .text_size(px(12.))
                                    .line_height(px(15.))
                                    .child(translate(status)),
                            ),
                    ),
            )
            .when(is_default, |row| {
                row.child(
                    glyph("check", color("window.accent").into())
                        .size(px(17.))
                        .flex_none(),
                )
            })
    }

    pub(super) fn account_content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let header = self.header(cx);
        let body = self.account_body(window, cx);
        shell::page(header, body)
            .ml(px(16.))
            .mr(px(13.))
            .pb(px(19.))
            .gap_3()
    }

    fn account_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let selected = self.selected_profile().cloned();
        let main = div().flex().flex_col().min_w_0().flex_1().gap_3();
        if self.page == Page::SignIn {
            main.child(self.sign_in_start(cx))
        } else if self.page == Page::Offline {
            main.child(self.offline_form(cx))
        } else if let Some(profile) = selected {
            if profile.offline {
                return main.child(self.offline_details(&profile, cx));
            }
            main.child(self.account_recovery(&profile, cx))
                .child(self.appearance(&profile, window, cx))
        } else {
            main.child(self.sign_in_start(cx))
        }
    }

    fn account_recovery(&self, profile: &Account, cx: &Context<Self>) -> Div {
        let row = div().flex().flex_none().h(px(36.)).items_center().gap_2();
        if let Some(refresh) = self
            .session
            .refresh
            .as_ref()
            .filter(|r| r.account_id == profile.id)
        {
            let enabled = !refresh.cancelling;
            return row.justify_end().child(control(
                button("cancel-account-refresh", "Cancel Refresh", enabled),
                "cancel-account-refresh",
                enabled,
                cx,
                |this, _, cx| this.cancel_refresh(cx),
            ));
        }
        let (message, retry, sign_in) = match profile.status.as_deref() {
            Some("Expired") => ("Your Microsoft sign-in has expired.", false, true),
            Some("Sign In Required") => {
                ("Sign in again to use this Microsoft account.", false, true)
            }
            Some("Offline") => ("Check your connection and try again.", true, false),
            Some("Timed Out") => ("Account refresh timed out.", true, false),
            Some("Refresh Failed") => ("Could not refresh this account.", true, true),
            Some("Sign In Unavailable") => (
                "Microsoft sign-in requires a configured app registration.",
                false,
                false,
            ),
            _ => return row,
        };
        let text = translate(message);
        let can_retry = self.session.can_refresh(profile);
        let can_sign_in = self.session.can_sign_in() && self.session.sign_in.is_none();
        let retry_id = profile.id.clone();
        let account_id = profile.id.clone();
        row.child(
            div()
                .id("account-recovery-status")
                .accessibility_id("account-recovery-status")
                .role(Role::Alert)
                .aria_label(text.clone())
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(color("window.warning"))
                .text_size(px(12.))
                .tooltip(chrome::hint(text.clone()))
                .child(text),
        )
        .when(retry, |row| {
            row.child(control(
                button("retry-account-refresh", "Retry", can_retry),
                "retry-account-refresh",
                can_retry,
                cx,
                move |this, _, cx| this.refresh_account(&retry_id, cx),
            ))
        })
        .when(sign_in, |row| {
            row.child(control(
                button("reauthenticate", "Sign In Again", can_sign_in),
                "reauthenticate",
                can_sign_in,
                cx,
                move |this, _, cx| {
                    if this
                        .selected_profile()
                        .is_some_and(|profile| profile.id == account_id)
                    {
                        this.recover_account(
                            AccountRecovery::Reauthenticate {
                                account_id: account_id.clone(),
                            },
                            cx,
                        );
                    }
                },
            ))
        })
    }

    pub(super) fn selected_profile(&self) -> Option<&Account> {
        let Page::Profile(id) = &self.page else {
            return None;
        };
        self.session
            .profiles()
            .iter()
            .find(|account| account.id == *id)
    }

    fn header(&self, cx: &Context<Self>) -> Div {
        let notice: Option<(SharedString, bool)> = self
            .session
            .operation
            .map(|op| (translate(op), false))
            .or_else(|| match self.session.notice.as_ref() {
                Some(Notice::Status(message)) => Some((translate(message), false)),
                Some(Notice::Error(error)) => Some((error.clone().into(), true)),
                None if self.session.backend.is_none() => {
                    Some((translate("Account service unavailable."), true))
                }
                None => None,
            });
        let selected_id = self
            .selected_profile()
            .filter(|p| !p.offline)
            .map(|account| account.id.clone());
        let has_options = selected_id.is_some();
        let can_navigate = self.session.can_navigate();
        let enabled = !self.session.busy && self.session.sign_in.is_none();
        shell::header_row()
            .child(history_buttons(
                can_navigate && !self.back.is_empty(),
                can_navigate && !self.forward.is_empty(),
                cx,
                Self::navigate_history,
            ))
            .child(
                div()
                    .id("accounts-heading")
                    .flex_none()
                    .role(Role::Heading)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(15.))
                    .child(translate("Accounts")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .when_some(notice, |area, (text, error)| {
                        area.child(
                            div()
                                .id("accounts-status")
                                .accessibility_id("accounts-status")
                                .role(Role::Status)
                                .aria_label(text.clone())
                                .min_w_0()
                                .truncate()
                                .text_color(color(if error {
                                    "window.danger"
                                } else {
                                    "window.accent"
                                }))
                                .text_size(px(12.))
                                .tooltip(chrome::hint(text.clone()))
                                .child(text),
                        )
                    }),
            )
            .when_some(selected_id, |row, id| {
                let can_refresh = self
                    .selected_profile()
                    .is_some_and(|p| self.session.can_refresh(p));
                row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(control(
                            tool(
                                "refresh-account",
                                "Refresh Account",
                                Symbol::Refresh,
                                true,
                                can_refresh,
                            )
                            .occlude(),
                            "refresh-account",
                            can_refresh,
                            cx,
                            move |this, _, cx| this.refresh_account(&id, cx),
                        ))
                        .child(div().w(px(1.)).h(px(18.)).bg(color("window.border"))),
                )
            })
            .when(has_options, |row| {
                row.child(crate::workspace::view::context_menu::trigger(
                    tool(
                        "account-options",
                        "Account Options",
                        Symbol::More,
                        false,
                        enabled,
                    )
                    .occlude(),
                    "account-options",
                    enabled,
                    self.popup_menu.is_some(),
                    cx,
                    Self::account_options,
                ))
            })
    }

    fn account_options(
        &mut self,
        at: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(profile) = self.selected_profile() else {
            return;
        };
        let id = profile.id.clone();
        let profile_name = profile.name.clone();
        let checked = id == self.session.active_id();
        let can_set_default = profile.owns_minecraft && !checked;
        use crate::workspace::view::context_menu::{Item, Popup};
        let items = vec![
            Item {
                checked,
                ..Item::new(
                    "set-default",
                    translate("Set Default"),
                    None,
                    can_set_default,
                )
            },
            Item::new("sign-out", translate("Sign Out…"), None, true),
        ];
        let page = self.page.clone();
        self.popup_menu = Popup::open(
            "account-options-menu",
            translate("Account Options"),
            at,
            items,
            window,
            cx,
            move |this, choice, window, cx| {
                if this.page != page
                    || this.session.busy
                    || !this
                        .selected_profile()
                        .is_some_and(|profile| profile.id == id)
                {
                    return;
                }
                match choice {
                    0 if can_set_default => this.select_account(&id, cx),
                    1 => this.confirm_sign_out(id.clone(), &profile_name, window, cx),
                    _ => {}
                }
            },
        );
    }

    fn confirm_sign_out(
        &self,
        id: String,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prompt = window.prompt(
            PromptLevel::Warning,
            &translate("Sign out of {name}?").replace("{name}", name),
            Some(&translate(
                "This removes the saved sign-in from this launcher.",
            )),
            &[translate("Cancel").as_ref(), translate("Sign Out").as_ref()],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if prompt.await == Ok(1) {
                let _ = view.update(cx, |this, cx| {
                    if this.page == Page::Profile(id.clone()) {
                        this.remove_account(&id, cx);
                    }
                });
            }
        })
        .detach();
    }
}

fn avatar(profile: &Account) -> Div {
    account_avatar(profile.face())
}

fn account_avatar(face: Option<std::sync::Arc<gpui::RenderImage>>) -> Div {
    face.map_or_else(
        || icon("noaccount"),
        |face| div().overflow_hidden().child(img(face).size_full()),
    )
    .size(px(36.))
    .flex_none()
    .rounded(px(4.))
}

fn profile_status(profile: &Account) -> &str {
    match profile.status.as_deref() {
        None | Some("Signed In") if !profile.owns_minecraft => "No Java Edition license",
        Some(status) => status,
        None => "Signed In",
    }
}

pub(super) fn control(
    button: Stateful<Div>,
    id: impl Into<gpui::SharedString>,
    enabled: bool,
    cx: &Context<AccountsWindow>,
    action: impl Fn(&mut AccountsWindow, &mut Window, &mut Context<AccountsWindow>) + Clone + 'static,
) -> Stateful<Div> {
    let button = button.accessibility_id(id);
    if !enabled {
        return disabled_control(button);
    }
    let view = cx.weak_entity();
    let click = action.clone();
    button
        .on_click(cx.listener(move |this, _, window, cx| click(this, window, cx)))
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            let _ = view.update(cx, |this, cx| action(this, window, cx));
        })
}

pub(super) fn account_button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    accent: bool,
) -> gpui::Stateful<Div> {
    account_button_frame(id, label, enabled, accent).child(translate(label))
}

fn sidebar_add_button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    accent: bool,
) -> Stateful<Div> {
    account_button_frame(id, label, enabled, accent)
        .gap_2()
        .child(crate::icons::inherited_glyph("add-account").size(px(14.)))
        .child(translate(label))
}

fn account_button_frame(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    accent: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(translate(label))
        .h(px(32.))
        .px_3()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .border_1()
        .border_color(color("window.border"))
        .bg(color(if accent {
            "window.accent"
        } else {
            "controls.button"
        }))
        .when(accent, |button| {
            button.text_color(color("controls.primaryText"))
        })
        .font_weight(FontWeight::MEDIUM)
        .when(enabled, |button| {
            let style = if accent {
                theme::ButtonStyle::Primary
            } else {
                theme::ButtonStyle::Control
            };
            style
                .interactive(button.focusable().tab_stop(true).cursor_pointer())
                .focus_visible(|button| button.border_color(color("controls.focus")))
        })
        .when(!enabled, |button| {
            button.opacity(crate::workspace::theme::DISABLED_OPACITY)
        })
}

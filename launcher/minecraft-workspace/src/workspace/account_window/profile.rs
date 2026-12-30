use super::{
    AccountsWindow,
    offline::valid_name,
    view::{account_button, control},
};
use crate::backend::Backend;
use crate::workspace::{input::TextInput, preferences::translate, theme::color};
use gpui::{Context, Div, Entity, FontWeight, Role, Task, div, prelude::*, px};
use sheep_engine::ProfileName;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum NameState {
    Empty,
    Invalid,
    Checking,
    Available,
    Taken,
    Disallowed,
    Failed,
    Creating,
}

impl NameState {
    fn checked(status: Option<&str>) -> Self {
        match status {
            Some("AVAILABLE") => Self::Available,
            Some("DUPLICATE") => Self::Taken,
            Some("NOT_ALLOWED") => Self::Disallowed,
            _ => Self::Failed,
        }
    }

    fn feedback(self) -> (&'static str, &'static str) {
        match self {
            Self::Empty => ("", "window.mutedText"),
            Self::Invalid => ("Use 3–16 letters, numbers or underscores.", "window.danger"),
            Self::Checking => ("Checking availability…", "window.warning"),
            Self::Available => ("Name available", "window.success"),
            Self::Taken => ("This Minecraft name is already taken.", "window.danger"),
            Self::Disallowed => ("This Minecraft name is not allowed.", "window.danger"),
            Self::Failed => ("Could not check this name.", "window.danger"),
            Self::Creating => ("Creating Minecraft profile…", "window.mutedText"),
        }
    }
}

pub(super) struct ProfileSetup {
    name: Entity<TextInput>,
    focused: bool,
    state: NameState,
    checked_name: String,
    check: Option<Task<()>>,
}

impl ProfileSetup {
    pub(super) fn creating(&self) -> bool {
        self.state == NameState::Creating
    }

    pub(super) fn new(cx: &mut Context<AccountsWindow>) -> Self {
        let name = cx.new(|cx| {
            TextInput::new("", "Minecraft name", cx)
                .accessible_id("profile-setup-name")
                .accessible_label("Minecraft name")
        });
        cx.observe(&name, |this, input, cx| {
            let name = input.read(cx).value().to_owned();
            this.check_profile_name(name, cx);
        })
        .detach();
        Self {
            name,
            focused: false,
            state: NameState::Empty,
            checked_name: String::new(),
            check: None,
        }
    }
}

impl AccountsWindow {
    pub(super) fn profile_setup(&mut self) -> Option<&mut ProfileSetup> {
        self.session.sign_in.as_mut()?.profile.as_mut()
    }

    fn check_profile_name(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(backend) = self.session.backend.clone() else {
            return;
        };
        let Some(sign_in) = &mut self.session.sign_in else {
            return;
        };
        let Some(profile) = &mut sign_in.profile else {
            return;
        };
        if profile.checked_name == name || profile.state == NameState::Creating {
            return;
        }
        profile.checked_name.clone_from(&name);
        profile.check = None;
        profile.state = if name.is_empty() {
            NameState::Empty
        } else if !valid_name(&name) {
            NameState::Invalid
        } else {
            let id = sign_in.id.clone();
            profile.check = Some(cx.spawn(async move |view, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let response = backend
                    .run(
                        Backend::accounts_profile_check,
                        ProfileName {
                            login_id: id,
                            name: name.clone(),
                        },
                    )
                    .await;
                let status = response.as_deref().ok();
                let _ = view.update(cx, |this, cx| {
                    if let Some(profile) = this.profile_setup()
                        && profile.checked_name == name
                        && profile.state == NameState::Checking
                    {
                        profile.state = NameState::checked(status);
                        cx.notify();
                    }
                });
            }));
            NameState::Checking
        };
        cx.notify();
    }

    fn create_profile(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(backend) = self.session.backend.clone() else {
            return;
        };
        let Some(sign_in) = &mut self.session.sign_in else {
            return;
        };
        let Some(profile) = &mut sign_in.profile else {
            return;
        };
        if profile.state != NameState::Available
            || profile.name.read(cx).value() != profile.checked_name
        {
            return;
        }
        profile.state = NameState::Creating;
        window.focus(&self.focus, cx);
        let request = ProfileName {
            login_id: sign_in.id.clone(),
            name: profile.checked_name.clone(),
        };
        self.session.login_request = Some(cx.spawn(async move |view, cx| {
            let result = backend
                .run(Backend::accounts_profile_create, request)
                .await
                .and_then(crate::backend::Accounts::from_snapshot);
            let _ = view.update(cx, |this, cx| {
                if let Some(sign_in) = &mut this.session.sign_in {
                    sign_in.profile = None;
                    this.receive_accounts(&backend, result, cx);
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn profile_popup(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let profile = self.profile_setup()?;
        if !profile.focused {
            window.focus(&profile.name.read(cx).focus_handle(), cx);
            profile.focused = true;
        }
        let title = translate("Choose Minecraft name");
        let (feedback, tint) = profile.state.feedback();
        let creating = profile.state == NameState::Creating;
        let retry = profile.state == NameState::Failed;
        let available = profile.state == NameState::Available
            && profile.name.read(cx).value() == profile.checked_name;
        let name = profile.name.clone();
        let field = if creating {
            div()
                .id("profile-setup-submitted")
                .accessibility_id("profile-setup-submitted")
                .role(Role::Label)
                .aria_label(translate("Minecraft name"))
                .child(profile.checked_name.clone())
                .into_any_element()
        } else {
            div()
                .w_full()
                .child(name)
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter"
                        && !event.is_held
                        && !event.keystroke.modifiers.modified()
                    {
                        this.create_profile(window, cx);
                        cx.stop_propagation();
                    }
                }))
                .into_any_element()
        };
        let dialog = div()
            .id("profile-setup")
            .accessibility_id("profile-setup")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .a11y_synthetic_children(|tree| tree.parent_node().set_modal())
            .tab_group()
            .w(px(420.))
            .max_w_full()
            .rounded(px(12.))
            .border_1()
            .border_color(color("window.border"))
            .bg(color("window.settingsBackground"))
            .text_color(color("controls.text"))
            .when(crate::workspace::theme::shadows(), |dialog| {
                dialog.shadow_lg()
            })
            .flex()
            .flex_col()
            .justify_center()
            .gap_3()
            .p_4()
            .child(
                div()
                    .id("profile-setup-heading")
                    .accessibility_id("profile-setup-heading")
                    .role(Role::Heading)
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(div().text_color(color("window.mutedText")).child(translate(
                "You just need to take one more step to be able to play Minecraft on this account.",
            )))
            .child(
                div()
                    .h(px(32.))
                    .line_height(px(22.))
                    .flex()
                    .items_center()
                    .child(field),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        div()
                            .id("profile-setup-status")
                            .accessibility_id("profile-setup-status")
                            .role(Role::Status)
                            .aria_label(translate(feedback))
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(color(tint))
                            .child(translate(feedback)),
                    )
                    .when(retry, |buttons| {
                        buttons.child(control(
                            account_button("profile-setup-retry", "Retry", true, false),
                            "profile-setup-retry",
                            true,
                            cx,
                            |this, _, cx| {
                                if let Some(profile) = this.profile_setup()
                                    && profile.state == NameState::Failed
                                {
                                    let name = std::mem::take(&mut profile.checked_name);
                                    this.check_profile_name(name, cx);
                                }
                            },
                        ))
                    })
                    .child(control(
                        account_button("profile-setup-cancel", "Cancel", !creating, false),
                        "profile-setup-cancel",
                        !creating,
                        cx,
                        |this, window, cx| {
                            window.focus(&this.focus, cx);
                            this.dismiss_sign_in(cx);
                        },
                    ))
                    .child(control(
                        account_button("profile-setup-confirm", "OK", available, true),
                        "profile-setup-confirm",
                        available,
                        cx,
                        |this, window, cx| this.create_profile(window, cx),
                    )),
            );
        Some(crate::workspace::editor::undimmed_modal(dialog))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_explicit_available_response_enables_confirmation() {
        assert!(NameState::checked(Some("AVAILABLE")) == NameState::Available);
        assert!(NameState::checked(Some("DUPLICATE")) == NameState::Taken);
        assert!(NameState::checked(Some("NOT_ALLOWED")) == NameState::Disallowed);
        assert!(NameState::checked(None) == NameState::Failed);
        assert!(NameState::checked(Some("unknown")) == NameState::Failed);
    }
}

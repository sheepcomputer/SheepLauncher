mod chrome;
pub(super) use chrome::{hint_above, hint_below};
mod login;
pub(super) mod offline;
mod preview;
mod profile;
mod session;
mod skins;
mod stage;
mod view;
mod wardrobe;

use gpui::{
    Context, FocusHandle, Render, TitlebarOptions, WeakEntity, Window, WindowHandle, WindowOptions,
    div, point, prelude::*, px,
};

use super::{Workspace, theme};
use crate::{CloseAuxiliaryWindow, platform};

impl Workspace {
    pub(super) fn open_accounts(&mut self, cx: &mut Context<Self>) {
        self.open_accounts_for_login(None, cx);
    }

    pub(super) fn open_accounts_for_login(
        &mut self,
        recovery: Option<crate::backend::AccountRecovery>,
        cx: &mut Context<Self>,
    ) {
        if self.opening_accounts {
            return;
        }
        if let Some(handle) = self.accounts_window
            && handle
                .update(cx, |view, window, cx| {
                    if let Some(request) = recovery.clone() {
                        view.recover_account(request, cx);
                    }
                    cx.activate(true);
                    window.activate_window();
                })
                .is_ok()
        {
            return;
        }
        self.opening_accounts = true;
        let owner = cx.weak_entity();
        let size_options = platform::settings_window_options(px(665.), px(552.), cx);
        let pending = cx.open_window(
            WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Minecraft Accounts".into()),
                    appears_transparent: true,
                    traffic_light_position: (!cfg!(windows)).then(|| point(px(20.), px(19.))),
                }),
                is_minimizable: false,
                app_owns_titlebar_drag: true,
                ..size_options
            },
            move |window, app| {
                #[cfg(windows)]
                crate::platform::round_window(window);
                platform::configure_settings_window(window, platform::SettingsWindow::Accounts);
                app.new(|cx| {
                    let mut view = AccountsWindow::new(owner, window, cx);
                    if let Some(request) = recovery {
                        view.recover_account(request, cx);
                    }
                    view
                })
            },
        );
        cx.spawn(async move |workspace, cx| {
            let result = pending.await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.opening_accounts = false;
                match result {
                    Ok(handle) => workspace.accounts_window = Some(handle),
                    Err(error) => workspace.report_error(error.to_string(), cx),
                }
            });
        })
        .detach();
    }
}

pub(super) struct AccountsWindow {
    background: Option<gpui::WindowBackgroundAppearance>,
    focus: FocusHandle,
    popup_menu: Option<super::view::context_menu::Popup<Self>>,
    page: Page,
    back: Vec<Page>,
    forward: Vec<Page>,
    session: session::Session,
    sign_in_window: Option<WindowHandle<login::SignInWindow>>,
    opening_sign_in: bool,
    wardrobe: wardrobe::Wardrobe,
    dismissals: super::notification::Dismissals,
    offline_name: gpui::Entity<super::TextInput>,
    confirm_removal: bool,
}

#[derive(Clone, PartialEq, Eq)]
enum Page {
    SignIn,
    Offline,
    Profile(String),
}

impl AccountsWindow {
    fn new(owner: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let accounts = cx.weak_entity();
        window.on_window_should_close(cx, move |_, app| {
            accounts
                .update(app, |this, _| !this.session.creating_profile())
                .unwrap_or(true)
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.activate(true);
        window.activate_window();
        let workspace = owner.upgrade();
        let backend = workspace
            .as_ref()
            .and_then(|workspace| workspace.read(cx).sheep_backend().cloned());
        let offline_name = cx.new(|cx| {
            super::TextInput::new("", "Player name", cx)
                .accessible_id("offline-name")
                .accessible_label("Offline player name")
        });
        cx.observe(&offline_name, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            offline_name,
            confirm_removal: false,
            background: None,
            focus,
            popup_menu: None,
            page: Page::SignIn,
            back: Vec::new(),
            forward: Vec::new(),
            session: session::Session::new(owner),
            sign_in_window: None,
            opening_sign_in: false,
            wardrobe: wardrobe::Wardrobe::new(cx),
            dismissals: Default::default(),
        };
        if let Some(workspace) = workspace {
            this.wardrobe
                .set_directory(workspace.read(cx).sheep.skins_directory.clone(), cx);
            cx.observe(&workspace, |this, workspace, cx| {
                this.wardrobe
                    .set_directory(workspace.read(cx).sheep.skins_directory.clone(), cx);
                this.set_backend(workspace.read(cx).sheep_backend().cloned(), cx);
            })
            .detach();
        }
        cx.on_release(|this, cx| {
            this.close_session(cx);
            this.wardrobe.release(cx);
        })
        .detach();
        this.set_backend(backend, cx);
        this
    }

    fn open_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page {
            self.back.push(self.page.clone());
            self.forward.clear();
            self.show_page(page, cx);
        }
    }

    fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.popup_menu = None;
        if page != Page::SignIn {
            self.dismiss_sign_in(cx);
        }
        self.confirm_removal = false;
        if self.page == Page::Offline {
            self.offline_name
                .update(cx, |input, cx| input.set_value(String::new(), cx));
        }
        self.session.error = None;
        if let Some(index) = self
            .session
            .profiles()
            .iter()
            .position(|account| matches!(&page, Page::Profile(id) if *id == account.id))
        {
            self.session.scroll.scroll_to_item(index);
        }
        self.page = page;
        cx.notify();
    }

    fn navigate_history(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.session.can_navigate() {
            return;
        }
        let (from, to) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        if let Some(page) = from.pop() {
            to.push(self.page.clone());
            self.show_page(page, cx);
            window.focus(&self.focus, cx);
        }
    }
}

impl Render for AccountsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::sync_background(window, &mut self.background);
        div()
            .size_full()
            .flex()
            .track_focus(&self.focus)
            .key_context("AuxiliaryWindow")
            .bg(theme::color("window.settingsBackground"))
            .text_color(theme::color("controls.text"))
            .text_size(px(13.))
            .when_some(theme::font_family(), |root, font| root.font_family(font))
            .on_action(cx.listener(|this, _: &super::CloseTab, w, _| {
                if !this.session.creating_profile() {
                    w.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &CloseAuxiliaryWindow, w, _| {
                if !this.session.creating_profile() {
                    w.remove_window();
                }
            }))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.profile_setup().is_some() {
                    window.focus(&this.focus, cx);
                    this.dismiss_sign_in(cx);
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.key == "escape" && cx.has_active_drag() {
                    cx.stop_active_drag(window);
                    cx.stop_propagation();
                    return;
                }
                if crate::workspace::input::shortcut(event.keystroke.modifiers) {
                    match event.keystroke.key.as_str() {
                        "[" => this.navigate_history(false, window, cx),
                        "]" => this.navigate_history(true, window, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }
            }))
            .child(super::preferences::shell::titlebar(
                super::preferences::shell::HEADER_HEIGHT,
            ))
            .child(self.account_sidebar(cx))
            .children(
                self.popup_menu
                    .as_ref()
                    .map(|menu| menu.render(window, cx, |view| &mut view.popup_menu)),
            )
            .child(self.account_content(window, cx))
            .children(self.account_notification(cx).map(gpui::deferred))
            .children(self.profile_popup(window, cx).map(gpui::deferred))
    }
}

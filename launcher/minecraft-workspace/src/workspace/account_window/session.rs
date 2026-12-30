use gpui::{App, Context, RenderImage, ScrollHandle, Task, WeakEntity};
pub(super) use sheep_engine::SignInMethod;
use sheep_engine::{AccountEdit, LoginRequest, RefreshRequest, SkinChange};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use super::{AccountsWindow, Page, Workspace};
use crate::backend::{Account, AccountRecovery, Accounts, Backend, Login, queued_accounts};

pub(super) struct Session {
    pub(super) owner: WeakEntity<Workspace>,
    pub(super) backend: Option<Arc<Backend>>,
    pub(super) accounts: Option<Accounts>,
    pub(super) scroll: ScrollHandle,
    pub(super) sign_in: Option<SignIn>,
    pub(super) error: Option<String>,
    pub(super) busy: bool,
    pub(super) refresh: Option<ManualRefresh>,
    pub(super) login_request: Option<Task<()>>,
    canceling: Option<String>,
    recovery: Option<AccountRecovery>,
    restart_after_cancel: Option<SignInMethod>,
    reload_after_request: bool,
}

pub(super) struct ManualRefresh {
    pub(super) account_id: String,
    id: String,
    pub(super) cancelling: bool,
    completed: Option<(Result<Accounts, String>, Option<String>)>,
}

fn operation_id() -> String {
    static NEXT_OPERATION: AtomicU64 = AtomicU64::new(1);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let sequence = NEXT_OPERATION.fetch_add(1, Ordering::Relaxed);
    format!("{}-{now}-{sequence}", std::process::id())
}

pub(super) struct SignIn {
    pub(super) id: String,
    pub(super) profile: Option<super::profile::ProfileSetup>,
    pub(super) method: SignInMethod,
    pub(super) login: Option<Login>,
    pub(super) error: Option<String>,
    pub(super) qr: Option<(String, Arc<RenderImage>)>,
}

impl SignIn {
    pub(super) fn pending(&self) -> bool {
        self.error.is_none()
    }

    fn drop_qr(&mut self, cx: &mut App) {
        if let Some((_, image)) = self.qr.take() {
            cx.drop_image(image, None);
        }
    }
}

impl Session {
    pub(super) fn new(owner: WeakEntity<Workspace>) -> Self {
        Self {
            owner,
            backend: None,
            accounts: None,
            scroll: ScrollHandle::new(),
            sign_in: None,
            error: Some(
                super::super::preferences::translate("Account service unavailable.").to_string(),
            ),
            busy: false,
            refresh: None,
            login_request: None,
            canceling: None,
            recovery: None,
            restart_after_cancel: None,
            reload_after_request: false,
        }
    }

    pub(super) fn active_id(&self) -> &str {
        self.accounts
            .as_ref()
            .map_or("", |accounts| accounts.active_id.as_str())
    }

    pub(super) fn reauthenticating(&self) -> bool {
        matches!(self.recovery, Some(AccountRecovery::Reauthenticate { .. }))
    }

    pub(super) fn profiles(&self) -> &[Account] {
        self.accounts
            .as_ref()
            .map_or(&[], |accounts| accounts.accounts.as_slice())
    }

    pub(super) fn can_reorder(&self) -> bool {
        self.backend.is_some() && !self.busy && self.sign_in.is_none() && self.profiles().len() > 1
    }

    pub(super) fn can_navigate(&self) -> bool {
        !self
            .sign_in
            .as_ref()
            .is_some_and(|sign_in| sign_in.profile.is_some())
            && (!self.busy || self.sign_in.as_ref().is_some_and(SignIn::pending))
    }

    pub(super) fn creating_profile(&self) -> bool {
        self.sign_in
            .as_ref()
            .and_then(|sign_in| sign_in.profile.as_ref())
            .is_some_and(|profile| profile.creating())
    }

    pub(super) fn can_sign_in(&self) -> bool {
        !self.busy
            && self
                .sign_in
                .as_ref()
                .is_none_or(|sign_in| !sign_in.pending())
            && self
                .accounts
                .as_ref()
                .is_some_and(|accounts| accounts.configured)
    }

    pub(super) fn can_refresh(&self, profile: &Account) -> bool {
        self.can_sign_in()
            && self.sign_in.is_none()
            && !profile.offline
            && !matches!(
                profile.status.as_deref(),
                Some("Expired" | "Sign In Required" | "Sign In Unavailable")
            )
    }
}

impl AccountsWindow {
    pub(super) fn set_backend(&mut self, next: Option<Arc<Backend>>, cx: &mut Context<Self>) {
        match (&self.session.backend, &next) {
            (None, None) => return,
            (Some(old), Some(new)) if Arc::ptr_eq(old, new) => return,
            _ => {}
        }
        let _ = self.release_sign_in();
        self.release_refresh();
        if let Some(sign_in) = self.session.sign_in.as_mut() {
            sign_in.drop_qr(cx);
        }
        self.session.recovery = None;
        self.session.backend = next;
        self.session.accounts = None;
        self.session.sign_in = None;
        self.close_sign_in_window(cx);
        self.session.error = self.session.backend.is_none().then(|| {
            super::super::preferences::translate("Account service unavailable.").to_string()
        });
        self.session.busy = false;
        self.session.refresh = None;
        self.session.canceling = None;
        self.session.restart_after_cancel = None;
        self.session.reload_after_request = false;
        self.refresh_accounts(cx);
        cx.notify();
    }

    pub(super) fn refresh_accounts(&mut self, cx: &mut Context<Self>) {
        self.request_accounts(AccountAction::List, cx);
    }

    pub(in crate::workspace) fn reload_accounts(&mut self, cx: &mut Context<Self>) {
        if self.session.sign_in.as_ref().is_some_and(SignIn::pending) {
            return;
        }
        if self.session.busy {
            self.session.reload_after_request = true;
        } else {
            self.refresh_accounts(cx);
        }
    }

    pub(super) fn refresh_account(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self
            .selected_profile()
            .is_some_and(|profile| profile.id == id && self.session.can_refresh(profile))
        {
            return;
        }
        let refresh_id = operation_id();
        self.session.refresh = Some(ManualRefresh {
            account_id: id.to_owned(),
            id: refresh_id.clone(),
            cancelling: false,
            completed: None,
        });
        self.request_accounts(
            AccountAction::Refresh(RefreshRequest {
                account_id: id.into(),
                refresh_id,
            }),
            cx,
        );
    }

    pub(super) fn cancel_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(backend) = self.session.backend.clone() else {
            return;
        };
        let Some(refresh) = self.session.refresh.as_mut().filter(|r| !r.cancelling) else {
            return;
        };
        refresh.cancelling = true;
        let id = refresh.id.clone();
        let queued = backend.queue_cancel_refresh(RefreshRequest {
            account_id: refresh.account_id.clone(),
            refresh_id: id.clone(),
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = queued_accounts(queued).await;
            let _ = view.update(cx, |this, cx| {
                let Some(refresh) = this.session.refresh.as_mut().filter(|r| r.id == id) else {
                    return;
                };
                match result {
                    Ok(snapshot) => this.finish_refresh(&backend, Ok(snapshot), None, cx),
                    Err(error) => {
                        if let Some((response, failure)) = refresh.completed.take() {
                            this.finish_refresh(&backend, response, failure, cx);
                        } else {
                            refresh.cancelling = false;
                            this.session.error = Some(error);
                            cx.notify();
                        }
                    }
                }
            });
        })
        .detach();
    }

    fn finish_refresh(
        &mut self,
        backend: &Arc<Backend>,
        response: Result<Accounts, String>,
        failure: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.session.refresh = None;
        self.receive_accounts(backend, response, cx);
        if let Some(error) = failure {
            self.session.error = Some(error);
        }
        if std::mem::take(&mut self.session.reload_after_request) {
            self.reload_accounts(cx);
        }
    }

    pub(super) fn select_account(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.session.sign_in.as_ref().is_some_and(SignIn::pending) {
            return;
        }
        self.dismiss_sign_in(cx);
        if id == self.session.active_id() {
            cx.notify();
            return;
        }
        self.request_accounts(AccountAction::Edit(AccountEdit::Select(id.into())), cx);
    }

    pub(super) fn move_account(&mut self, source: &str, target: &str, cx: &mut Context<Self>) {
        if source == target || !self.session.can_reorder() {
            return;
        }
        let profiles = self.session.profiles();
        if !profiles.iter().any(|p| p.id == source) || !profiles.iter().any(|p| p.id == target) {
            return;
        }
        self.request_accounts(
            AccountAction::Edit(AccountEdit::Move {
                account_id: source.into(),
                target_id: target.into(),
            }),
            cx,
        );
    }

    pub(super) fn remove_account(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.session.busy || self.session.sign_in.is_some() {
            return;
        }
        self.request_accounts(AccountAction::Edit(AccountEdit::Remove(id.into())), cx);
    }

    pub(super) fn recover_account(&mut self, request: AccountRecovery, cx: &mut Context<Self>) {
        if self.session.sign_in.is_some() || (self.session.busy && self.session.accounts.is_some())
        {
            self.session.error =
                Some("Finish the current account operation, then launch again.".into());
            cx.notify();
            return;
        }
        self.session.recovery = Some(request);
        if !self.session.busy {
            self.begin_recovery(cx);
        }
    }

    fn begin_recovery(&mut self, cx: &mut Context<Self>) {
        if !self.session.can_sign_in() {
            self.session.recovery = None;
            return;
        }
        if let Some(AccountRecovery::Reauthenticate { account_id }) = &self.session.recovery {
            if !self
                .session
                .profiles()
                .iter()
                .any(|p| p.id == *account_id && !p.offline)
            {
                self.session.recovery = None;
                self.session.error = Some("The selected Microsoft account is unavailable.".into());
                cx.notify();
                return;
            }
            let target = Page::Profile(account_id.clone());
            let recovery = self.session.recovery.take();
            self.open_page(target, cx);
            self.session.recovery = recovery;
        }
        self.start_sign_in(cx);
    }

    pub(super) fn start_sign_in(&mut self, cx: &mut Context<Self>) {
        self.start_sign_in_with(SignInMethod::Device, cx);
    }

    fn start_sign_in_with(&mut self, method: SignInMethod, cx: &mut Context<Self>) {
        if !self.session.can_sign_in() {
            return;
        }
        let id = operation_id();
        self.session.sign_in = Some(SignIn {
            id: id.clone(),
            profile: None,
            method,
            login: None,
            error: None,
            qr: None,
        });
        let account_id = match &self.session.recovery {
            Some(AccountRecovery::Reauthenticate { account_id }) => Some(account_id.clone()),
            _ => None,
        };
        self.request_accounts(
            AccountAction::Login(LoginRequest {
                login_id: id,
                account_id,
                method,
            }),
            cx,
        );
        self.open_sign_in_window(cx);
    }

    pub(super) fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        self.session.recovery = None;
        self.session.restart_after_cancel = None;
        let Some(mut sign_in) = self.session.sign_in.take() else {
            return;
        };
        sign_in.drop_qr(cx);
        if sign_in.pending() {
            self.session.login_request = None;
            self.session.busy = false;
            self.session.canceling = Some(sign_in.id.clone());
            self.request_accounts(AccountAction::Cancel(sign_in.id), cx);
        }
        cx.notify();
    }

    pub(super) fn start_fresh_sign_in(&mut self, cx: &mut Context<Self>) {
        let method = self
            .session
            .sign_in
            .as_ref()
            .map_or(SignInMethod::Device, |sign_in| sign_in.method);
        self.switch_sign_in(method, cx);
    }

    pub(super) fn switch_sign_in(&mut self, method: SignInMethod, cx: &mut Context<Self>) {
        if self.session.sign_in.as_ref().is_some_and(SignIn::pending) {
            let recovery = self.session.recovery.take();
            self.cancel_sign_in(cx);
            self.session.recovery = recovery;
            self.session.restart_after_cancel = Some(method);
        } else {
            self.start_sign_in_with(method, cx);
        }
    }

    fn release_sign_in(&mut self) -> Option<Arc<Backend>> {
        self.session.login_request = None;
        let backend = self.session.backend.as_ref()?;
        let id = self
            .session
            .sign_in
            .as_ref()
            .filter(|sign_in| sign_in.pending())
            .map(|sign_in| sign_in.id.as_str())
            .or(self.session.canceling.as_deref())?;
        let _ = backend.queue_cancel_login(id);
        Some(backend.clone())
    }

    fn release_refresh(&mut self) {
        if let Some(refresh) = self
            .session
            .refresh
            .take()
            .filter(|refresh| !refresh.cancelling)
            && let Some(backend) = &self.session.backend
        {
            let _ = backend.queue_cancel_refresh(RefreshRequest {
                account_id: refresh.account_id,
                refresh_id: refresh.id,
            });
        }
    }

    pub(super) fn close_session(&mut self, cx: &mut App) {
        self.release_refresh();
        self.close_sign_in_window(cx);
        if let Some(sign_in) = self.session.sign_in.as_mut() {
            sign_in.drop_qr(cx);
        }
        let Some(backend) = self.release_sign_in() else {
            return;
        };
        let owner = self.session.owner.clone();
        cx.spawn(async move |cx| {
            if let Ok(snapshot) = Accounts::load(&backend).await {
                let _ = owner.update(cx, |workspace, cx| {
                    if workspace
                        .sheep_backend()
                        .is_some_and(|next| Arc::ptr_eq(next, &backend))
                    {
                        workspace.set_accounts(snapshot, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn request_accounts(&mut self, action: AccountAction, cx: &mut Context<Self>) {
        let Some(backend) = self.session.backend.clone() else {
            return;
        };
        if self.session.busy {
            return;
        }
        self.session.busy = true;
        if !matches!(action, AccountAction::List) {
            self.session.error = None;
        }
        if let AccountAction::Login(login) = action {
            let queued = backend.queue_login(login);
            self.session.login_request = Some(cx.spawn(async move |view, cx| {
                let mut response = queued_accounts(queued).await;
                while view
                    .update(cx, |this, cx| this.receive_accounts(&backend, response, cx))
                    .unwrap_or(false)
                {
                    let delay = view
                        .read_with(cx, |this, _| {
                            if this
                                .session
                                .sign_in
                                .as_ref()
                                .is_some_and(|sign_in| sign_in.profile.is_some())
                            {
                                10
                            } else {
                                1
                            }
                        })
                        .unwrap_or(1);
                    cx.background_executor()
                        .timer(Duration::from_secs(delay))
                        .await;
                    response = Accounts::load(&backend).await;
                }
            }));
        } else {
            let owner = self.session.owner.clone();
            let refresh_id = self
                .session
                .refresh
                .as_ref()
                .map(|refresh| refresh.id.clone());
            let adding_offline = matches!(action, AccountAction::Edit(AccountEdit::AddOffline(_)));
            let changing_skin = matches!(action, AccountAction::Skin(_));
            let queued = match action {
                AccountAction::Refresh(request) => Some(backend.queue_refresh(request)),
                AccountAction::Cancel(id) => Some(backend.queue_cancel_login(&id)),
                AccountAction::Edit(edit) => Some(backend.queue_account_edit(edit)),
                AccountAction::Skin(change) => {
                    Some(backend.queue(Backend::accounts_change_skin, change))
                }
                _ => None,
            };
            cx.spawn(async move |view, cx| {
                let mut response = match queued {
                    Some(queued) => queued_accounts(queued).await,
                    None => Accounts::load(&backend).await,
                };
                let mut refresh_error = None;
                if (refresh_id.is_some() || changing_skin)
                    && let Err(error) = &response
                    && let Ok(snapshot) = Accounts::load(&backend).await
                {
                    refresh_error = Some(error.clone());
                    response = Ok(snapshot);
                }
                if view.upgrade().is_some() {
                    let _ = view.update(cx, |this, cx| {
                        if this
                            .session
                            .backend
                            .as_ref()
                            .is_some_and(|next| Arc::ptr_eq(next, &backend))
                        {
                            if let Some(id) = refresh_id {
                                let Some(refresh) =
                                    this.session.refresh.as_mut().filter(|r| r.id == id)
                                else {
                                    return;
                                };
                                if refresh.cancelling {
                                    refresh.completed = Some((response, refresh_error));
                                } else {
                                    this.finish_refresh(&backend, response, refresh_error, cx);
                                }
                                return;
                            }
                            this.session.canceling = None;
                            let restart = this
                                .session
                                .restart_after_cancel
                                .take()
                                .filter(|_| response.is_ok());
                            let reload = std::mem::take(&mut this.session.reload_after_request);
                            let created = if adding_offline {
                                response.as_ref().ok().and_then(|snapshot| {
                                    snapshot
                                        .accounts
                                        .last()
                                        .filter(|account| account.offline)
                                        .map(|account| account.id.clone())
                                })
                            } else {
                                None
                            };
                            if changing_skin && response.is_ok() && refresh_error.is_none() {
                                this.wardrobe.clear_selection();
                            }
                            this.receive_accounts(&backend, response, cx);
                            if let Some(id) = created {
                                this.open_page(Page::Profile(id), cx);
                            }
                            if let Some(error) = refresh_error {
                                this.session.error = Some(error);
                            }
                            if let Some(method) = restart {
                                this.start_sign_in_with(method, cx);
                            } else if reload {
                                this.reload_accounts(cx);
                            }
                        }
                    });
                } else if let Ok(snapshot) = response {
                    let _ = owner.update(cx, |workspace, cx| {
                        if workspace
                            .sheep_backend()
                            .is_some_and(|next| Arc::ptr_eq(next, &backend))
                        {
                            workspace.set_accounts(snapshot, cx);
                        }
                    });
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub(super) fn receive_accounts(
        &mut self,
        backend: &Arc<Backend>,
        response: Result<Accounts, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.session.busy = false;
        match response {
            Ok(snapshot)
                if self
                    .session
                    .accounts
                    .as_ref()
                    .is_some_and(|current| current.sequence > snapshot.sequence) => {}
            Ok(mut snapshot) => {
                let _ = self.session.owner.update(cx, |workspace, cx| {
                    if workspace
                        .sheep_backend()
                        .is_some_and(|next| Arc::ptr_eq(next, backend))
                    {
                        workspace.set_accounts(snapshot.clone(), cx);
                    }
                });
                let mut signed_in = false;
                if let Some(sign_in) = self
                    .session
                    .sign_in
                    .as_mut()
                    .filter(|sign_in| sign_in.pending())
                {
                    let matching = snapshot
                        .login
                        .as_ref()
                        .filter(|login| login.id == sign_in.id);
                    match matching {
                        Some(login) if login.state == "pending" => {
                            if sign_in.login.as_ref().map(|old| (&old.url, &old.user_code))
                                != Some((&login.url, &login.user_code))
                            {
                                sign_in.drop_qr(cx);
                            }
                            if sign_in.method == SignInMethod::Browser
                                && let Some(url) = &login.browser_url
                                && sign_in
                                    .login
                                    .as_ref()
                                    .and_then(|old| old.browser_url.as_ref())
                                    != Some(url)
                            {
                                cx.open_url(url);
                            }
                            sign_in.login = Some(login.clone());
                        }
                        Some(login) if login.state == "profile" => {
                            sign_in.drop_qr(cx);
                            sign_in.login = Some(login.clone());
                            if sign_in.profile.is_none() {
                                sign_in.profile = Some(super::profile::ProfileSetup::new(cx));
                                self.close_sign_in_window(cx);
                            }
                        }
                        Some(login) if login.state == "success" => {
                            sign_in.drop_qr(cx);
                            self.session.sign_in = None;
                            signed_in = true;
                        }
                        Some(login) if login.state == "failed" => {
                            sign_in.drop_qr(cx);
                            sign_in.profile = None;
                            sign_in.login = None;
                            sign_in.error = Some(login.status.clone());
                        }
                        _ => {
                            sign_in.drop_qr(cx);
                            sign_in.profile = None;
                            if let Some(backend) = &self.session.backend {
                                let _ = backend.queue_cancel_login(&sign_in.id);
                            }
                            sign_in.login = None;
                            sign_in.error =
                                Some("Microsoft sign-in ended before it completed.".into());
                        }
                    }
                }
                let first_load = self.session.accounts.is_none();
                for profile in &mut snapshot.accounts {
                    if let Some(previous) = self
                        .session
                        .profiles()
                        .iter()
                        .find(|old| old.id == profile.id)
                    {
                        profile.reuse_face(previous);
                    }
                }
                self.session.accounts = Some(snapshot);
                if signed_in {
                    self.close_sign_in_window(cx);
                    let recovery = self.session.recovery.take();
                    let page = match &recovery {
                        Some(AccountRecovery::Reauthenticate { account_id }) => {
                            Page::Profile(account_id.clone())
                        }
                        _ => self.preferred_page(),
                    };
                    self.open_page(page, cx);
                } else if first_load && self.session.recovery.is_some() {
                    self.begin_recovery(cx);
                } else {
                    self.reconcile_pages(first_load, cx);
                }
            }
            Err(error) => {
                if let Some(sign_in) = self
                    .session
                    .sign_in
                    .as_mut()
                    .filter(|sign_in| sign_in.pending())
                {
                    sign_in.drop_qr(cx);
                    sign_in.profile = None;
                    if let Some(backend) = &self.session.backend {
                        let _ = backend.queue_cancel_login(&sign_in.id);
                    }
                    sign_in.login = None;
                    sign_in.error = Some(error);
                } else {
                    self.session.recovery = None;
                    self.session.error = Some(error);
                }
            }
        }
        if !self.opening_sign_in
            && self.sign_in_window.is_none()
            && let Some(sign_in) = &mut self.session.sign_in
            && let Some(error) = sign_in.error.take()
        {
            self.session.sign_in = None;
            self.session.recovery = None;
            self.session.error = Some(error);
        }
        cx.notify();
        self.session.sign_in.as_ref().is_some_and(SignIn::pending)
    }

    fn preferred_page(&self) -> Page {
        self.session
            .profiles()
            .iter()
            .find(|profile| profile.id == self.session.active_id())
            .or_else(|| self.session.profiles().first())
            .map_or(Page::SignIn, |profile| Page::Profile(profile.id.clone()))
    }

    fn reconcile_pages(&mut self, first_load: bool, cx: &mut Context<Self>) {
        let available = |page: &Page| match page {
            Page::Profile(id) => self
                .session
                .profiles()
                .iter()
                .any(|profile| profile.id == *id),
            Page::SignIn | Page::Offline => true,
        };
        let change_page = !available(&self.page)
            || (first_load && self.page == Page::SignIn && self.session.sign_in.is_none());
        for history in [&mut self.back, &mut self.forward] {
            history.retain(&available);
            history.dedup();
        }
        if change_page {
            let error = self.session.error.take();
            self.show_page(self.preferred_page(), cx);
            self.session.error = error;
        }
        for history in [&mut self.back, &mut self.forward] {
            if history.last() == Some(&self.page) {
                history.pop();
            }
        }
    }
}

pub(super) enum AccountAction {
    List,
    Login(LoginRequest),
    Edit(AccountEdit),
    Refresh(RefreshRequest),
    Cancel(String),
    Skin(SkinChange),
}

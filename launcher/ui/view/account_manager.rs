use super::*;
use crate::backend::queued_accounts;
use crate::workspace::preferences::translate;
use gpui::img;

impl Workspace {
    pub(super) fn account_manager_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let active = self.active_account();
        let accounts = translate("Minecraft Accounts");
        let label = active.map_or_else(
            || accounts.clone(),
            |profile| format!("{accounts} · {}", profile.display_name()).into(),
        );
        let face = active.and_then(|profile| profile.face());
        let description = if face.is_some() {
            translate("Profile avatar")
        } else {
            translate("Default account icon")
        };
        let avatar = face.map_or_else(
            || icon("noaccount"),
            |face| div().overflow_hidden().child(img(face).size_full()),
        );
        let above = self.toolbar.layout == Layout::Above;
        let anchor = Rc::new(Cell::new(Point::default()));
        let button = icon_button(
            "account-manager",
            label,
            avatar.size(px(16.)).rounded(px(3.)).flex_none(),
            IconLocation::TabBar,
            cx,
        )
        .aria_description(description)
        .aria_expanded(
            self.toolbar_menu
                .as_ref()
                .is_some_and(|menu| menu.is_overflow("account-manager")),
        );
        div()
            .flex_none()
            .on_children_prepainted({
                let anchor = anchor.clone();
                move |bounds, _, _| {
                    let button = bounds[0];
                    anchor.set(if above {
                        button.bottom_right()
                    } else {
                        button.top_right()
                    });
                }
            })
            .child(workspace_action(
                button,
                move |this, window, cx| this.show_account_menu(anchor.get(), window, cx),
                cx,
            ))
    }

    pub(in crate::workspace) fn can_select_toolbar_account(&self, id: &str) -> bool {
        self.sheep_backend().is_some()
            && self.sheep.account_error.is_none()
            && (id.is_empty()
                || self.profiles().iter().any(|p| {
                    p.id == id
                        && (p.owns_minecraft || p.offline)
                        && (!p.offline || p.launch_eligible)
                }))
    }

    pub(in crate::workspace) fn select_toolbar_account(
        &mut self,
        id: String,
        cx: &mut Context<Self>,
    ) {
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        if !self.can_select_toolbar_account(&id) {
            return;
        }
        self.sheep.toolbar_selection += 1;
        let selection = self.sheep.toolbar_selection;
        let queued = backend.queue_account_edit(sheep_engine::AccountEdit::Select(id));
        cx.spawn(async move |workspace, cx| {
            let result = queued_accounts(queued).await;
            let (snapshot, failure) = match result {
                Ok(accounts) => (Some(accounts), None),
                Err(message) => (
                    crate::backend::Accounts::load(&backend).await.ok(),
                    Some(message),
                ),
            };
            let _ = workspace.update(cx, |this, cx| {
                if selection != this.sheep.toolbar_selection
                    || !this
                        .sheep_backend()
                        .is_some_and(|current| std::sync::Arc::ptr_eq(current, &backend))
                {
                    return;
                }
                if let Some(accounts) = snapshot {
                    this.set_accounts(accounts, cx);
                    if let Some(handle) = this.accounts_window {
                        let _ = handle.update(cx, |view, _, cx| view.reload_accounts(cx));
                    }
                }
                if let Some(message) = failure {
                    this.report_error(message, cx);
                }
            });
        })
        .detach();
    }
}

use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use gpui::{Animation, AnimationExt, Context, Div, Role, SharedString, div, prelude::*, px};

use super::{Workspace, preferences::translate, theme::color};

impl Workspace {
    pub(super) fn notification_position(&self) -> Position {
        self.launcher
            .as_ref()
            .and_then(|launcher| launcher.read_preferences().ok())
            .and_then(|config| crate::client::setting(&config, POSITION_KEY))
            .map_or_else(Position::default, |value| Position::from_key(&value))
    }
}

pub(super) const POSITION_KEY: &str = "NotificationPosition";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Position {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    #[default]
    BottomRight,
}

impl Position {
    pub(super) const ALL: [Self; 6] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];

    pub(super) const fn key(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopCenter => "top-center",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomCenter => "bottom-center",
            Self::BottomRight => "bottom-right",
        }
    }

    pub(super) fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|position| position.key() == key)
            .unwrap_or_default()
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::TopLeft => "Top left",
            Self::TopCenter => "Top center",
            Self::TopRight => "Top right",
            Self::BottomLeft => "Bottom left",
            Self::BottomCenter => "Bottom center",
            Self::BottomRight => "Bottom right",
        }
    }

    pub(super) fn description(self) -> &'static str {
        match self {
            Self::TopLeft => "Displayed top left",
            Self::TopCenter => "Displayed top center",
            Self::TopRight => "Displayed top right",
            Self::BottomLeft => "Displayed bottom left",
            Self::BottomCenter => "Displayed bottom center",
            Self::BottomRight => "Displayed bottom right",
        }
    }

    fn anchor(self) -> Div {
        let row = div().absolute().left_0().right_0().px_4().flex();
        let row = match self {
            Self::TopLeft | Self::TopCenter | Self::TopRight => row.top_4(),
            Self::BottomLeft | Self::BottomCenter | Self::BottomRight => row.bottom_4(),
        };
        match self {
            Self::TopLeft | Self::BottomLeft => row.justify_start(),
            Self::TopCenter | Self::BottomCenter => row.justify_center(),
            Self::TopRight | Self::BottomRight => row.justify_end(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Notification {
    pub(super) id: SharedString,
    pub(super) text: SharedString,
    pub(super) error: bool,
}

impl Notification {
    pub(super) fn new(id: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            error: true,
        }
    }
    pub(super) fn status(id: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            error: false,
        }
    }
}

#[derive(Default, Clone)]
pub(super) struct Dismissals(Rc<RefCell<HashMap<SharedString, Closing>>>);

struct Closing {
    messages: Vec<Notification>,
    duration: Duration,
    token: Rc<()>,
}

impl Dismissals {
    pub(super) fn close<T: 'static>(
        &self,
        id: impl Into<SharedString>,
        messages: &[Notification],
        duration: Option<Duration>,
        dismiss: impl Fn(&mut T, &mut Context<T>) + Clone + 'static,
    ) -> impl Fn(&mut T, &mut Context<T>) + Clone + 'static {
        let id = id.into();
        let pending = self.clone();
        let messages = messages.to_vec();
        move |owner, cx| {
            let Some(duration) = duration.filter(|_| !crate::platform::reduce_motion()) else {
                dismiss(owner, cx);
                return;
            };
            if pending.0.borrow().contains_key(&id) {
                return;
            }
            let token = Rc::new(());
            pending.0.borrow_mut().insert(
                id.clone(),
                Closing {
                    messages: messages.clone(),
                    duration,
                    token: token.clone(),
                },
            );
            cx.notify();
            let pending = pending.clone();
            let dismiss = dismiss.clone();
            let id = id.clone();
            cx.spawn(async move |owner, cx| {
                cx.background_executor().timer(duration).await;
                let mut closing = pending.0.borrow_mut();
                if closing
                    .get(&id)
                    .is_some_and(|current| Rc::ptr_eq(&current.token, &token))
                {
                    closing.remove(&id);
                    drop(closing);
                    let _ = owner.update(cx, |owner, cx| dismiss(owner, cx));
                }
            })
            .detach();
        }
    }

    pub(super) fn single<T: 'static>(
        &self,
        id: impl Into<SharedString>,
        label: &'static str,
        message: Notification,
        owner: &gpui::WeakEntity<Workspace>,
        cx: &Context<T>,
        dismiss: impl Fn(&mut T, &mut Context<T>) + Clone + 'static,
    ) -> Div {
        let id = id.into();
        let workspace = owner.upgrade();
        let workspace = workspace.as_ref().map(|entity| entity.read(cx));
        let messages = vec![message];
        let close = self.close(
            id.clone(),
            &messages,
            workspace.and_then(|w| w.pane_motion.duration()),
            dismiss,
        );
        let close_id = format!("{id}/close");
        self.popup(
            id,
            translate(label),
            workspace.map_or_else(Position::default, Workspace::notification_position),
            messages,
            super::preferences::shell::action(
                super::editor::button(close_id.clone(), "Close", true),
                close_id,
                true,
                cx,
                move |owner, _, cx| close(owner, cx),
            ),
        )
    }

    pub(super) fn popup(
        &self,
        id: impl Into<SharedString>,
        label: SharedString,
        position: Position,
        messages: Vec<Notification>,
        actions: impl IntoElement,
    ) -> Div {
        let id = id.into();
        let mut pending = self.0.borrow_mut();
        let closing = pending
            .get(&id)
            .filter(|closing| closing.messages == messages)
            .map(|closing| closing.duration);
        if closing.is_none() {
            pending.remove(&id);
        }
        let card = div()
            .id(id.clone())
            .accessibility_id(id.clone())
            .role(Role::Dialog)
            .aria_label(label)
            .aria_description(translate(position.description()))
            .occlude()
            .w(gpui::relative(0.64))
            .max_w(px(320.))
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(color("controls.divider"))
            .bg(color("window.surface"))
            .shadow_md()
            .child(
                div()
                    .id(format!("{id}/messages"))
                    .max_h(px(108.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(messages.into_iter().map(|message| {
                        div()
                            .id(message.id.clone())
                            .accessibility_id(message.id)
                            .role(if message.error {
                                Role::Alert
                            } else {
                                Role::Status
                            })
                            .aria_label(message.text.clone())
                            .a11y_synthetic_children(move |tree| {
                                tree.parent_node().set_live(if message.error {
                                    accesskit::Live::Assertive
                                } else {
                                    accesskit::Live::Polite
                                })
                            })
                            .child(message.text)
                    })),
            )
            .child(div().flex().justify_end().child(actions));
        let anchor = position.anchor();
        if let Some(duration) = closing {
            anchor.child(card.with_animation(
                format!("{id}/closing"),
                Animation::new(duration),
                |card, t| card.opacity((1. - t).powi(2)),
            ))
        } else {
            anchor.child(card)
        }
    }
}

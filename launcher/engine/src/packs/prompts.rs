use super::*;
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use uuid::Uuid;

const GONE: &str = "This pack decision is no longer pending.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackPromptKind {
    Modrinth,
    Atlauncher,
    Trust,
    Duplicate,
    Overrides,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackPromptItem {
    pub name: String,
    pub description: Option<String>,
    pub selected: bool,
    pub update_disabled: bool,
    pub warning: Option<String>,
    pub(super) recommended: bool,
    pub(super) group: String,
    pub(super) hidden: bool,
    pub(super) depends: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackPrompt {
    pub id: String,
    pub kind: PackPromptKind,
    pub items: Vec<PackPromptItem>,
    pub busy: bool,
    pub error: Option<String>,
    pub ready: bool,
}

pub struct PackResponse {
    pub id: String,
    pub action: PackAction,
}

#[derive(PartialEq, Eq)]
pub enum PackAction {
    Cancel,
    Accept { trusted: bool },
    Separate,
    Update(usize),
    Toggle { index: usize, confirmed: bool },
    All,
    None,
    Recommended,
    Share(String),
}

pub(super) enum Answer {
    Cancel,
    Selected(Vec<String>),
    Separate,
    Update(usize),
}

pub(super) struct Pending {
    start: Instant,
    state: PackPrompt,
    answer: mpsc::Sender<Answer>,
}

impl Pending {
    fn ready(&self) -> bool {
        self.start.elapsed() >= Duration::from_secs(3)
    }

    fn selected(&self) -> Answer {
        Answer::Selected(
            self.state
                .items
                .iter()
                .filter(|item| item.selected)
                .map(|item| item.name.clone())
                .collect(),
        )
    }
}

impl Engine {
    pub fn packs_prompt(&self, (): ()) -> Reply<Option<PackPrompt>> {
        let current = self.packs.prompt.lock().unwrap();
        Ok(current.as_ref().map(|prompt| {
            let mut state = prompt.state.clone();
            state.ready = state.kind == PackPromptKind::Trust && prompt.ready();
            state
        }))
    }

    pub fn packs_respond(&self, response: PackResponse) -> Reply<()> {
        let mut current = self.packs.prompt.lock().unwrap();
        let prompt = current
            .as_mut()
            .filter(|p| response.id == p.state.id)
            .ok_or(GONE)?;
        let action = response.action;
        let answer = match (prompt.state.kind, action) {
            (_, PackAction::Cancel) => Answer::Cancel,
            (PackPromptKind::Duplicate, PackAction::Separate) => Answer::Separate,
            (PackPromptKind::Duplicate, PackAction::Update(index))
                if prompt
                    .state
                    .items
                    .get(index)
                    .is_some_and(|item| !item.update_disabled) =>
            {
                Answer::Update(index)
            }
            (PackPromptKind::Duplicate, _) => {
                return Err("Choose an existing instance or create a separate one.".into());
            }
            (PackPromptKind::Atlauncher, _) if prompt.state.busy => {
                return Err("Wait for the share code to finish loading.".into());
            }
            (PackPromptKind::Atlauncher, PackAction::Share(code)) => {
                let code = code.trim();
                if !atl::valid_share_code(code) {
                    prompt.state.error = Some("Enter a valid ATLauncher share code.".into());
                    return Ok(());
                }
                prompt.state.busy = true;
                let engine = self.clone();
                let id = response.id;
                let code = code.to_owned();
                std::thread::spawn(move || {
                    let response = engine.atl_share(&code);
                    engine.finish_share(&id, response);
                });
                return Ok(());
            }
            (PackPromptKind::Atlauncher, action)
                if !matches!(action, PackAction::Accept { .. }) =>
            {
                return atl::change_selection(&mut prompt.state, &action);
            }
            (PackPromptKind::Trust, PackAction::Accept { trusted: true }) if prompt.ready() => {
                Answer::Selected(Vec::new())
            }
            (PackPromptKind::Trust, _) => {
                return Err("Review the pack and confirm that you trust it.".into());
            }
            (_, PackAction::Accept { .. }) => prompt.selected(),
            (_, PackAction::Toggle { index, .. }) => {
                let item = prompt
                    .state
                    .items
                    .get_mut(index)
                    .ok_or("Invalid optional mod selection.")?;
                item.selected = !item.selected;
                return Ok(());
            }
            (_, action @ (PackAction::All | PackAction::None)) => {
                for item in &mut prompt.state.items {
                    item.selected = action == PackAction::All;
                }
                return Ok(());
            }
            _ => return Err("Invalid optional mod selection.".into()),
        };
        let sent = prompt.answer.send(answer);
        *current = None;
        sent.map_err(|_| GONE.into())
    }

    fn finish_share(&self, id: &str, response: Reply<Value>) {
        let mut current = self.packs.prompt.lock().unwrap();
        let Some(pending) = current.as_mut().filter(|p| p.state.id == id) else {
            return;
        };
        pending.state.busy = false;
        let result = response.and_then(|selected| atl::apply_share(&mut pending.state, &selected));
        pending.state.error = result.err();
    }

    pub(super) fn decide(
        &self,
        kind: PackPromptKind,
        items: Vec<PackPromptItem>,
        cancel: &dyn Fn() -> bool,
    ) -> Reply<Answer> {
        let id = Uuid::new_v4().to_string();
        let (answer, receiver) = mpsc::channel();
        {
            let mut current = self.packs.prompt.lock().unwrap();
            if current.is_some() {
                return Err("Another pack installation is in progress.".into());
            }
            *current = Some(Pending {
                start: Instant::now(),
                state: PackPrompt {
                    id: id.clone(),
                    kind,
                    items,
                    busy: false,
                    error: None,
                    ready: false,
                },
                answer,
            });
        }
        while !self.stopping() && !cancel() {
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(reply) => return Ok(reply),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
        }
        let mut current = self.packs.prompt.lock().unwrap();
        if current.as_ref().is_some_and(|p| p.state.id == id) {
            *current = None;
        }
        Err(CANCELLED.into())
    }

    pub(crate) fn pack_selection(
        &self,
        kind: PackPromptKind,
        names: &[String],
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<String>, String> {
        let items = names
            .iter()
            .map(|name| PackPromptItem {
                name: name.clone(),
                ..Default::default()
            })
            .collect();
        match self.decide(kind, items, cancel)? {
            Answer::Selected(names) => Ok(names),
            _ => Err(CANCELLED.into()),
        }
    }
}

#[cfg(test)]
fn pending(kind: PackPromptKind) -> (tempfile::TempDir, Engine, mpsc::Receiver<Answer>) {
    let temp = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(temp.path().join("data"), temp.path().to_owned()).unwrap();
    let (answer, received) = mpsc::channel();
    *engine.packs.prompt.lock().unwrap() = Some(Pending {
        start: Instant::now(),
        answer,
        state: PackPrompt {
            id: "current".into(),
            kind,
            items: vec![PackPromptItem {
                name: "mods/local.jar".into(),
                ..Default::default()
            }],
            busy: false,
            error: None,
            ready: false,
        },
    });
    (temp, engine, received)
}

#[test]
fn trust_requires_a_current_prompt_an_explicit_check_and_the_full_delay() {
    let (_temp, engine, received) = pending(PackPromptKind::Trust);
    let approve = || PackResponse {
        id: "current".into(),
        action: PackAction::Accept { trusted: true },
    };
    assert!(!engine.packs_prompt(()).unwrap().unwrap().ready);
    assert!(engine.packs_respond(approve()).is_err());
    assert!(received.try_recv().is_err());
    engine.packs.prompt.lock().unwrap().as_mut().unwrap().start -= Duration::from_secs(3);
    assert!(engine.packs_prompt(()).unwrap().unwrap().ready);
    for invalid in [
        PackResponse {
            id: "current".into(),
            action: PackAction::Accept { trusted: false },
        },
        PackResponse {
            id: "expired".into(),
            ..approve()
        },
        PackResponse {
            id: "current".into(),
            action: PackAction::All,
        },
    ] {
        assert!(engine.packs_respond(invalid).is_err());
    }
    assert!(received.try_recv().is_err());
    engine.packs_respond(approve()).unwrap();
    assert!(matches!(received.try_recv().unwrap(), Answer::Selected(names) if names.is_empty()));
    assert!(engine.packs_respond(approve()).is_err());
}

#[test]
fn stale_share_responses_leave_the_current_selection_and_busy_state_intact() {
    let (_temp, engine, received) = pending(PackPromptKind::Atlauncher);
    let respond = |action| {
        engine.packs_respond(PackResponse {
            id: "current".into(),
            action,
        })
    };
    respond(PackAction::Share("../invalid".into())).unwrap();
    let prompt = engine.packs_prompt(()).unwrap().unwrap();
    assert_eq!(
        prompt.error.as_deref(),
        Some("Enter a valid ATLauncher share code.")
    );
    assert!(!prompt.busy);
    engine
        .packs
        .prompt
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .state
        .busy = true;
    let before = engine.packs_prompt(()).unwrap();
    engine.finish_share("expired", Err("expired".into()));
    assert_eq!(engine.packs_prompt(()).unwrap(), before);
    assert_eq!(
        respond(PackAction::Accept { trusted: false }).unwrap_err(),
        "Wait for the share code to finish loading."
    );
    respond(PackAction::Cancel).unwrap();
    assert!(matches!(received.try_recv().unwrap(), Answer::Cancel));
    engine.finish_share("current", Err("late".into()));
    assert!(engine.packs_prompt(()).unwrap().is_none());
}

#[test]
fn disabled_and_out_of_range_duplicate_targets_cannot_complete_the_prompt() {
    let (_temp, engine, received) = pending(PackPromptKind::Duplicate);
    engine
        .packs
        .prompt
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .state
        .items[0]
        .update_disabled = true;
    let respond = |action| {
        engine.packs_respond(PackResponse {
            id: "current".into(),
            action,
        })
    };
    for index in [0, 1, usize::MAX] {
        assert_eq!(
            respond(PackAction::Update(index)).unwrap_err(),
            "Choose an existing instance or create a separate one."
        );
    }
    assert!(received.try_recv().is_err());
    respond(PackAction::Separate).unwrap();
    assert!(matches!(received.try_recv().unwrap(), Answer::Separate));
}

#[test]
fn optional_choices_return_only_selected_names_in_prompt_order() {
    let (_temp, engine, received) = pending(PackPromptKind::Modrinth);
    let respond = |action| {
        engine.packs_respond(PackResponse {
            id: "current".into(),
            action,
        })
    };
    let toggle = |index| PackAction::Toggle {
        index,
        confirmed: false,
    };
    assert!(respond(toggle(1)).is_err());
    respond(PackAction::All).unwrap();
    assert!(engine.packs_prompt(()).unwrap().unwrap().items[0].selected);
    respond(PackAction::None).unwrap();
    assert!(!engine.packs_prompt(()).unwrap().unwrap().items[0].selected);
    respond(toggle(0)).unwrap();
    respond(PackAction::Accept { trusted: false }).unwrap();
    assert!(
        matches!(received.try_recv().unwrap(), Answer::Selected(names) if names == ["mods/local.jar"])
    );
}

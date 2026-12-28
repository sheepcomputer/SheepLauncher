use crate::backend::Backend;
use gpui::{Context, FocusHandle, Task};
use sheep_engine::{LaunchChoice, LaunchResponse, Profiler, ProfilerOptions};

use super::{Dialog, Workspace};

pub(super) const CHOICES: [(Profiler, &str, &str); 3] = [
    (Profiler::Disabled, "No Profiler", "instance-profiler-none"),
    (
        Profiler::JProfiler,
        "JProfiler",
        "instance-profiler-jprofiler",
    ),
    (Profiler::VisualVm, "VisualVM", "instance-profiler-visualvm"),
];

pub(super) struct ProfilerDialog {
    pub(super) focus: FocusHandle,
    pub(super) options: Option<ProfilerOptions>,
    pub(super) pending: bool,
    pub(super) selection: Option<Profiler>,
    editor: Backend,
    request: Option<Task<()>>,
}

impl ProfilerDialog {
    pub(super) fn ready(&self) -> bool {
        !self.pending
            && self.selection.is_some_and(|key| {
                self.options
                    .as_ref()
                    .is_some_and(|options| options.available(key) && options.selected != Some(key))
            })
    }
}

pub(super) struct ProfilerWait {
    pub(super) prompt_id: String,
    pub(super) name: String,
    pub(super) message: String,
    pub(super) disable: bool,
    pub(super) responding: bool,
    pub(super) error: Option<String>,
}

impl Workspace {
    pub(super) fn open_profiler(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        let Some(instance) = self.instances.iter().find(|instance| instance.id == id) else {
            return;
        };
        let editor = backend.for_editor(instance);
        let mut dialog = ProfilerDialog {
            focus: cx.focus_handle(),
            options: None,
            pending: true,
            selection: None,
            editor: editor.clone(),
            request: None,
        };
        dialog.request = Some(cx.spawn(async move |workspace, cx| {
            let result = editor.run(Backend::instances_profiler, None).await;
            let _ = workspace.update(cx, |workspace, cx| {
                let Some(Dialog::Profiler(dialog)) = &mut workspace.dialog else {
                    return;
                };
                dialog.pending = false;
                match result {
                    Ok(options) => {
                        dialog.selection = options.selected;
                        dialog.options = Some(options);
                    }
                    Err(error) => workspace.dialog_error = Some(error),
                }
                cx.notify();
            });
        }));
        self.show_dialog(Dialog::Profiler(dialog), cx);
    }

    pub(super) fn submit_profiler(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Profiler(dialog)) = &self.dialog else {
            return;
        };
        if !dialog.ready() {
            return;
        }
        let editor = dialog.editor.clone();
        let selection = dialog.selection;
        self.busy = true;
        self.dialog_error = None;
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = editor.run(Backend::instances_profiler, selection).await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.busy = false;
                match result {
                    Ok(_) => workspace.close_dialog(cx),
                    Err(error) => workspace.dialog_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn respond_to_profiler(
        &mut self,
        launch_id: &str,
        cancel: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(backend) = self.sheep_backend().cloned() else {
            return;
        };
        let Some(wait) = self
            .sessions
            .iter_mut()
            .find(|session| session.backend_id == launch_id)
            .and_then(|session| session.profiler_wait.as_mut())
        else {
            return;
        };
        if wait.responding {
            return;
        }
        wait.responding = true;
        wait.error = None;
        let params = LaunchResponse {
            launch_id: launch_id.to_owned(),
            prompt_id: wait.prompt_id.clone(),
            choice: if cancel {
                LaunchChoice::Cancel
            } else if wait.disable {
                LaunchChoice::ContinueWithoutProfiler
            } else {
                LaunchChoice::Continue
            },
        };
        let launch_id = launch_id.to_owned();
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            if let Err(error) = backend.run(Backend::launch_respond, params).await {
                let _ = workspace.update(cx, |workspace, cx| {
                    if let Some(wait) = workspace
                        .sessions
                        .iter_mut()
                        .find(|session| session.backend_id == launch_id)
                        .and_then(|session| session.profiler_wait.as_mut())
                    {
                        wait.responding = false;
                        wait.error = Some(error);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
}

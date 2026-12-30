use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{AnyWindowHandle, AsyncApp, Context, FocusHandle, PromptLevel, WeakEntity};
use sheep_engine::{CreationOutcome, CreationSettings, ImportRequest, ImportSource, PackwizReview};

use super::{Backend, ImportLocation, Workspace};
type Reply = Result<CreationOutcome, String>;

pub(in crate::workspace) struct Extraction {
    id: String,
    pub active: bool,
    can_cancel: bool,
    cancelling: bool,
    pub percent: Option<u64>,
}

#[derive(Clone, Copy)]
pub(in crate::workspace) enum Consent {
    Cancel,
    Skip,
    Trust,
}

pub(in crate::workspace) struct PackwizPrompt {
    pub focus: FocusHandle,
    pub insecure: bool,
    pub host: String,
    answer: async_channel::Sender<Consent>,
}

struct PackwizConfirmation<'a> {
    digest: &'a str,
    insecure: bool,
    host: &'a str,
}

impl<'a> PackwizConfirmation<'a> {
    fn from_error(error: &'a str) -> Option<Self> {
        let mut details = error
            .strip_prefix("PACKWIZ_CONFIRMATION_REQUIRED:")?
            .splitn(3, ':');
        let digest = details.next()?;
        let insecure = match details.next()? {
            "http" => true,
            "https" => false,
            _ => return None,
        };
        let host = details.next()?;
        if digest.len() != 64
            || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
            || host.is_empty()
            || host.chars().any(|character| !character.is_ascii_graphic())
        {
            return None;
        }
        Some(Self {
            digest,
            insecure,
            host,
        })
    }
}

impl Workspace {
    pub(in crate::workspace) fn archive_import_status(&self) -> gpui::SharedString {
        let translate = super::super::preferences::translate;
        if let Some(extraction) = &self.sheep.archive_extraction {
            if extraction.cancelling {
                return translate("Cancelling import…");
            }
            if extraction.active {
                let label = translate("Processing archive…");
                return extraction.percent.map_or(label.clone(), |percent| {
                    format!("{label} {percent}%").into()
                });
            }
        }
        if self.sheep.archive_download.is_some() {
            return translate("Downloading archive…");
        }
        translate("Importing instance…")
    }

    pub(in crate::workspace) fn archive_can_cancel_extraction(&self) -> bool {
        self.sheep
            .archive_extraction
            .as_ref()
            .is_some_and(|operation| {
                operation.active && operation.can_cancel && !operation.cancelling
            })
    }

    pub(in crate::workspace) fn cancel_archive_extraction(&mut self, cx: &mut Context<Self>) {
        if !self.archive_can_cancel_extraction() {
            return;
        }
        let Some(operation) = &self.sheep.archive_extraction else {
            return;
        };
        let accepted = self
            .sheep_backend()
            .is_some_and(|engine| engine.cancel_import(&operation.id));
        if let Some(operation) = &mut self.sheep.archive_extraction {
            operation.cancelling = accepted;
            operation.can_cancel = false;
        }
        cx.notify();
    }

    pub(super) fn receive_archive_progress(
        &mut self,
        progress: sheep_engine::ImportProgress,
        cx: &mut Context<Self>,
    ) {
        if let Some(operation) = &mut self.sheep.archive_extraction
            && operation.id == progress.id
        {
            operation.active = true;
            operation.can_cancel = progress.can_cancel && !operation.cancelling;
            operation.percent = Some(progress.percent);
            cx.notify();
        }
    }

    pub(in crate::workspace) fn answer_packwiz_prompt(&mut self, consent: Consent) {
        if let Some(prompt) = &self.sheep.packwiz_prompt {
            let _ = prompt.answer.try_send(consent);
        }
    }
}

pub(super) struct ArchiveRequest {
    pub backend: Arc<Backend>,
    pub workspace: WeakEntity<Workspace>,
    pub prompt_window: AnyWindowHandle,
}

impl ArchiveRequest {
    pub async fn run(
        self,
        settings: CreationSettings,
        source: ImportLocation,
        transfer: Option<Arc<AtomicBool>>,
        cx: &mut AsyncApp,
    ) -> Result<Option<CreationOutcome>, String> {
        let (path, download) = match source {
            ImportLocation::Local(path) => (path, None),
            ImportLocation::Remote(url) => {
                let cancel = transfer.ok_or("The archive download was interrupted.")?;
                let flag = cancel.clone();
                let engine = self.backend.clone();
                let downloaded = cx
                    .background_executor()
                    .spawn(async move { engine.download_archive(&url, &flag) })
                    .await;
                if cancel.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                self.workspace
                    .update(cx, |workspace, cx| {
                        workspace.sheep.archive_download = None;
                        cx.notify();
                    })
                    .map_err(|error| error.to_string())?;
                let folder = downloaded?;
                (folder.path().join("archive.zip"), Some(folder))
            }
        };
        let mut params = ImportRequest::archive(path, settings);
        params.offer_duplicate_update = true;
        params.interactive = true;
        if let ImportSource::Archive {
            remote,
            allow_bundled_mods,
            ..
        } = &mut params.source
        {
            *remote = download.is_some();
            *allow_bundled_mods = download.is_none().then_some(false);
        }
        let first = self.extract(params.clone(), cx).await;
        let Err(error) = &first else {
            return first.map(Some);
        };
        let ImportSource::Archive {
            path,
            remote,
            packwiz,
            allow_bundled_mods,
            ..
        } = &mut params.source
        else {
            return first.map(Some);
        };
        let confirmation = PackwizConfirmation::from_error(error);
        let bundled = error == "BUNDLED_MODS_CONFIRMATION_REQUIRED";
        if *remote || (!bundled && confirmation.is_none()) {
            return first.map(Some);
        }
        let snapshot;
        if let Some(confirmation) = confirmation {
            let consent = self.confirm_packwiz(&confirmation, cx).await?;
            if matches!(consent, Consent::Cancel) {
                return Ok(Some(CreationOutcome::Cancelled));
            }
            *packwiz = Some(PackwizReview {
                digest: confirmation.digest.to_owned(),
                trust: matches!(consent, Consent::Trust),
            });
        } else {
            let source = path.clone();
            snapshot = cx
                .background_executor()
                .spawn(async move { archive_for_confirmation(&source) })
                .await
                .map_err(|_| "Could not prepare the local archive for confirmation.")?;
            *path = snapshot.path().to_owned();
            let answer = self.prompt_window.update(cx, |_, window, cx| {
                window.prompt(PromptLevel::Warning, "Import bundled mods?",
                    Some("This local archive includes mods that can run code when you launch Minecraft. Import only if you trust the source."),
                    &["Cancel", "Import"], cx)
            });
            let approved = match answer {
                Ok(choice) => choice.await.ok() == Some(1),
                Err(_) => false,
            };
            if !approved {
                return Ok(Some(CreationOutcome::Cancelled));
            }
            *allow_bundled_mods = Some(true);
        }
        let result = self.extract(params, cx).await;
        if matches!(&result, Err(error) if error.starts_with("PACKWIZ_CONFIRMATION_REQUIRED:")) {
            return Err(
                "The archive changed. Select the archive again to review its setup.".into(),
            );
        }
        result.map(Some)
    }

    async fn extract(&self, mut params: ImportRequest, cx: &mut AsyncApp) -> Reply {
        let id = self
            .workspace
            .update(cx, |workspace, cx| {
                let id = workspace.sheep.next_launch();
                workspace.sheep.archive_extraction = Some(Extraction {
                    id: id.clone(),
                    active: false,
                    can_cancel: false,
                    cancelling: false,
                    percent: None,
                });
                cx.notify();
                id
            })
            .map_err(|error| error.to_string())?;
        params.operation_id = Some(id);
        let result = super::super::pack_prompt::run(
            &self.backend,
            Backend::instances_import,
            params,
            self.workspace.clone(),
            Some(self.prompt_window),
            cx,
        )
        .await;
        let _ = self.workspace.update(cx, |workspace, cx| {
            workspace.sheep.archive_extraction = None;
            cx.notify();
        });
        result
    }

    async fn confirm_packwiz(
        &self,
        confirmation: &PackwizConfirmation<'_>,
        cx: &mut AsyncApp,
    ) -> Result<Consent, String> {
        let (answer, choice) = async_channel::bounded(1);
        let focus = self
            .workspace
            .update(cx, |workspace, cx| {
                let focus = cx.focus_handle();
                workspace.sheep.packwiz_prompt = Some(PackwizPrompt {
                    focus: focus.clone(),
                    insecure: confirmation.insecure,
                    host: confirmation.host.to_owned(),
                    answer,
                });
                cx.notify();
                focus
            })
            .map_err(|error| error.to_string())?;
        let previous = self.prompt_window.update(cx, |_, window, cx| {
            let previous = window.focused(cx);
            window.focus(&focus, cx);
            previous
        });
        let consent = match &previous {
            Ok(_) => choice.recv().await.unwrap_or(Consent::Cancel),
            Err(_) => Consent::Cancel,
        };
        let _ = self.workspace.update(cx, |workspace, cx| {
            workspace.sheep.packwiz_prompt = None;
            cx.notify();
        });
        if let Ok(Some(previous)) = previous {
            let _ = self
                .prompt_window
                .update(cx, |_, window, cx| window.focus(&previous, cx));
        }
        Ok(consent)
    }
}

fn archive_for_confirmation(path: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut source = std::fs::File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = source.metadata()?;
    if !metadata.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let suffix = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mrpack"))
    {
        ".mrpack"
    } else {
        ".zip"
    };
    let mut snapshot = tempfile::Builder::new().suffix(suffix).tempfile()?;
    if std::io::copy(&mut source, &mut snapshot)? != metadata.len() {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(snapshot)
}

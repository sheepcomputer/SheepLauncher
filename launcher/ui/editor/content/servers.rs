#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;
use std::sync::Arc;

use gpui::{Image, ImageFormat};

use super::*;
use sheep_engine::{ServerList, ServerStatus};

#[derive(Default)]
pub(super) struct ServerView {
    notice: Option<String>,
    statuses: BTreeMap<String, StatusRow>,
}

struct StatusRow {
    players: Option<(u32, u32)>,
    server_icon: Option<Arc<Image>>,
}

fn image(bytes: Vec<u8>) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes))
}

impl From<ServerStatus> for StatusRow {
    fn from(status: ServerStatus) -> Self {
        Self {
            players: status.players.zip(status.maximum).filter(|_| status.online),
            server_icon: status.icon.map(image),
        }
    }
}

impl From<ServerList> for Listing {
    fn from(list: ServerList) -> Self {
        let items = list
            .items
            .into_iter()
            .map(|server| Item {
                id: server.id,
                name: server.name,
                detail: Some(server.address.clone()),
                address: Some(server.address),
                resource_policy: server.policy,
                server_icon: server.icon.map(image),
                enabled: true,
                kind: "server".into(),
                ..Default::default()
            })
            .collect();
        Self {
            directory: list.directory,
            items,
            ..Default::default()
        }
    }
}

impl ServerView {
    pub(super) fn icon(&self, item: &Item) -> Option<Arc<Image>> {
        self.statuses
            .get(&item.id)
            .and_then(|status| status.server_icon.clone())
            .or_else(|| item.server_icon.clone())
    }

    pub(super) fn player_count(&self, item: &Item, index: usize) -> Stateful<Div> {
        let count = self
            .statuses
            .get(&item.id)
            .and_then(|status| status.players)
            .map_or_else(
                || "...".to_owned(),
                |(players, max)| format!("{players}/{max}"),
            );
        div()
            .id(("server-player-count", index))
            .accessibility_id(format!("instance-server-player-count/{index}"))
            .role(Role::Status)
            .aria_label(count.clone())
            .child(div().text_size(px(12.)).child(count))
    }

    pub(super) fn summary(&self) -> Option<Stateful<Div>> {
        let message = self.notice.clone()?;
        Some(
            muted(message.clone())
                .id("server-status-summary")
                .accessibility_id("instance-servers-status")
                .role(Role::Alert)
                .aria_label(message),
        )
    }
}

impl Editor {
    pub(super) fn watch_server_list(&mut self, cx: &mut Context<Self>) {
        let path = self.instance.game_root.join("servers.dat");
        self.content.resource_directory_watch = Some(cx.spawn(async move |view, cx| {
            let mut previous = None;
            loop {
                let path = path.clone();
                let stamp = cx
                    .background_executor()
                    .spawn(async move {
                        std::fs::symlink_metadata(path)
                            .ok()
                            .filter(|info| info.is_file())
                            .map(|info| {
                                #[cfg(unix)]
                                let identity = info.ino();
                                #[cfg(windows)]
                                let identity = info.creation_time();
                                (identity, info.len(), info.modified().ok())
                            })
                    })
                    .await;
                let active = view.update(cx, |editor, cx| {
                    if editor.page != Page::Files(Servers) {
                        return false;
                    }
                    if !editor.content.loading && !editor.content.saving {
                        let changed = previous
                            .replace(stamp)
                            .is_some_and(|before| before != stamp);
                        if changed && editor.running {
                            editor.refresh_content(Servers, cx);
                        }
                    }
                    true
                });
                if !active.unwrap_or(false) {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        }));
    }

    pub(super) fn load_server_status(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Some(backend) = self.backend.clone() else {
            return;
        };
        cx.spawn(async move |view, cx| {
            let stream = match backend.run(Backend::server_status, ()).await {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = view.update(cx, |editor, cx| {
                        editor.server_status_error(generation, error, cx)
                    });
                    return;
                }
            };
            while let Ok(update) = stream.recv().await {
                let active = view.update(cx, |editor, cx| {
                    if editor.page != Page::Files(Servers)
                        || editor.content.generation != generation
                    {
                        return false;
                    }
                    editor
                        .content
                        .servers
                        .statuses
                        .insert(update.server_id, update.status.into());
                    cx.notify();
                    true
                });
                if !active.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    pub(super) fn change_servers(&mut self, edit: ServerEdit, cx: &mut Context<Self>) {
        if self.page != Page::Files(Servers)
            || !self.editable()
            || self.content.saving
            || self.content.loading
        {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let generation = self.content.generation;
        let saving_form = matches!(edit, ServerEdit::Save { .. });
        self.content.saving = true;
        self.content.notice = None;
        cx.spawn(async move |view, cx| {
            let result = backend.run(Backend::update_servers, edit).await;
            let _ = view.update(cx, |editor, cx| {
                let content = &mut editor.content;
                content.saving = false;
                cx.notify();
                if content.generation != generation || editor.page != Page::Files(Servers) {
                    return;
                }
                match result {
                    Ok(list) => {
                        if saving_form {
                            content.draft = None;
                        }
                        content.generation += 1;
                        content.listing = list.into();
                        content.selected.clear();
                        content.anchor = None;
                        content.servers = ServerView::default();
                        let generation = content.generation;
                        editor.load_server_status(generation, cx);
                    }
                    Err(error) => content.notice = Some(error),
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn server_status_error(&mut self, generation: u64, error: String, cx: &mut Context<Self>) {
        if self.page == Page::Files(Servers) && self.content.generation == generation {
            self.content.servers.notice = Some(error);
            cx.notify();
        }
    }
}

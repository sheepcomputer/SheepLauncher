use std::{os::unix::fs::MetadataExt, sync::Arc};

use base64::{Engine, engine::general_purpose::STANDARD};
use gpui::{Image, ImageFormat};

use super::*;

#[derive(Default)]
pub(super) struct ServerView {
    notice: Option<String>,
    statuses: BTreeMap<String, ServerStatus>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatusUpdate {
    server_id: String,
    status: ServerStatus,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerStatus {
    online: bool,
    players: Option<u32>,
    maximum: Option<u32>,
    #[serde(default, deserialize_with = "server_icon")]
    server_icon: Option<Arc<Image>>,
}

pub(super) fn server_icon<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Arc<Image>>, D::Error> {
    let encoded = Option::<String>::deserialize(deserializer)?;
    Ok(encoded
        .filter(|encoded| encoded.len() <= 32 * 1024)
        .and_then(|encoded| STANDARD.decode(encoded).ok())
        .map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes))))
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
            .filter(|status| status.online)
            .and_then(|status| status.players.zip(status.maximum))
            .map_or_else(
                || "...".to_owned(),
                |(players, max)| format!("{players}/{max}"),
            );
        div()
            .id(("server-player-count", index))
            .accessibility_id(format!("instance-server-player-count/{index}"))
            .role(Role::Status)
            .aria_label(count.clone())
            .child(muted(count))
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
                            .map(|info| (info.ino(), info.len(), info.modified().ok()))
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
        let instance_id = self.instance.id.clone();
        cx.spawn(async move |view, cx| {
            let stream = match backend.queue_server_status(json!({ "instanceId": instance_id })) {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = view.update(cx, |editor, cx| {
                        editor.server_status_error(generation, error, cx)
                    });
                    return;
                }
            };

            while let Ok(message) = stream.recv().await {
                let update = message.and_then(|value| {
                    if value["complete"].as_bool() == Some(true) {
                        Ok(None)
                    } else {
                        serde_json::from_value::<StatusUpdate>(value)
                            .map(Some)
                            .map_err(|error| error.to_string())
                    }
                });
                match update {
                    Ok(Some(update)) => {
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
                                .insert(update.server_id, update.status);
                            cx.notify();
                            true
                        });
                        if !active.unwrap_or(false) {
                            return;
                        }
                    }
                    Ok(None) => return,
                    Err(error) => {
                        let _ = view.update(cx, |editor, cx| {
                            editor.server_status_error(generation, error, cx)
                        });
                        return;
                    }
                }
            }
        })
        .detach();
    }

    fn server_status_error(&mut self, generation: u64, error: String, cx: &mut Context<Self>) {
        if self.page == Page::Files(Servers) && self.content.generation == generation {
            self.content.servers.notice = Some(error);
            cx.notify();
        }
    }
}

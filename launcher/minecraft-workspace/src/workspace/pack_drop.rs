use std::path::{Path, PathBuf};

use gpui::{Context, ExternalPaths};
use url::Url;

use super::{
    Workspace,
    creation::is_modrinth_link,
    open_request::{ZipKind, zip_kind},
};

impl Workspace {
    pub(super) fn can_drop_pack(&self) -> bool {
        self.dialog.is_none()
            && self.palette.is_none()
            && !self.busy
            && self.creation_window.is_none()
            && self.sheep.creating.is_none()
            && self.sheep_backend().is_some()
    }

    pub(super) fn drop_pack(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        if !self.can_drop_pack() {
            return;
        }
        self.pack_drop_errors.clear();
        self.pending_pack_drops
            .extend(paths.paths().iter().cloned());
        self.advance_pack_drop(cx);
    }

    pub(super) fn advance_pack_drop(&mut self, cx: &mut Context<Self>) {
        if !self.can_drop_pack() {
            return;
        }
        let Some(path) = self.pending_pack_drops.pop_front() else {
            return;
        };
        self.busy = true;
        let inspect = cx.background_executor().spawn(async move {
            let resource = dropped_resource(&path);
            (path, resource)
        });
        cx.spawn(async move |workspace, cx| {
            let (path, resource) = inspect.await;
            let _ = workspace.update(cx, |this, cx| {
                this.busy = false;
                if !this.can_drop_pack() {
                    this.pending_pack_drops.push_front(path);
                } else if let Some(resource) = resource {
                    this.open_resource_target(resource, cx);
                } else if let Err(error) = this.open_dropped_pack(path, cx)
                    && !this.pack_drop_errors.contains(&error)
                {
                    this.pack_drop_errors.push(error);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_dropped_pack(&mut self, path: PathBuf, cx: &mut Context<Self>) -> Result<(), String> {
        let input = path.to_str().ok_or("Drop an archive with a UTF-8 path.")?;
        if is_modrinth_link(input) {
            return self.open_modrinth_link(input, cx);
        }
        self.open_archive_import(input, cx)
    }
}

fn dropped_resource(input: &Path) -> Option<PathBuf> {
    let path = if input.is_absolute() {
        input.to_owned()
    } else {
        let url = Url::parse(input.to_str()?).ok()?;
        if url.scheme() != "file" || url.query().is_some() || url.fragment().is_some() {
            return None;
        }
        url.to_file_path().ok()?
    };
    let ext = path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("jar")
        || ext.eq_ignore_ascii_case("litemod")
        || (ext.eq_ignore_ascii_case("zip") && zip_kind(&path) == Some(ZipKind::Resource))
    {
        return Some(path);
    }
    None
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn only_local_resource_drops_open_the_target_picker() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["My Mod.JAR", "Example.litemod"] {
            let path = dir.path().join(name);
            let url = Url::from_file_path(&path).unwrap();
            assert_eq!(dropped_resource(&path).as_ref(), Some(&path));
            assert_eq!(dropped_resource(Path::new(url.as_str())), Some(path));
        }
        for input in [
            "https://example.invalid/a.jar",
            "modrinth://modpack/a",
            "/example.mrpack",
            "/other.txt",
        ] {
            assert!(dropped_resource(Path::new(input)).is_none());
        }
    }

    #[test]
    fn resource_with_unrelated_manifest_is_not_a_modpack() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Example.zip");
        for (json, resource) in [
            (r#"{"name":"example"}"#, true),
            (r#"{"manifestType":"minecraftModpack"}"#, false),
        ] {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            zip.start_file("pack.mcmeta", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(json.as_bytes()).unwrap();
            zip.finish().unwrap();
            assert_eq!(dropped_resource(&path).is_some(), resource);
        }
    }

    #[test]
    fn pack_markers_take_priority_over_bundled_resources() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("My Pack.ZIP");
        std::fs::write(&path, b"broken").unwrap();
        assert!(dropped_resource(&path).is_none());
        for marker in [
            "readme.txt",
            "shaders/marker",
            "world/level.dat",
            "pack.txt",
            "fabric.mod.json",
            "forgeversion.properties",
        ] {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            zip.start_file(marker, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.finish().unwrap();
            assert_eq!(dropped_resource(&path).is_some(), marker != "readme.txt");
        }
        for marker in [
            "pack.mcmeta",
            "modrinth.index.json",
            "instance.cfg",
            "Nested/instance.cfg",
            "bin/modpack.jar",
            "bin/version.json",
        ] {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            zip.start_file(marker, zip::write::SimpleFileOptions::default())
                .unwrap();
            if marker != "pack.mcmeta" {
                zip.start_file("pack.mcmeta", zip::write::SimpleFileOptions::default())
                    .unwrap();
            }
            zip.start_file("assets/marker", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.finish().unwrap();
            assert_eq!(dropped_resource(&path).is_some(), marker == "pack.mcmeta");
        }
    }
}

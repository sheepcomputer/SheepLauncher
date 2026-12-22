use std::{
    fs::File,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use gpui::{Context, Window};
use url::Url;

use super::{
    LaunchOptions, QuickPlay, Workspace,
    creation::{UNSUPPORTED_MODRINTH_LINK, is_modrinth_link, modrinth_link_project},
    remote_pack,
};
use crate::backend::{OpenRequest, ShortcutLaunch};

impl Workspace {
    pub(super) fn receive_open_request(&mut self, request: OpenRequest, cx: &mut Context<Self>) {
        if !request.valid() {
            self.report_error("Unsupported launcher request.".into(), cx);
            return;
        }
        if !matches!(request, OpenRequest::Activate | OpenRequest::Import { .. })
            || !self.activate_creation_window(cx)
        {
            let home = self.home;
            cx.defer(move |cx| {
                let _ = home.update(cx, |_, window, cx| {
                    cx.activate(true);
                    window.activate_window();
                });
            });
        }
        match request {
            OpenRequest::Activate => {}
            OpenRequest::Import { urls } => {
                self.pending_imports.extend(urls);
                self.handle_resource_open(cx);
            }
            OpenRequest::Launch { .. } | OpenRequest::Shortcut(_) => {
                self.sheep.pending_launches.push_back(request);
                self.discover_sheep(cx);
            }
        }
    }

    pub(super) fn launch_request(
        &mut self,
        request: OpenRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (id, shortcut, offline_name) = match request {
            OpenRequest::Shortcut(request) => {
                let mut matches = self.instances.iter().filter(|i| i.uuid == request.uuid);
                let Some(instance) = matches.next() else {
                    return self.report_error(
                        "Shortcut instance not found. It may have been removed.".into(),
                        cx,
                    );
                };
                if matches.next().is_some() {
                    return self
                        .report_error("More than one instance has this shortcut ID.".into(), cx);
                }
                (instance.id.clone(), request, None)
            }
            OpenRequest::Launch {
                id,
                profile,
                world,
                server,
                offline,
            } => {
                let Some(instance) = self.instances.iter().find(|i| i.id == id) else {
                    return self.report_error("Launch instance not found.".into(), cx);
                };
                let profile = if let Some(name) = profile {
                    let mut accounts = self.profiles().iter().filter(|p| p.name == name);
                    let Some(account) = accounts.next() else {
                        return self.report_error("Launch profile not found.".into(), cx);
                    };
                    if accounts.next().is_some() {
                        return self.report_error(
                            "More than one account has this profile name.".into(),
                            cx,
                        );
                    }
                    Some(account.id.clone())
                } else {
                    None
                };
                (
                    id,
                    ShortcutLaunch {
                        uuid: instance.uuid.clone(),
                        profile,
                        world,
                        server,
                    },
                    offline,
                )
            }
            _ => return,
        };
        if self.busy {
            return self.report_error(
                "The launcher is busy. Try launching again when it finishes.".into(),
                cx,
            );
        }
        let target = shortcut
            .world
            .clone()
            .map(QuickPlay::World)
            .or_else(|| shortcut.server.clone().map(QuickPlay::Server));
        self.launch_with_options(
            &id,
            None,
            window.viewport_size(),
            LaunchOptions {
                target,
                shortcut: Some(&shortcut),
                offline_name,
                ..Default::default()
            },
            cx,
        );
    }

    pub(super) fn handle_resource_open(&mut self, cx: &mut Context<Self>) {
        if self.busy
            || self.dialog.is_some()
            || self.palette.is_some()
            || self.creation_window.is_some()
            || self.sheep_backend().is_none()
        {
            return;
        }
        let Some(raw) = self.pending_imports.pop_front() else {
            return;
        };
        self.busy = true;
        let inspect = cx
            .background_executor()
            .spawn(async move { import_target(&raw) });
        cx.spawn(async move |workspace, cx| {
            let target = inspect.await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.busy = false;
                cx.notify();
                match target {
                    Ok(Import::Resource(path)) => workspace.open_resource_target(path, cx),
                    Ok(Import::Project(project)) => {
                        workspace.open_modrinth_project(&project, cx);
                    }
                    Ok(Import::Archive(input)) => {
                        if let Err(error) = workspace.open_archive_import(&input, cx) {
                            workspace.report_error(error, cx);
                        }
                    }
                    Err(error) => workspace.report_error(error, cx),
                }
            });
        })
        .detach();
    }
}

enum Import {
    Resource(PathBuf),
    Project(String),
    Archive(String),
}

#[derive(PartialEq)]
pub(super) enum ZipKind {
    Modpack,
    Resource,
}

pub(super) fn zip_kind(path: &Path) -> Option<ZipKind> {
    #[cfg(target_os = "macos")]
    let (path, flags) = {
        let path = if path.starts_with("/tmp") || path.starts_with("/var") {
            Path::new("/private").join(path.strip_prefix("/").ok()?)
        } else {
            path.to_owned()
        };
        (path, libc::O_NOFOLLOW_ANY)
    };
    #[cfg(not(target_os = "macos"))]
    let flags = libc::O_NOFOLLOW;
    let file = File::options()
        .read(true)
        .custom_flags(flags | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut kind = None;
    for entry in zip.file_names() {
        if matches!(
            entry,
            "modrinth.index.json" | "instance.cfg" | "bin/modpack.jar" | "bin/version.json"
        ) || entry
            .split_once('/')
            .is_some_and(|(_, leaf)| leaf == "instance.cfg")
        {
            return Some(ZipKind::Modpack);
        }
        if matches!(
            entry,
            "pack.mcmeta"
                | "pack.txt"
                | "level.dat"
                | "fabric.mod.json"
                | "quilt.mod.json"
                | "mcmod.info"
                | "forgeversion.properties"
                | "META-INF/mods.toml"
                | "META-INF/neoforge.mods.toml"
                | "META-INF/nil/mappings.json"
        ) || entry.ends_with("/level.dat")
            || entry
                .split('/')
                .any(|part| part.eq_ignore_ascii_case("shaders"))
        {
            kind = Some(ZipKind::Resource);
        }
    }
    if let Ok(manifest) = zip.by_name("manifest.json") {
        const LIMIT: u64 = 16 * 1024 * 1024;
        if kind.is_none() || manifest.size() > LIMIT {
            return Some(ZipKind::Modpack);
        }
        let mut data = Vec::new();
        manifest.take(LIMIT + 1).read_to_end(&mut data).ok()?;
        if data.len() as u64 > LIMIT
            || serde_json::from_slice::<serde_json::Value>(&data)
                .is_ok_and(|value| value.get("manifestType").is_some())
        {
            return Some(ZipKind::Modpack);
        }
    }
    kind
}

fn import_target(raw: &str) -> Result<Import, String> {
    const INVALID: &str = "Choose a local Minecraft file or a direct HTTPS modpack link.";
    if is_modrinth_link(raw) {
        return modrinth_link_project(raw)
            .map(Import::Project)
            .ok_or_else(|| UNSUPPORTED_MODRINTH_LINK.into());
    }
    let url = Url::parse(raw).map_err(|_| INVALID)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(INVALID.into());
    }
    if url.scheme() == "file" {
        if url.query().is_some()
            || url.fragment().is_some()
            || url.host_str().is_some_and(|h| h != "localhost")
        {
            return Err(INVALID.into());
        }
        let path = url.to_file_path().map_err(|_| INVALID)?;
        if !path.is_file() {
            return Err("The requested Minecraft file is unavailable.".into());
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        if ext.eq_ignore_ascii_case("mrpack")
            || (ext.eq_ignore_ascii_case("zip") && zip_kind(&path) == Some(ZipKind::Modpack))
        {
            return Ok(Import::Archive(url.into()));
        }
        return Ok(Import::Resource(path));
    }
    let target = if matches!(url.scheme(), "sheeplauncher" | "prismlauncher") {
        if url.host_str() != Some("import") || url.port().is_some() || url.fragment().is_some() {
            return Err(INVALID.into());
        }
        let encoded = url
            .query()
            .and_then(|query| {
                query
                    .split('&')
                    .find_map(|field| field.strip_prefix("url="))
            })
            .unwrap_or_else(|| url.path().trim_start_matches('/'));
        percent_encoding::percent_decode_str(encoded)
            .decode_utf8()
            .map_err(|_| INVALID)?
            .into_owned()
    } else {
        raw.to_owned()
    };
    let url = remote_pack::direct_url(&target)?;
    Ok(Import::Archive(url.into()))
}

#[cfg(test)]
mod single_instance {
    use super::*;

    #[test]
    fn links_only_offer_supported_imports() {
        for link in [
            "sheeplauncher://import?url=https%3A%2F%2Fexample.invalid%2FTest.zip",
            "prismlauncher://import/https%3A%2F%2Fexample.invalid%2FTest.zip",
        ] {
            let Ok(Import::Archive(input)) = import_target(link) else {
                panic!("Expected a direct archive import");
            };
            let source = remote_pack::import_source(&input).unwrap();
            assert_eq!(source.suggestion, "Test");
            assert_eq!(source.location["url"], "https://example.invalid/Test.zip");
        }
        assert!(
            matches!(import_target("MoDrInTh://MODPACK/test%5Fpack/"), Ok(Import::Project(id)) if id == "test_pack")
        );
        let signed =
            "sheeplauncher://import/https%3A%2F%2Fexample.invalid%2FA%2520B.zip%3Fx=a+b&y=c";
        let Ok(Import::Archive(input)) = import_target(signed) else {
            panic!("Expected a direct archive import");
        };
        let source = remote_pack::import_source(&input).unwrap();
        assert_eq!(source.suggestion, "A B");
        assert_eq!(
            source.location["url"],
            "https://example.invalid/A%20B.zip?x=a+b&y=c"
        );
        for link in [
            "sheeplauncher://import?url=file:///test.zip",
            "https://curseforge.com/example.zip",
            "https://example.invalid@other.invalid/a.zip",
            "file://other.invalid/a.jar",
            "modrinth://modpack/a/b",
            "modrinth://modpack//sop",
            "sheeplauncher://install?platform=curseforge",
        ] {
            assert!(import_target(link).is_err());
        }
    }
}

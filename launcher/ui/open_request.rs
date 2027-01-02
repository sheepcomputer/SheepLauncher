use std::{
    io::Read,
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
            #[cfg(not(windows))]
            crate::platform::cancel_overview_hide();
            self.overview_dismissed = false;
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
            OpenRequest::Launch { .. } | OpenRequest::Shortcut(_) | OpenRequest::Show { .. } => {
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
            OpenRequest::Show { id } => {
                if !self.instances.iter().any(|instance| instance.id == id) {
                    return self.report_error("Instance not found.".into(), cx);
                }
                self.open_instance_editor(&id, window, cx);
                return;
            }
            OpenRequest::Shortcut(mut request) => {
                let mut matches = self
                    .instances
                    .iter()
                    .filter(|i| i.uuid.eq_ignore_ascii_case(&request.uuid));
                let Some(instance) = matches.next() else {
                    return self.report_error(
                        "Shortcut instance not found. It may have been removed.".into(),
                        cx,
                    );
                };
                if instance.ambiguous_uuid || matches.next().is_some() {
                    return self
                        .report_error("More than one instance has this shortcut ID.".into(), cx);
                }
                request.uuid.clone_from(&instance.uuid);
                (instance.id.clone(), request, None)
            }
            OpenRequest::Launch {
                id,
                show_window,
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
                        show_window,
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
        if self.onboarding.is_some()
            || self.busy
            || self.dialog.is_some()
            || self.palette.is_some()
            || self.creation_window.is_some()
            || self.sheep.creating.is_some()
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
    #[cfg(target_os = "macos")]
    let file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::File::options()
            .read(true)
            .custom_flags(flags | libc::O_NONBLOCK)
            .open(path)
            .ok()?
    };
    #[cfg(not(target_os = "macos"))]
    let file = crate::platform::open_file(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut kind = None;
    for entry in zip.file_names() {
        let entry = entry.ok()?;
        let entry = entry.as_ref();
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
    if let Ok(manifest) = sheep_engine::zip_entry::by_name(&mut zip, "manifest.json") {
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

use super::{Backend, PackLogos};
use serde_json::json;
use std::path::PathBuf;

fn icon_key(provider: &str, logo: &str) -> Option<String> {
    let prefix = match provider {
        "modrinth" => "Modrinth",
        "atlauncher" => "ATLauncher",
        "ftb" => "FTB",
        "technic" => "Technic",
        _ => return None,
    };
    (logo.len() == 64 && logo.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("{prefix}-{}", &logo[..16]))
}

fn prepare_icon(source: PathBuf, key: &str) -> Option<(tempfile::TempDir, PathBuf)> {
    let directory = tempfile::tempdir().ok()?;
    let path = directory.path().join(format!("{key}.png"));
    PackLogos::decode_logo(source, 256)?.save(&path).ok()?;
    Some((directory, path))
}

pub(in crate::workspace) async fn install_pack_icon(
    backend: &Backend,
    id: &str,
    provider: &str,
    logo: &str,
    cx: &gpui::AsyncApp,
) -> Option<()> {
    let key = icon_key(provider, logo)?;
    let library = backend.instances().await.ok()?;
    let instance = library.instances.iter().find(|item| item.id == id)?;
    if instance.icon.as_deref() != Some("grass") {
        return None;
    }

    if !library.custom_icons.iter().any(|icon| icon.key == key) {
        let source = PackLogos::logo_path(backend, logo).await?;
        let name = key.clone();
        let (directory, path) = cx
            .background_executor()
            .spawn(async move { prepare_icon(source, &name) })
            .await?;
        let imported = backend
            .request("instances.icons.import", json!({"paths": [path]}))
            .await
            .ok()?;
        drop(directory);
        if imported["firstImported"] != key {
            return None;
        }
    }
    backend
        .request("instances.icon", json!({"instanceId":id,"icon":key}))
        .await
        .ok()?;
    Some(())
}

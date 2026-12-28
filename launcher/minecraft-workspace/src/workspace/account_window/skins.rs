use std::{borrow::Cow, path::PathBuf, sync::Arc};

pub(super) use sheep_engine::SkinModel as Model;
use sheep_engine::{LocalSkin, SkinDelete, SkinDownload, SkinExport, SkinRename, SkinSelection};

use crate::backend::Backend;

use super::preview;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Skin {
    pub(super) name: Cow<'static, str>,
    pub(super) model: Model,
    pub(super) filename: Option<String>,
    source: Source,
}

#[derive(Clone, PartialEq, Eq)]
enum Source {
    Bundled {
        classic: &'static [u8],
        slim: &'static [u8],
    },
    Png(Arc<[u8]>),
}

impl Skin {
    pub(super) fn png(&self, model: Model) -> &[u8] {
        match (&self.source, model) {
            (Source::Bundled { classic, .. }, Model::Classic) => classic,
            (Source::Bundled { slim, .. }, Model::Slim) => slim,
            (Source::Png(bytes), _) => bytes,
        }
    }

    pub(super) fn selection(&self) -> Option<SkinSelection> {
        let Source::Png(png) = &self.source else {
            return None;
        };
        Some(SkinSelection {
            filename: self.filename.clone()?,
            png: png.clone(),
        })
    }

    pub(super) fn from_png(name: String, model: Model, png: impl Into<Arc<[u8]>>) -> Option<Self> {
        let png = png.into();
        preview::valid_skin(&png).then(|| Self {
            name: name.into(),
            model,
            filename: None,
            source: Source::Png(png),
        })
    }
}

macro_rules! skin {
    ($name:literal, $model:ident) => {
        Skin {
            name: Cow::Borrowed($name),
            model: Model::$model,
            filename: None,
            source: Source::Bundled {
                classic: include_bytes!(concat!(
                    "../../../resources/skins/textures/",
                    $name,
                    "_Classic.png"
                )),
                slim: include_bytes!(concat!(
                    "../../../resources/skins/textures/",
                    $name,
                    "_Slim.png"
                )),
            },
        }
    };
}

pub(super) const BUNDLED: [Skin; 9] = [
    skin!("Steve", Classic),
    skin!("Alex", Slim),
    skin!("Ari", Slim),
    skin!("Efe", Slim),
    skin!("Kai", Classic),
    skin!("Makena", Slim),
    skin!("Noor", Classic),
    skin!("Sunny", Classic),
    skin!("Zuri", Classic),
];

fn local(skin: LocalSkin) -> Option<Skin> {
    let mut decoded = Skin::from_png(skin.name, skin.model, skin.png)?;
    decoded.filename = Some(skin.filename);
    Some(decoded)
}

pub(super) async fn local_skins(backend: &Backend) -> Result<(PathBuf, Vec<Skin>), String> {
    let mut cursor = String::new();
    let mut skins = Vec::new();
    let mut directory = None;
    loop {
        let page = backend.run(Backend::skins_list, cursor.clone()).await?;
        if directory
            .as_ref()
            .is_some_and(|previous| previous != &page.directory)
            || page.next == cursor && !cursor.is_empty()
        {
            return Err("The skins folder changed while it was being listed.".into());
        }
        skins.extend(page.items.into_iter().filter_map(local));
        if page.next.is_empty() {
            return Ok((page.directory, skins));
        }
        directory = Some(page.directory);
        cursor = page.next;
    }
}

pub(super) enum SkinAction {
    Download(SkinDownload),
    Delete(SkinDelete),
    Rename(SkinRename),
    Import(PathBuf),
}

impl SkinAction {
    pub(super) fn filename(&self) -> Option<&str> {
        match self {
            Self::Delete(delete) => Some(&delete.selection.filename),
            Self::Rename(rename) => Some(&rename.selection.filename),
            Self::Import(_) | Self::Download(_) => None,
        }
    }
}

pub(super) async fn edit(backend: &Backend, action: SkinAction) -> Result<Option<Skin>, String> {
    let saved = match action {
        SkinAction::Download(request) => backend.run(Backend::skins_download, request).await?,
        SkinAction::Import(path) => backend.run(Backend::skins_import, path).await?,
        SkinAction::Rename(request) => backend.run(Backend::skins_rename, request).await?,
        SkinAction::Delete(request) => {
            backend.run(Backend::skins_delete, request).await?;
            return Ok(None);
        }
    };
    local(saved)
        .map(Some)
        .ok_or_else(|| "Couldn’t read the saved skin.".to_owned())
}

pub(super) async fn export(
    backend: &Backend,
    skin: &Skin,
    model: Model,
    path: PathBuf,
) -> Result<(), String> {
    let png = match &skin.source {
        Source::Png(bytes) => bytes.clone(),
        Source::Bundled { .. } => Arc::from(skin.png(model)),
    };
    backend
        .run(Backend::skins_export, SkinExport { path, png })
        .await
}

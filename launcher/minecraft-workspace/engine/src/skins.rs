mod directory;
pub(crate) mod download;

use crate::{Engine, Reply, storage::documents::Revision};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use directory::{Directory, absolute};
use image::{ImageDecoder, RgbaImage, codecs::png::PngDecoder};
use serde_json::{Value, json};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_TEXTURE: usize = 256 * 1024;
const MAX_INDEX: usize = 1024 * 1024;
const CHANGED: &str = "The selected file changed. Reopen the skin library and try again.";
const INDEX_ERROR: &str = "Could not save the skin index. Check the skins folder.";
const IMPORT_ERROR: &str = "Could not import the skin. A file with this name may already exist.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinModel {
    Classic,
    Slim,
}

impl SkinModel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Slim => "Slim",
        }
    }

    pub fn from_variant(variant: Option<&str>) -> Self {
        if variant.is_some_and(|variant| variant.eq_ignore_ascii_case("slim")) {
            Self::Slim
        } else {
            Self::Classic
        }
    }

    pub(crate) fn index_name(self) -> &'static str {
        match self {
            Self::Classic => "CLASSIC",
            Self::Slim => "SLIM",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalSkin {
    pub filename: String,
    pub name: String,
    pub model: SkinModel,
    pub png: Arc<[u8]>,
}

pub struct SkinPage {
    pub directory: PathBuf,
    pub items: Vec<LocalSkin>,
    pub next: String,
}

#[derive(Clone)]
pub struct SkinSelection {
    pub filename: String,
    pub png: Arc<[u8]>,
}

#[derive(Clone)]
pub struct SkinRename {
    pub selection: SkinSelection,
    pub name: String,
}

#[derive(Clone)]
pub struct SkinDelete {
    pub selection: SkinSelection,
    pub confirmed: bool,
}

#[derive(Clone)]
pub struct SkinExport {
    pub path: PathBuf,
    pub png: Arc<[u8]>,
}

pub enum SkinDownload {
    Player(String),
    Url(String),
}

pub(crate) fn png(bytes: &[u8], max_dimension: u32) -> Option<RgbaImage> {
    if bytes.len() > MAX_TEXTURE || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let decoder = PngDecoder::new(Cursor::new(bytes)).ok()?;
    let (w, h) = decoder.dimensions();
    if w > max_dimension || h > max_dimension {
        return None;
    }
    image::DynamicImage::from_decoder(decoder)
        .ok()
        .map(|image| image.into_rgba8())
}

pub(crate) fn decode_png(encoded: &str, max_dimension: u32) -> Option<RgbaImage> {
    if encoded.len() > MAX_TEXTURE.div_ceil(3) * 4 {
        return None;
    }
    png(&STANDARD.decode(encoded).ok()?, max_dimension)
}

pub(crate) fn valid_skin(bytes: &[u8]) -> bool {
    png(bytes, 64).is_some_and(|image| matches!(image.dimensions(), (64, 32 | 64)))
}

pub(crate) fn skin_image(encoded: &str) -> Option<(Vec<u8>, RgbaImage)> {
    if encoded.len() > MAX_TEXTURE.div_ceil(3) * 4 {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    let image = png(&bytes, 64)?;
    matches!(image.dimensions(), (64, 32 | 64)).then_some((bytes, image))
}

fn skin_name(filename: &str) -> Option<&str> {
    let (name, ext) = filename.rsplit_once('.')?;
    if !ext.eq_ignore_ascii_case("png")
        || name.trim().is_empty()
        || name.starts_with('.')
        || name.len() > 200
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return None;
    }
    Some(name)
}

fn selection(path: &Path) -> Option<(Directory, String)> {
    let path = absolute(path)?;
    let filename = path.file_name()?.to_str()?;
    skin_name(filename)?;
    let parent = Directory::open(path.parent()?, false).ok()?;
    Some((parent, filename.into()))
}

fn index(directory: &Directory) -> Reply<(Value, Option<Revision>)> {
    let Some(document) = directory.index().map_err(|_| INDEX_ERROR)? else {
        return Ok((json!({"skins":[]}), None));
    };
    let data: Value = serde_json::from_slice(&document.bytes).map_err(|_| INDEX_ERROR)?;
    if !data["skins"].is_array() {
        return Err(INDEX_ERROR.into());
    }
    Ok((data, Some(document)))
}

fn model_update<'a>(
    directory: &'a Directory,
    old: &str,
    new: &str,
    model: SkinModel,
) -> Reply<impl FnOnce() -> Reply<()> + use<'a>> {
    let (mut root, previous) = index(directory)?;
    let entries = root["skins"].as_array_mut().unwrap();
    let mut saved = None;
    entries.retain(|entry| {
        let key = entry["name"].as_str().unwrap_or_default();
        if !key.is_empty() && key == old && saved.is_none() {
            saved = Some(entry.clone());
        }
        key.is_empty() || (key != old && key != new)
    });
    let changed = !new.is_empty() || saved.is_some();
    if !new.is_empty() {
        let mut row = saved.unwrap_or_else(|| json!({}));
        row["name"] = json!(new);
        row["model"] = json!(model.index_name());
        entries.push(row);
    }
    let data = serde_json::to_vec(&root).map_err(|_| INDEX_ERROR)?;
    if data.len() > MAX_INDEX {
        return Err(INDEX_ERROR.into());
    }
    Ok(move || {
        if changed {
            directory
                .publish("index.json", &data, previous.as_ref())
                .map_err(|_| INDEX_ERROR)?;
        }
        Ok(())
    })
}

fn item(filename: &str, png: Vec<u8>, index: &Value) -> LocalSkin {
    let name = skin_name(filename).unwrap();
    let model = index["skins"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .filter(|entry| entry["name"] == name)
        .find_map(|entry| match entry["model"].as_str() {
            Some("CLASSIC") => Some(SkinModel::Classic),
            Some("SLIM") => Some(SkinModel::Slim),
            _ => None,
        })
        .unwrap_or_else(|| {
            let lower = name.to_ascii_lowercase();
            if lower.ends_with("-slim") || lower.ends_with("_slim") {
                SkinModel::Slim
            } else {
                SkinModel::Classic
            }
        });
    LocalSkin {
        filename: filename.to_owned(),
        name: name.to_owned(),
        model,
        png: png.into(),
    }
}

impl Engine {
    fn skin_path(&self) -> Result<PathBuf, String> {
        let config = self.global()?;
        let directory = config
            .get("SkinsDir")
            .map(String::as_str)
            .unwrap_or("skins");
        absolute(&self.data.join(directory))
            .ok_or_else(|| "Could not open the skins folder without following links.".into())
    }

    pub fn skins_list(&self, after: String) -> Reply<SkinPage> {
        let _guard = self.accounts.skins.lock().unwrap();
        let path = self.skin_path()?;
        let directory = Directory::open(&path, true)?;
        let models = index(&directory).map(|(root, _)| root).unwrap_or_default();
        let mut items = Vec::new();
        let mut next = String::new();
        for filename in directory.filenames()? {
            if filename.encode_utf16().cmp(after.encode_utf16()).is_le() {
                continue;
            }
            let Some(png) = directory.skin(&filename) else {
                continue;
            };
            items.push(item(&filename, png, &models));
            if items.len() == 24 {
                next = filename;
                break;
            }
        }
        Ok(SkinPage {
            directory: path,
            items,
            next,
        })
    }

    pub fn skins_import(&self, path: PathBuf) -> Reply<LocalSkin> {
        let _guard = self.accounts.skins.lock().unwrap();
        let _staging = self.begin_staging()?;
        let directory = Directory::open(&self.skin_path()?, true)?;
        let (parent, filename) = selection(&path).ok_or("Choose a readable PNG skin file.")?;
        let png = parent
            .skin(&filename)
            .ok_or("Choose a 64 × 64 or 64 × 32 Minecraft PNG skin.")?;
        let name = skin_name(&filename).unwrap();
        install(&directory, name, png, None)
    }

    pub fn skins_export(&self, export: SkinExport) -> Reply<()> {
        let _guard = self.accounts.skins.lock().unwrap();
        let _staging = self.begin_staging()?;
        let (parent, filename) =
            selection(&export.path).ok_or("Choose a destination ending in .png.")?;
        let error = "Could not save the skin. Choose a writable folder and a new filename.";
        if !valid_skin(&export.png) {
            return Err(error.into());
        }
        parent
            .publish(&filename, &export.png, None)
            .map_err(|_| error)?;
        Ok(())
    }

    fn selected_skin(&self, selection: SkinSelection) -> Reply<(Directory, LocalSkin)> {
        let directory = Directory::open(&self.skin_path()?, true)?;
        let filename = selection.filename;
        skin_name(&filename).ok_or(CHANGED)?;
        let png = directory
            .skin(&filename)
            .filter(|bytes| bytes.as_slice() == selection.png.as_ref())
            .ok_or(CHANGED)?;
        let models = index(&directory).map(|(root, _)| root).unwrap_or_default();
        Ok((directory, item(&filename, png, &models)))
    }

    pub fn skins_delete(&self, delete: SkinDelete) -> Reply<()> {
        let _guard = self.accounts.skins.lock().unwrap();
        let _staging = self.begin_staging()?;
        let (directory, skin) = self.selected_skin(delete.selection)?;
        if !delete.confirmed {
            return Err("Confirm deletion of the selected skin.".into());
        }
        if self.skin_in_use(&skin.png)? {
            return Err("This skin is in use by a saved profile.".into());
        }
        let save = model_update(&directory, &skin.name, "", skin.model)?;
        directory.edit(&skin.filename, None, &skin.png, || Ok(()), save)
    }

    pub fn skins_rename(&self, rename: SkinRename) -> Reply<LocalSkin> {
        let _guard = self.accounts.skins.lock().unwrap();
        let _staging = self.begin_staging()?;
        let (directory, mut skin) = self.selected_skin(rename.selection)?;
        let new = rename.name.trim();
        let destination = format!("{new}.png");
        if skin_name(&destination) != Some(new) {
            return Err("Enter a new skin name without path separators.".into());
        }
        if skin.name != new {
            let save = model_update(&directory, &skin.name, new, skin.model)?;
            directory.edit(
                &skin.filename,
                Some(&destination),
                &skin.png,
                || {
                    #[cfg(feature = "qa-fixtures")]
                    self.hold_qa_operation("stage-skin-rename")?;
                    Ok(())
                },
                save,
            )?;
            skin.filename = destination;
            skin.name = new.to_owned();
        }
        Ok(skin)
    }
}

fn install(
    directory: &Directory,
    name: &str,
    png: Vec<u8>,
    model: Option<SkinModel>,
) -> Reply<LocalSkin> {
    let filename = format!("{name}.png");
    if skin_name(&filename) != Some(name) {
        return Err("Could not save a skin with this name.".into());
    }
    let fresh = if directory.skin(&filename).as_deref() != Some(png.as_slice()) {
        Some(
            directory
                .publish(&filename, &png, None)
                .map_err(|_| IMPORT_ERROR)?,
        )
    } else {
        None
    };
    if let Some(model) = model
        && model_update(directory, "", name, model)
            .and_then(|save| save())
            .is_err()
    {
        if let Some(file) = fresh {
            directory
                .remove_owned(&filename, &file)
                .map_err(|_| "Could not remove the new skin. Check the skins folder.")?;
        }
        return Err("Could not save the skin model.".into());
    }
    let models = index(directory).map(|(root, _)| root).unwrap_or_default();
    Ok(item(&filename, png, &models))
}

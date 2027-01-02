use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{
    CustomIcon, Engine, Reply,
    library::{move_to_trash, read_file},
    storage::documents::{Directory, Revision},
};
use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufReader, Cursor, Write},
    path::{Path, PathBuf},
};

pub(crate) const MAX_BYTES: u64 = 16 * 1024 * 1024;
const BAD_IMAGE: &str = "Could not read the image. Choose a supported image no larger than 4096 × 4096 pixels and 16 MiB.";
const BAD_FOLDER: &str = "The configured icon directory is unavailable or uses a symbolic link.";
const DUPLICATE: &str = "An icon with this name already exists. Rename the image and retry.";
const STALE: &str = "The custom icon changed. Reopen the icon picker and try again.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IconRevision {
    device: u64,
    inode: u64,
    length: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    #[cfg(windows)]
    digest: [u8; 32],
}

pub struct IconCatalog {
    pub icons: Vec<CustomIcon>,
    pub first_imported: Option<String>,
}

pub(crate) fn current_key(key: &str) -> &str {
    match key {
        "sheep-gradient:yunagi" => "sheep-gradient:benibana",
        "sheep-gradient:tetsusabi" => "sheep-gradient:ruri",
        "sheep-gradient:urushi" => "sheep-gradient:seiji",
        _ => key,
    }
}

fn builtin_image(key: &str) -> Option<&'static [u8]> {
    macro_rules! image {
        ($name:literal) => {
            include_bytes!(concat!("../../resources/", $name, ".png"))
        };
    }
    Some(match current_key(key) {
        "grass" => image!("grass"),
        "sheep-gradient:asagi" => image!("sheep-gradient-asagi"),
        "sheep-gradient:yuzu" => image!("sheep-gradient-yuzu"),
        "sheep-gradient:ruri" => image!("sheep-gradient-ruri"),
        "sheep-gradient:gofun" => image!("sheep-gradient-gofun"),
        "sheep-gradient:kaki" => image!("sheep-gradient-kaki"),
        "sheep-gradient:sakura" => image!("sheep-gradient-sakura"),
        "sheep-gradient:seiji" => image!("sheep-gradient-seiji"),
        "sheep-gradient:aotake" => image!("sheep-gradient-aotake"),
        "sheep-gradient:benibana" => image!("sheep-gradient-benibana"),
        "sheep-gradient:ayame" => image!("sheep-gradient-ayame"),
        _ => return None,
    })
}

pub(crate) fn builtin(key: &str) -> bool {
    builtin_image(key).is_some()
}

fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key == key.trim()
        && !key.starts_with('.')
        && key.len() <= 240
        && !key.contains(['/', '\\', ':'])
        && !key.chars().any(char::is_control)
}

fn supported(extension: &str) -> bool {
    matches!(
        extension,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" | "svg"
    )
}

fn stem(path: &Path) -> Option<&str> {
    path.file_stem()?.to_str()
}

fn extension(path: &Path) -> Option<&str> {
    path.extension()?.to_str()
}

fn svg_image(file: fs::File) -> Result<DynamicImage, String> {
    use resvg::{tiny_skia, usvg};
    use std::io::Read;
    let mut data = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|_| BAD_IMAGE)?;
    if data.len() as u64 > MAX_BYTES || data.starts_with(&[0x1f, 0x8b]) {
        return Err(BAD_IMAGE.into());
    }
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, _, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_data(&data, &options).map_err(|_| BAD_IMAGE)?;
    let size = tree.size();
    let max = size.width().max(size.height());
    if max > 4096.0 {
        return Err(BAD_IMAGE.into());
    }
    let scale = (512.0 / max).min(1.0);
    let width = (size.width() * scale).ceil() as u32;
    let height = (size.height() * scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or(BAD_IMAGE)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let png = pixmap.encode_png().map_err(|_| BAD_IMAGE)?;
    image::load_from_memory(&png).map_err(|_| BAD_IMAGE.into())
}

pub(crate) fn image_input(path: &Path) -> Result<DynamicImage, String> {
    if !path.is_absolute()
        || !stem(path).is_some_and(valid_key)
        || !extension(path).is_some_and(|ext| supported(&ext.to_ascii_lowercase()))
    {
        return Err("Choose a supported local image with a usable filename.".into());
    }
    let file = read_file(path, MAX_BYTES).map_err(|_| BAD_IMAGE)?;
    if extension(path).is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) {
        return svg_image(file);
    }
    decode_image(BufReader::new(file))
}

pub(crate) fn decode_image(source: impl std::io::BufRead + std::io::Seek) -> Reply<DynamicImage> {
    let mut reader = ImageReader::new(source)
        .with_guessed_format()
        .map_err(|_| BAD_IMAGE)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| BAD_IMAGE)?;
    if image.width() > 512 || image.height() > 512 {
        Ok(image.resize(512, 512, image::imageops::FilterType::Lanczos3))
    } else {
        Ok(image)
    }
}

pub(crate) fn encode(image: &DynamicImage, format: ImageFormat) -> Result<Vec<u8>, String> {
    let mut buffer = Cursor::new(Vec::new());
    image
        .write_to(&mut buffer, format)
        .map_err(|e| e.to_string())?;
    Ok(buffer.into_inner())
}

pub(crate) struct BundledIcon {
    pub(crate) key: String,
    directory: Directory,
    revision: Revision,
}

impl BundledIcon {
    pub(crate) fn rollback(self) -> Reply<()> {
        self.directory
            .remove(&format!("{}.png", self.key), &self.revision)
    }
}

impl Engine {
    pub(crate) fn register_bundled_icon(&self, image: &DynamicImage) -> Reply<BundledIcon> {
        let directory = Directory::open(&self.icons_dir(true)?, STALE, BAD_FOLDER)?;
        let id = uuid::Uuid::new_v4().simple().to_string();
        let key = format!("Modrinth-{}", &id[..16]);
        let png = encode(image, ImageFormat::Png)?;
        let revision = directory.publish(&format!("{key}.png"), None, &png)?;
        Ok(BundledIcon {
            key,
            directory,
            revision,
        })
    }

    fn icons_dir(&self, create: bool) -> Result<PathBuf, String> {
        let config = self.effective_global()?;
        let path = self.data.join(&config["IconsDir"]);
        if config["IconsDir"].is_empty() || path.is_symlink() {
            return Err(BAD_FOLDER.into());
        }
        if create && !path.exists() {
            if !path.starts_with(&self.data)
                || path
                    .components()
                    .any(|part| matches!(part, std::path::Component::ParentDir))
                || path.ancestors().any(Path::is_symlink)
            {
                return Err(BAD_FOLDER.into());
            }
            fs::create_dir_all(&path).map_err(|_| BAD_FOLDER)?;
        }
        if !path.is_dir() || path.canonicalize().ok().as_ref() != Some(&path) {
            return Err(BAD_FOLDER.into());
        }
        Ok(path)
    }

    fn files(&self, only: Option<&str>) -> Result<Vec<CustomIcon>, String> {
        let mut entries = Vec::new();
        let mut counts = HashMap::new();
        for entry in fs::read_dir(self.icons_dir(false)?).map_err(|_| BAD_FOLDER)? {
            let path = entry.map_err(|_| BAD_FOLDER)?.path();
            let Some(key) = stem(&path) else { continue };
            let Some(ext) = extension(&path) else {
                continue;
            };
            let Ok(meta) = path.linked_snapshot() else {
                continue;
            };
            if !supported(&ext.to_ascii_lowercase()) || !meta.is_file() {
                continue;
            }
            let folded = key.to_lowercase();
            *counts.entry(folded.clone()).or_insert(0) += 1;
            if only.is_none_or(|filter| filter == key)
                && valid_key(key)
                && !matches!(folded.as_str(), "grass" | "default")
                && meta.nlink() == 1
                && (1..=MAX_BYTES).contains(&meta.len())
            {
                #[cfg(windows)]
                let Ok(bytes) = crate::content::read_bounded(&path, MAX_BYTES as usize) else {
                    continue;
                };
                entries.push(CustomIcon {
                    key: key.to_owned(),
                    replaceable: !ext.eq_ignore_ascii_case("svg"),
                    revision: IconRevision {
                        #[cfg(windows)]
                        digest: {
                            use sha2::{Digest, Sha256};
                            Sha256::digest(bytes).into()
                        },
                        device: meta.dev(),
                        inode: meta.ino(),
                        length: meta.len(),
                        modified: (meta.mtime(), meta.mtime_nsec()),
                        changed: (meta.ctime(), meta.ctime_nsec()),
                    },
                    path,
                });
            }
        }
        entries.retain(|icon| counts[&icon.key.to_lowercase()] == 1);
        entries.sort_by_cached_key(|icon| icon.key.to_lowercase());
        Ok(entries)
    }

    pub(crate) fn custom_icons(&self) -> Vec<CustomIcon> {
        self.files(None).unwrap_or_default()
    }

    fn custom_file(&self, key: &str) -> Option<PathBuf> {
        self.files(Some(key))
            .ok()?
            .into_iter()
            .find(|icon| icon.key == key)
            .map(|icon| icon.path)
    }

    fn check_icon(&self, selected: &CustomIcon) -> Result<(), String> {
        self.files(Some(&selected.key))?
            .contains(selected)
            .then_some(())
            .ok_or_else(|| STALE.into())
    }

    pub(crate) fn valid_icon(&self, key: &str) -> bool {
        builtin(key) || (valid_key(key) && self.custom_file(key).is_some())
    }

    pub(crate) fn icon_image(&self, key: &str) -> Result<DynamicImage, String> {
        if !builtin(key)
            && let Some(path) = self.custom_file(key)
            && let Ok(image) = image_input(&path)
        {
            return Ok(image);
        }
        image::load_from_memory(
            builtin_image(key).unwrap_or_else(|| builtin_image("grass").unwrap()),
        )
        .map_err(|_| "Could not load the shortcut icon.".into())
    }

    pub fn instances_icons_list(&self, _: ()) -> Reply<IconCatalog> {
        self.icons_dir(true)?;
        Ok(IconCatalog {
            icons: self.files(None)?,
            first_imported: None,
        })
    }

    pub fn instances_icons_import(&self, paths: Vec<PathBuf>) -> Reply<IconCatalog> {
        let _guard = self.library_mutation()?;
        if !(1..=8).contains(&paths.len()) {
            return Err("Choose one to eight local image files.".into());
        }
        let directory = self.icons_dir(true)?;
        let stage = tempfile::tempdir_in(&directory)
            .map_err(|_| "Could not prepare the icon directory for import.")?;
        let mut used: HashSet<String> = ["default".into(), "grass".into()].into();
        for entry in fs::read_dir(&directory).map_err(|_| BAD_FOLDER)? {
            if let Some(key) = stem(&entry.map_err(|_| BAD_FOLDER)?.path()) {
                used.insert(key.to_lowercase());
            }
        }
        let mut keys = Vec::new();
        for path in &paths {
            let image = image_input(path)?;
            let key = stem(path).ok_or(BAD_IMAGE)?;
            if !used.insert(key.to_lowercase()) {
                return Err(DUPLICATE.into());
            }
            let output = stage.path().join(format!("{key}.png"));
            image
                .save(&output)
                .map_err(|_| "Could not write the imported icon.")?;
            keys.push(key);
        }
        let mut installed: Vec<PathBuf> = Vec::new();
        for key in &keys {
            let name = format!("{key}.png");
            let output = directory.join(&name);
            if fs::hard_link(stage.path().join(&name), &output).is_err() {
                for path in installed {
                    let prepared = stage.path().join(path.file_name().unwrap());
                    if path
                        .linked_snapshot()
                        .ok()
                        .zip(prepared.linked_snapshot().ok())
                        .is_some_and(|(a, b)| a.dev() == b.dev() && a.ino() == b.ino())
                    {
                        fs::remove_file(path).map_err(
                            |_| "Could not finish importing the icons or undo every file added.",
                        )?;
                    }
                }
                return Err("Could not install the icons. An icon may already exist or the directory may be unwritable.".into());
            }
            installed.push(output);
        }
        drop(stage);
        self.changed();
        Ok(IconCatalog {
            icons: self.custom_icons(),
            first_imported: keys.first().map(|k| (*k).to_owned()),
        })
    }

    pub fn instances_icons_replace(
        &self,
        (selected, source): (CustomIcon, PathBuf),
    ) -> Reply<IconCatalog> {
        let _guard = self.library_mutation()?;
        self.check_icon(&selected)?;
        let image = image_input(&source)?;
        let error = "Could not replace the custom icon. The original icon was kept.";
        let format = ImageFormat::from_path(&selected.path).map_err(|_| error)?;
        let bytes = encode(&image, format).map_err(|_| error)?;
        let mut file =
            tempfile::NamedTempFile::new_in(self.icons_dir(false)?).map_err(|_| error)?;
        file.write_all(&bytes).map_err(|_| error)?;
        self.check_icon(&selected)?;
        file.persist(&selected.path).map_err(|_| error)?;
        self.changed();
        Ok(IconCatalog {
            icons: self.custom_icons(),
            first_imported: None,
        })
    }

    pub fn instances_icons_remove(&self, selected: CustomIcon) -> Reply<IconCatalog> {
        let _guard = self.library_mutation()?;
        self.check_icon(&selected)?;
        move_to_trash(&selected.path)
            .map_err(|_| "Could not move the custom icon to the Trash.")?;
        self.changed();
        Ok(IconCatalog {
            icons: self.custom_icons(),
            first_imported: None,
        })
    }
}

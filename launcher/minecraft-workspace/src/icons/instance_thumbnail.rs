use std::{
    collections::{BTreeMap, VecDeque},
    fs::File,
    hash::{Hash, Hasher},
    io::{BufReader, Cursor},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::SystemTime,
};

use gpui::{
    AbsoluteLength, App, Asset, Div, Global, ImageSource, ImgResourceLoader, ObjectFit,
    RenderImage, Resource, div, prelude::*,
};
use image::{DynamicImage, Frame, ImageReader, Limits, Rgba, RgbaImage, imageops::FilterType};

use super::{INSTANCE_GRASS, rounded_icon};

const MAX_ICON_BYTES: u64 = 16 * 1024 * 1024;
const MAX_THUMBNAIL_SIDE: u32 = 512;
const MAX_SIZES_PER_FILE: usize = 8;
const MAX_PACK_PREVIEWS: usize = 128;

#[derive(Clone, PartialEq, Eq)]
enum ThumbnailOrigin {
    Pack {
        image: Arc<RenderImage>,
        contain: bool,
    },
    Embedded(&'static str),
    File {
        path: Arc<PathBuf>,
        modified: Option<SystemTime>,
        bytes: u64,
    },
}

impl Hash for ThumbnailOrigin {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Embedded(key) => key.hash(state),
            Self::File {
                path,
                modified,
                bytes,
            } => (path, modified, bytes).hash(state),
            Self::Pack { image, contain } => (image.id, contain).hash(state),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct ThumbnailKey {
    origin: ThumbnailOrigin,
    width: u32,
    height: u32,
    soft_bottom: bool,
}

#[derive(Default)]
struct ThumbnailSizes {
    files: BTreeMap<Arc<PathBuf>, VecDeque<ThumbnailKey>>,
    embedded: VecDeque<ThumbnailKey>,
    packs: VecDeque<ThumbnailKey>,
}

impl Global for ThumbnailSizes {}

impl ThumbnailSizes {
    fn touch(&mut self, key: &ThumbnailKey) -> Option<ThumbnailKey> {
        let (sizes, limit) = match &key.origin {
            ThumbnailOrigin::Embedded(_) => (&mut self.embedded, MAX_SIZES_PER_FILE),
            ThumbnailOrigin::File { path, .. } => (
                self.files.entry(path.clone()).or_default(),
                MAX_SIZES_PER_FILE,
            ),
            ThumbnailOrigin::Pack { .. } => (&mut self.packs, MAX_PACK_PREVIEWS),
        };
        if let Some(index) = sizes.iter().position(|existing| existing == key) {
            sizes.remove(index);
        }
        sizes.push_back(key.clone());
        if sizes.len() > limit {
            sizes.pop_front()
        } else {
            None
        }
    }
}

struct InstanceThumbnail;

impl Asset for InstanceThumbnail {
    type Source = ThumbnailKey;
    type Output = Option<Arc<RenderImage>>;

    fn load(key: Self::Source, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        load_thumbnail(key)
    }
}

async fn load_thumbnail(key: ThumbnailKey) -> Option<Arc<RenderImage>> {
    let image = match &key.origin {
        ThumbnailOrigin::Pack { image, .. } => {
            let size = image.size(0);
            let mut pixels = RgbaImage::from_raw(
                size.width.0 as u32,
                size.height.0 as u32,
                image.as_bytes(0)?.to_vec(),
            )?;
            for pixel in pixels.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            DynamicImage::ImageRgba8(pixels)
        }
        ThumbnailOrigin::Embedded(key) => {
            let bytes = if *key == INSTANCE_GRASS {
                super::DEFAULT_SHEEP_ARTWORK
            } else {
                super::GRADIENTS.iter().find(|(id, _, _)| id == key)?.2
            };
            ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png)
                .decode()
                .ok()?
        }
        ThumbnailOrigin::File { path, bytes, .. } => {
            let file = File::options()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(path.as_ref())
                .ok()?;
            let info = file.metadata().ok()?;
            if !info.is_file() || info.len() != *bytes || info.len() > MAX_ICON_BYTES {
                return None;
            }

            let mut reader =
                ImageReader::with_format(BufReader::new(file), image::ImageFormat::Png);
            let mut limits = Limits::default();
            limits.max_image_width = Some(1024);
            limits.max_image_height = Some(1024);
            limits.max_alloc = Some(MAX_ICON_BYTES);
            reader.limits(limits);
            reader.decode().ok()?
        }
    };
    let contain = matches!(key.origin, ThumbnailOrigin::Pack { contain: true, .. });
    let thumbnail = resize_bgra(image, key.width, key.height, contain, key.soft_bottom);
    Some(Arc::new(RenderImage::new([Frame::new(thumbnail)])))
}

fn soften_bottom(image: &mut image::Rgba32FImage) {
    let (width, height) = image.dimensions();
    let start = height / 2;
    let strip = image::imageops::crop_imm(image, 0, start, width, height - start).to_image();
    let blurred = image::imageops::blur(&strip, height as f32 * 0.022);
    for (x, y, pixel) in blurred.enumerate_pixels() {
        let position = (start + y) as f32 / height as f32;
        let blend = ((position - 0.60) / 0.20).clamp(0., 1.);
        let original = image.get_pixel_mut(x, start + y);
        for (channel, blurred) in original.0.iter_mut().zip(pixel.0) {
            *channel += (blurred - *channel) * blend;
        }
    }
}

fn resize_bgra(
    image: DynamicImage,
    width: u32,
    height: u32,
    contain: bool,
    soft_bottom: bool,
) -> RgbaImage {
    let source_width = image.width();
    let source_height = image.height();
    let (mut pixels, width, height) = if contain {
        let scale = (width as f32 / source_width as f32).min(height as f32 / source_height as f32);
        let width = (source_width as f32 * scale).round().max(1.) as u32;
        let height = (source_height as f32 * scale).round().max(1.) as u32;
        (image.into_rgba32f(), width, height)
    } else {
        let crop_size = source_width.min(source_height);
        let square = image.crop_imm(
            (source_width - crop_size) / 2,
            (source_height - crop_size) / 2,
            crop_size,
            crop_size,
        );
        (square.into_rgba32f(), width, height)
    };
    for Rgba([red, green, blue, alpha]) in pixels.pixels_mut() {
        *red *= *alpha;
        *green *= *alpha;
        *blue *= *alpha;
    }

    let mut resized = image::imageops::resize(&pixels, width, height, FilterType::Lanczos3);
    if soft_bottom && height > 1 {
        soften_bottom(&mut resized);
    }
    RgbaImage::from_fn(width, height, |x, y| {
        let [red, green, blue, alpha] = resized.get_pixel(x, y).0;
        let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u8;
        let opacity = byte(alpha);
        if opacity == 0 {
            return Rgba([0; 4]);
        }
        Rgba([
            byte(blue / alpha),
            byte(green / alpha),
            byte(red / alpha),
            opacity,
        ])
    })
}

pub(crate) fn thumbnail(source: ImageSource, radius: AbsoluteLength) -> Div {
    thumbnail_with_fit(source, radius, ObjectFit::Cover, false)
}

pub(crate) fn pack_thumbnail(image: Arc<RenderImage>) -> Div {
    thumbnail_with_fit(image.into(), gpui::px(0.).into(), ObjectFit::Contain, false)
}

pub(crate) fn sidebar_artwork(source: ImageSource, radius: AbsoluteLength) -> Div {
    thumbnail_with_fit(source, radius, ObjectFit::Cover, true)
}

fn thumbnail_with_fit(
    source: ImageSource,
    radius: AbsoluteLength,
    fit: ObjectFit,
    soft_bottom: bool,
) -> Div {
    let origin = match &source {
        ImageSource::Render(image) => ThumbnailOrigin::Pack {
            image: image.clone(),
            contain: matches!(fit, ObjectFit::Contain),
        },
        ImageSource::Resource(Resource::Embedded(name)) if name.as_ref() == INSTANCE_GRASS => {
            ThumbnailOrigin::Embedded(INSTANCE_GRASS)
        }
        ImageSource::Resource(Resource::Embedded(name)) if soft_bottom => {
            let Some((key, _, _)) = super::GRADIENTS
                .iter()
                .find(|(key, _, _)| name.strip_prefix("instances/") == Some(*key))
            else {
                return div().child(rounded_icon(source, radius).size_full());
            };
            ThumbnailOrigin::Embedded(key)
        }
        ImageSource::Resource(Resource::Path(path))
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png")) =>
        {
            let Ok(metadata) = path.symlink_metadata() else {
                return div().child(rounded_icon(source, radius).size_full());
            };
            ThumbnailOrigin::File {
                path: Arc::new(path.to_path_buf()),
                modified: metadata.modified().ok(),
                bytes: metadata.len(),
            }
        }
        _ => return div().child(rounded_icon(source, radius).size_full()),
    };
    let key = ThumbnailKey {
        origin,
        width: 0,
        height: 0,
        soft_bottom,
    };
    let dimensions = Arc::new(Mutex::new((0, 0)));
    let paint_dimensions = dimensions.clone();
    let fallback = source;
    let source = ImageSource::from(move |window: &mut gpui::Window, cx: &mut App| {
        let (width, height) = *paint_dimensions.lock().expect("thumbnail dimensions");
        if (1..=MAX_THUMBNAIL_SIDE).contains(&width) && (1..=MAX_THUMBNAIL_SIDE).contains(&height) {
            let key = ThumbnailKey {
                width,
                height,
                ..key.clone()
            };
            if let Some(old_key) = cx.default_global::<ThumbnailSizes>().touch(&key) {
                cx.remove_asset::<InstanceThumbnail>(&old_key);
            }
            if let Some(Some(image)) = window.use_asset::<InstanceThumbnail>(&key, cx) {
                return Some(Ok(image));
            }
        }
        match &fallback {
            ImageSource::Render(image) => Some(Ok(image.clone())),
            ImageSource::Resource(resource) => window.use_asset::<ImgResourceLoader>(resource, cx),
            _ => None,
        }
    });

    div()
        .on_children_prepainted(move |bounds, window, _| {
            if let Some(bounds) = bounds.first() {
                let snap = |value| {
                    let physical = f32::from(value) * window.scale_factor();
                    (physical.abs() - 0.5).ceil().copysign(physical)
                };
                *dimensions.lock().expect("thumbnail dimensions") = (
                    (snap(bounds.right()) - snap(bounds.left())) as u32,
                    (snap(bounds.bottom()) - snap(bounds.top())) as u32,
                );
            }
        })
        .child(rounded_icon(source, radius).object_fit(fit).size_full())
}

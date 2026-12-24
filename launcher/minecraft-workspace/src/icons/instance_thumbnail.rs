use std::{
    collections::{BTreeMap, VecDeque},
    fs::File,
    io::BufReader,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::SystemTime,
};

use gpui::{
    AbsoluteLength, App, Asset, Div, Global, ImageSource, ImgResourceLoader, RenderImage, Resource,
    div, prelude::*,
};
use image::{DynamicImage, Frame, ImageReader, Limits, Rgba, RgbaImage, imageops::FilterType};

use super::rounded_icon;

const MAX_ICON_BYTES: u64 = 16 * 1024 * 1024;
const MAX_THUMBNAIL_SIDE: u32 = 512;
const MAX_SIZES_PER_FILE: usize = 8;

#[derive(Clone, PartialEq, Eq, Hash)]
struct ThumbnailKey {
    path: Arc<PathBuf>,
    modified: Option<SystemTime>,
    bytes: u64,
    width: u32,
    height: u32,
}

#[derive(Default)]
struct ThumbnailSizes(BTreeMap<Arc<PathBuf>, VecDeque<ThumbnailKey>>);

impl Global for ThumbnailSizes {}

impl ThumbnailSizes {
    fn touch(&mut self, key: &ThumbnailKey) -> Option<ThumbnailKey> {
        let sizes = self.0.entry(key.path.clone()).or_default();
        if let Some(index) = sizes.iter().position(|existing| existing == key) {
            sizes.remove(index);
        }
        sizes.push_back(key.clone());
        if sizes.len() > MAX_SIZES_PER_FILE {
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
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(key.path.as_ref())
        .ok()?;
    let info = file.metadata().ok()?;
    if !info.is_file() || info.len() != key.bytes || info.len() > MAX_ICON_BYTES {
        return None;
    }

    let mut reader = ImageReader::with_format(BufReader::new(file), image::ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(MAX_ICON_BYTES);
    reader.limits(limits);

    let thumbnail = resize_bgra(reader.decode().ok()?, key.width, key.height);
    Some(Arc::new(RenderImage::new([Frame::new(thumbnail)])))
}

fn resize_bgra(image: DynamicImage, width: u32, height: u32) -> RgbaImage {
    let source_width = image.width();
    let source_height = image.height();
    let crop_size = source_width.min(source_height);
    let mut pixels = image
        .crop_imm(
            (source_width - crop_size) / 2,
            (source_height - crop_size) / 2,
            crop_size,
            crop_size,
        )
        .into_rgba32f();
    for Rgba([red, green, blue, alpha]) in pixels.pixels_mut() {
        *red *= *alpha;
        *green *= *alpha;
        *blue *= *alpha;
    }

    let resized = image::imageops::resize(&pixels, width, height, FilterType::Lanczos3);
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

pub(super) fn thumbnail(source: ImageSource, radius: AbsoluteLength) -> Div {
    let ImageSource::Resource(resource @ Resource::Path(path)) = &source else {
        return div().child(rounded_icon(source, radius).size_full());
    };
    if path
        .extension()
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("png"))
    {
        return div().child(rounded_icon(source, radius).size_full());
    }
    let Ok(metadata) = path.symlink_metadata() else {
        return div().child(rounded_icon(source, radius).size_full());
    };

    let key = ThumbnailKey {
        path: Arc::new(path.to_path_buf()),
        modified: metadata.modified().ok(),
        bytes: metadata.len(),
        width: 0,
        height: 0,
    };
    let dimensions = Arc::new(Mutex::new((0, 0)));
    let paint_dimensions = dimensions.clone();
    let resource = resource.clone();
    let source = ImageSource::Custom(Arc::new(move |window, cx| {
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
        window.use_asset::<ImgResourceLoader>(&resource, cx)
    }));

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
        .child(rounded_icon(source, radius).size_full())
}

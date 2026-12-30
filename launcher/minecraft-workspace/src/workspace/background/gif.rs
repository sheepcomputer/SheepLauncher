use gpui::RenderImage;
use image::{
    AnimationDecoder, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, codecs::gif::GifDecoder,
};
use std::{
    fs,
    io::{self, Cursor, Read},
    path::Path,
    sync::Arc,
    time::Duration,
};

const MAX_FILE: u64 = 32 * 1024 * 1024;
const MAX_PIXELS: usize = 32 * 1024 * 1024;

pub(super) struct Gif {
    frames: Vec<Arc<RenderImage>>,
    ends: Vec<Duration>,
}

impl Gif {
    pub(super) fn read(path: &Path) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(MAX_FILE + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(io::Error::other("Choose a GIF smaller than 32 MB."));
        }
        Ok(bytes)
    }

    pub(super) fn decode(bytes: &[u8]) -> io::Result<Self> {
        let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(io::Error::other)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        decoder.set_limits(limits).map_err(io::Error::other)?;
        let mut frames = Vec::new();
        let mut ends = Vec::new();
        let mut elapsed = Duration::ZERO;
        let mut pixels = 0;
        for frame in decoder.into_frames() {
            let mut frame = frame.map_err(io::Error::other)?;
            pixels += frame.buffer().len() / 4;
            if pixels > MAX_PIXELS || frames.len() >= 1000 {
                return Err(io::Error::other("This GIF has too many frames or pixels."));
            }
            let delay = Duration::from(frame.delay());
            elapsed += if delay < Duration::from_millis(20) {
                Duration::from_millis(100)
            } else {
                delay
            };
            for pixel in frame.buffer_mut().pixels_mut() {
                pixel.0.swap(0, 2);
            }
            frames.push(Arc::new(RenderImage::new([frame])));
            ends.push(elapsed);
        }
        if frames.is_empty() {
            return Err(io::Error::other("This GIF has no frames."));
        }
        Ok(Self { frames, ends })
    }

    pub(super) fn index(&self, elapsed: Duration) -> usize {
        let time = elapsed.as_nanos() % self.ends.last().unwrap().as_nanos();
        self.ends.partition_point(|end| end.as_nanos() <= time)
    }

    pub(super) fn frame(&self, index: usize) -> Arc<RenderImage> {
        self.frames[index].clone()
    }

    pub(super) fn animated(&self) -> bool {
        self.frames.len() > 1
    }

    pub(super) fn remaining(&self, elapsed: Duration) -> Duration {
        let index = self.index(elapsed);
        let cycle = self.ends.last().unwrap().as_nanos();
        self.ends[index].saturating_sub(Duration::from_nanos((elapsed.as_nanos() % cycle) as u64))
    }

    pub(super) fn png(&self, index: usize) -> io::Result<Vec<u8>> {
        let frame = &self.frames[index];
        let size = frame.size(0);
        let mut rgba = frame.as_bytes(0).unwrap().to_vec();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                &rgba,
                u32::from(size.width),
                u32::from(size.height),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(io::Error::other)?;
        Ok(png)
    }
}

pub(super) fn import(file: &Path) -> io::Result<(Vec<u8>, Option<Arc<Gif>>)> {
    let reader = ImageReader::open(file)?.with_guessed_format()?;
    if reader.format() == Some(ImageFormat::Gif) {
        let bytes = Gif::read(file)?;
        let gif = Arc::new(Gif::decode(&bytes)?);
        return Ok((bytes, Some(gif)));
    }
    let image = reader.decode().map_err(io::Error::other)?.resize(
        2048,
        2048,
        image::imageops::FilterType::Lanczos3,
    );
    let mut data = Cursor::new(Vec::new());
    image
        .write_to(&mut data, ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok((data.into_inner(), None))
}

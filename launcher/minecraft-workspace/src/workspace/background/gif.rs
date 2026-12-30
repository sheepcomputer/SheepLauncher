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

pub(super) fn save(path: &Path, bytes: &[u8], poster: &[u8]) -> io::Result<()> {
    let stage = tempfile::tempdir_in(path.parent().unwrap())?;
    let next = stage.path().join("next.gif");
    let png = stage.path().join("poster.png");
    let previous = stage.path().join("previous.gif");
    fs::write(&next, bytes)?;
    fs::write(&png, poster)?;
    let replacing = match fs::hard_link(path, &previous) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
    };
    fs::rename(next, path)?;
    if let Err(error) = fs::rename(png, path.with_extension("png")) {
        if replacing {
            if let Err(restore) = fs::rename(previous, path) {
                let _ = stage.keep();
                return Err(restore);
            }
        } else {
            fs::remove_file(path)?;
        }
        return Err(error);
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Delay, Frame, Rgba, RgbaImage, codecs::gif::GifEncoder};

    fn encoded(delays: &[u32]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let frames = delays.iter().enumerate().map(|(i, &delay)| {
            let pixel = if i % 2 == 0 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            };
            Frame::from_parts(
                RgbaImage::from_pixel(1, 1, Rgba(pixel)),
                0,
                0,
                Delay::from_numer_denom_ms(delay, 1),
            )
        });
        GifEncoder::new(&mut bytes).encode_frames(frames).unwrap();
        bytes
    }

    #[test]
    fn playback_respects_frame_boundaries_loops_and_poster_colors() {
        let gif = Gif::decode(&encoded(&[340, 460])).unwrap();
        assert!(gif.animated());
        for (ms, frame, remaining) in [
            (0, 0, 340),
            (339, 0, 1),
            (340, 1, 460),
            (799, 1, 1),
            (800, 0, 340),
            (1940, 1, 460),
        ] {
            let time = Duration::from_millis(ms);
            assert_eq!(gif.index(time), frame);
            assert_eq!(gif.remaining(time), Duration::from_millis(remaining));
        }
        for (index, color) in [[255, 0, 0, 255], [0, 0, 255, 255]].into_iter().enumerate() {
            let image = image::load_from_memory(&gif.png(index).unwrap())
                .unwrap()
                .into_rgba8();
            assert_eq!(image.get_pixel(0, 0).0, color);
        }
    }

    #[test]
    fn still_gifs_and_tiny_delays_do_not_create_a_busy_timer() {
        let still = Gif::decode(&encoded(&[0])).unwrap();
        assert!(!still.animated());
        assert_eq!(still.index(Duration::MAX), 0);
        let gif = Gif::decode(&encoded(&[10, 20])).unwrap();
        assert_eq!(gif.remaining(Duration::ZERO), Duration::from_millis(100));
        assert_eq!(
            gif.remaining(Duration::from_millis(100)),
            Duration::from_millis(20)
        );
    }

    #[test]
    fn rejects_broken_and_excessive_gifs() {
        assert!(Gif::decode(b"GIF89a").is_err());
        let mut oversized = encoded(&[100]);
        oversized[6..8].copy_from_slice(&4097u16.to_le_bytes());
        assert!(Gif::decode(&oversized).is_err());
        assert!(Gif::decode(&encoded(&[100; 1001])).is_err());
    }

    #[test]
    fn failed_poster_replacement_preserves_the_previous_gif() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("background.gif");
        let poster = source.with_extension("png");
        fs::create_dir(&poster).unwrap();
        assert!(save(&source, b"new", b"poster").is_err());
        assert!(!source.exists());
        fs::write(&source, b"previous").unwrap();
        assert!(save(&source, b"new", b"poster").is_err());
        assert_eq!(fs::read(&source).unwrap(), b"previous");
        fs::remove_dir(&poster).unwrap();
        save(&source, b"new", b"poster").unwrap();
        assert_eq!(fs::read(&source).unwrap(), b"new");
        assert_eq!(fs::read(poster).unwrap(), b"poster");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}

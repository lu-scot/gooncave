//! Android WebView can play a small GIF directly, without running a video encoder.
use super::{thumb_tallest, ANIMATED_THUMB_MAX_FRAMES, THUMB_BOX};
use image::{
    codecs::gif::{GifDecoder, GifEncoder, Repeat},
    imageops, AnimationDecoder, Frame, ImageDecoder,
};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Write},
    path::Path,
    time::{Duration, Instant},
};

pub(super) fn encode(path: &Path, target: &Path, crop: bool) -> image::ImageResult<()> {
    let mut gif = GifDecoder::new(BufReader::new(File::open(path)?))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 * 1024 * 1024);
    gif.set_limits(limits)?;
    let mut output = BufWriter::new(File::create_new(target)?);
    let mut encoder = GifEncoder::new_with_speed(&mut output, 30);
    encoder.set_repeat(Repeat::Infinite)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut elapsed = Duration::ZERO;
    for frame in gif.into_frames().take(ANIMATED_THUMB_MAX_FRAMES as usize) {
        let frame = frame?;
        let delay = frame.delay();
        let pixels = frame.into_buffer();
        let height = if crop {
            pixels.height().min(pixels.width() * 2)
        } else {
            pixels.height()
        };
        let longest = pixels.width().max(height);
        let edge = longest.min(if crop { thumb_tallest() } else { THUMB_BOX });
        let scale = |n: u32| (n * edge / longest).max(1);
        let view = imageops::crop_imm(&pixels, 0, 0, pixels.width(), height);
        // Nearest preserves the source palette so scaling doesn't force expensive re-quantization.
        let small = imageops::resize(
            &*view,
            scale(pixels.width()),
            scale(height),
            imageops::FilterType::Nearest,
        );
        encoder.encode_frame(Frame::from_parts(small, 0, 0, delay))?;
        let duration = Duration::from(delay);
        elapsed += if duration < Duration::from_millis(20) {
            Duration::from_millis(100)
        } else {
            duration
        };
        if elapsed >= Duration::from_secs(8) || Instant::now() >= deadline {
            break;
        }
    }
    drop(encoder);
    if elapsed.is_zero() {
        return Err(std::io::Error::other("No GIF frames could be decoded").into());
    }
    output.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Delay, Rgba, RgbaImage};

    #[test]
    fn keeps_motion_and_timing_and_limits_strip_previews() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.gif");
        let mut writer = GifEncoder::new(File::create(&path).unwrap());
        for red in [0, 255, 0, 255] {
            let frame = RgbaImage::from_pixel(100, 1000, Rgba([red, 0, 0, 255]));
            writer
                .encode_frame(Frame::from_parts(
                    frame,
                    0,
                    0,
                    Delay::from_numer_denom_ms(4000, 1),
                ))
                .unwrap();
        }
        drop(writer);
        for (crop, size) in [(true, (100, 200)), (false, (40, 400))] {
            let output = dir.path().join(format!("{crop}.gif"));
            encode(&path, &output, crop).unwrap();
            let gif = GifDecoder::new(BufReader::new(File::open(output).unwrap())).unwrap();
            assert_eq!(gif.dimensions(), size);
            let frames = gif.into_frames().collect_frames().unwrap();
            assert_eq!(frames.len(), 2);
            assert_eq!(Duration::from(frames[0].delay()), Duration::from_secs(4));
            assert_eq!(frames[0].buffer()[(0, 0)][0], 0);
            assert_eq!(frames[1].buffer()[(0, 0)][0], 255);
        }
    }
}

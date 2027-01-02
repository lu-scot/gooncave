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

const DECODE_BUDGET: Duration = Duration::from_secs(20);

fn decoder(path: &Path) -> image::ImageResult<GifDecoder<BufReader<File>>> {
    let mut gif = GifDecoder::new(BufReader::new(File::open(path)?))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 * 1024 * 1024);
    gif.set_limits(limits)?;
    Ok(gif)
}

pub(crate) fn same_animation(original: &Path, copy: &Path) -> image::ImageResult<bool> {
    let deadline = Instant::now() + DECODE_BUDGET;
    let size = crate::duplicates::Options::default().sample_size;
    let (a, b) = (decoder(original)?, decoder(copy)?);
    let ((w, h), (x, y)) = (a.dimensions(), b.dimensions());
    use image::metadata::LoopCount;
    let loops = |count| match count {
        LoopCount::Infinite => None,
        LoopCount::Finite(n) => Some(n),
    };
    if w * y != h * x || loops(a.loop_count()) != loops(b.loop_count()) {
        return Ok(false);
    }
    let mut left = a.into_frames();
    let mut right = b.into_frames();
    let mut seen = false;
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ok(seen),
            (Some(a), Some(b)) => {
                let (a, b) = (a?, b?);
                if Instant::now() >= deadline || a.delay() != b.delay() {
                    return Ok(false);
                }
                let sample = |f: Frame| {
                    imageops::resize(f.buffer(), size, size, imageops::FilterType::Triangle)
                };
                let (a, b) = (sample(a), sample(b));
                for channel in 0..4 {
                    let values = |img: &image::RgbaImage| {
                        img.pixels().map(|p| p[channel]).collect::<Vec<_>>()
                    };
                    if !crate::gallery_matches::same_picture(&values(&a), &values(&b)) {
                        return Ok(false);
                    }
                }
                seen = true;
            }
            _ => return Ok(false),
        }
    }
}

pub(super) fn encode(path: &Path, target: &Path, crop: bool) -> image::ImageResult<()> {
    let gif = decoder(path)?;
    let mut output = BufWriter::new(File::create_new(target)?);
    let mut encoder = GifEncoder::new_with_speed(&mut output, 30);
    encoder.set_repeat(Repeat::Infinite)?;
    let deadline = Instant::now() + DECODE_BUDGET;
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
    fn compares_more_than_the_first_frame() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, edge, colors: &[u8], delay| {
            let path = dir.path().join(name);
            let mut writer = GifEncoder::new(File::create(&path).unwrap());
            if name == "repeat" {
                writer.set_repeat(Repeat::Finite(2)).unwrap();
            }
            for &red in colors {
                writer
                    .encode_frame(Frame::from_parts(
                        RgbaImage::from_pixel(
                            edge,
                            if name == "stretch" { edge * 2 } else { edge },
                            Rgba([red, 0, 0, 255]),
                        ),
                        0,
                        0,
                        Delay::from_numer_denom_ms(delay, 1),
                    ))
                    .unwrap();
            }
            path
        };
        let original = write("original", 8, &[0, 255], 100);
        assert!(same_animation(&original, &write("larger", 16, &[0, 255], 100)).unwrap());
        assert!(!same_animation(&original, &write("different", 16, &[0, 5], 100)).unwrap());
        assert!(!same_animation(&original, &write("short", 16, &[0], 100)).unwrap());
        assert!(!same_animation(&original, &write("slow", 16, &[0, 255], 200)).unwrap());
        for name in ["stretch", "repeat"] {
            assert!(!same_animation(&original, &write(name, 16, &[0, 255], 100)).unwrap());
        }
        let bad = dir.path().join("broken");
        std::fs::write(&bad, b"GIF89a").unwrap();
        assert!(same_animation(&original, &bad).is_err());
    }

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

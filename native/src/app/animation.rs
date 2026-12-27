use image::{
    codecs::{gif::GifDecoder, webp::WebPDecoder},
    metadata::LoopCount,
    AnimationDecoder, Frames, ImageDecoder, ImageFormat, ImageReader,
};
use makepad_widgets::image_cache::ImageBuffer;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub struct Frame {
    pub pixels: ImageBuffer,
    pub delay: Duration,
}

pub struct Animation {
    path: PathBuf,
    frames: Frames<'static>,
    remaining: Option<u32>,
    count: usize,
}

impl Animation {
    pub fn open(path: &Path) -> Result<Option<Self>, String> {
        let reader = ImageReader::open(path)
            .map_err(|e| e.to_string())?
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        let (frames, loops) = match reader.format() {
            Some(ImageFormat::Gif) => {
                let mut decoder =
                    GifDecoder::new(reader.into_inner()).map_err(|e| e.to_string())?;
                decoder
                    .set_limits(image::Limits::default())
                    .map_err(|e| e.to_string())?;
                let loops = decoder.loop_count();
                (decoder.into_frames(), loops)
            }
            Some(ImageFormat::WebP) => {
                let mut decoder =
                    WebPDecoder::new(reader.into_inner()).map_err(|e| e.to_string())?;
                if !decoder.has_animation() {
                    return Ok(None);
                }
                decoder
                    .set_limits(image::Limits::default())
                    .map_err(|e| e.to_string())?;
                let loops = decoder.loop_count();
                (decoder.into_frames(), loops)
            }
            _ => return Ok(None),
        };
        let remaining = match loops {
            LoopCount::Infinite => None,
            LoopCount::Finite(n) => Some(n.get() - 1),
        };
        Ok(Some(Self {
            path: path.to_owned(),
            frames,
            remaining,
            count: 0,
        }))
    }

    pub fn advance(&mut self) -> Result<Option<Frame>, String> {
        let next = match self.frames.next() {
            Some(frame) => frame,
            None if self.count == 0 => return Err("Animation has no frames".into()),
            None if self.count == 1 || self.remaining == Some(0) => return Ok(None),
            None => {
                let Some(restart) = Self::open(&self.path)? else {
                    return Err("Animation changed during playback".into());
                };
                self.remaining = self.remaining.map(|n| n - 1);
                self.frames = restart.frames;
                self.count = 0;
                self.frames.next().ok_or("Animation has no frames")?
            }
        };
        let frame = next.map_err(|e| e.to_string())?;
        self.count += 1;
        let delay = Duration::from(frame.delay());
        // Browsers treat zero and one-centisecond GIF delays as a tenth of a second.
        let delay = if delay <= Duration::from_millis(10) {
            Duration::from_millis(100)
        } else {
            delay
        };
        let rgba = frame.into_buffer();
        let pixels = ImageBuffer::new(&rgba, rgba.width() as usize, rgba.height() as usize)
            .map_err(|e| format!("{e:?}"))?;
        Ok(Some(Frame { pixels, delay }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{
        codecs::gif::{GifEncoder, Repeat},
        Delay, Rgba, RgbaImage,
    };
    #[test]
    fn streams_in_order_with_timing_and_restarts_at_first_frame() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("motion.gif");
        {
            let mut writer = GifEncoder::new(std::fs::File::create(&path).unwrap());
            writer.set_repeat(Repeat::Infinite).unwrap();
            for (red, ms) in [(255, 80), (0, 150)] {
                let rgba = RgbaImage::from_pixel(4, 4, Rgba([red, 0, 0, 255]));
                writer
                    .encode_frame(image::Frame::from_parts(
                        rgba,
                        0,
                        0,
                        Delay::from_numer_denom_ms(ms, 1),
                    ))
                    .unwrap();
            }
        }
        let mut animation = Animation::open(&path).unwrap().unwrap();
        let first = animation.advance().unwrap().unwrap();
        let second = animation.advance().unwrap().unwrap();
        assert_ne!(first.pixels.data, second.pixels.data);
        assert_eq!(first.delay, Duration::from_millis(80));
        assert_eq!(second.delay, Duration::from_millis(150));
        assert_eq!(
            animation.advance().unwrap().unwrap().pixels.data,
            first.pixels.data
        );
    }
    #[test]
    fn a_single_frame_gif_stops_and_a_still_webp_uses_the_still_decoder() {
        let dir = tempfile::tempdir().unwrap();
        for ext in ["gif", "webp"] {
            let path = dir.path().join(format!("still.{ext}"));
            RgbaImage::new(4, 4).save(&path).unwrap();
            let animation = Animation::open(&path).unwrap();
            if ext == "gif" {
                let mut animation = animation.unwrap();
                assert!(animation.advance().unwrap().is_some());
                assert!(animation.advance().unwrap().is_none());
            } else {
                assert!(animation.is_none());
            }
        }
    }
}

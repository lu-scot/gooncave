use image::{DynamicImage, ImageDecoder, ImageReader};
use std::path::Path;

fn decoder(path: &Path) -> Result<impl ImageDecoder, String> {
    let mut reader = ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits.clone());
    let decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    limits
        .reserve(decoder.total_bytes())
        .map_err(|e| e.to_string())?;
    Ok(decoder)
}

pub(super) fn read(path: &Path) -> Result<DynamicImage, String> {
    let mut decoder = decoder(path)?;
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(orientation);
    Ok(image)
}

#[cfg(any(target_os = "android", test))]
pub(super) struct Pictures;

#[cfg(any(target_os = "android", test))]
use gooncave_core::media::{MediaKind, Probe};

#[cfg(any(target_os = "android", test))]
impl gooncave_core::decoder::Decoder for Pictures {
    fn probe(&self, path: &Path, kind: MediaKind) -> Result<Probe, String> {
        use image::metadata::Orientation::*;
        if matches!(kind, MediaKind::Video) {
            #[cfg(target_os = "android")]
            return super::android_runtime::probe(path);
            #[cfg(not(target_os = "android"))]
            return Err("Video metadata unavailable".into());
        }
        let mut reader = decoder(path)?;
        let (w, h) = reader.dimensions();
        let (width, height) = match reader.orientation().map_err(|e| e.to_string())? {
            Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH => (h, w),
            _ => (w, h),
        };
        Ok(Probe {
            width: Some(width.into()),
            height: Some(height.into()),
            duration_ms: None,
            audio: false,
        })
    }

    fn frame(
        &self,
        path: &Path,
        kind: MediaKind,
        _seek: Option<f64>,
        max: u32,
    ) -> Result<image::RgbImage, String> {
        if matches!(kind, MediaKind::Video) {
            #[cfg(target_os = "android")]
            return super::android_runtime::frame(path, _seek.unwrap_or_default(), max);
            #[cfg(not(target_os = "android"))]
            return Err("Video preview unavailable".into());
        }
        let image = read(path)?;
        if image.width().max(image.height()) <= max {
            return Ok(image.into_rgb8());
        }
        Ok(image.thumbnail(max, max).into_rgb8())
    }

    #[cfg(target_os = "android")]
    fn sound(&self, path: &Path, start: f64, seconds: f64, rate: u32) -> Result<Vec<i16>, String> {
        super::android_runtime::sound(path, start, seconds, rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gooncave_core::decoder::Decoder;

    #[test]
    fn rejects_large_canvas_before_reading_pixels() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("photo.jpg");
        image::RgbImage::new(1, 1).save(&path).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        let start = bytes.windows(2).position(|w| w == [0xff, 0xc0]).unwrap() + 5;
        bytes[start..start + 4].copy_from_slice(&[0x40, 0, 0x40, 0]);
        std::fs::write(&path, bytes).unwrap();
        assert!(decoder(&path).is_err());
    }

    #[test]
    fn local_frames_preserve_aspect_and_never_enlarge() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("photo.png");
        image::RgbImage::new(72, 36).save(&path).unwrap();
        let info = Pictures.probe(&path, MediaKind::Image).unwrap();
        assert_eq!((info.width, info.height), (Some(72), Some(36)));
        for (limit, size) in [(12, (12, 6)), (100, (72, 36))] {
            assert_eq!(
                Pictures
                    .frame(&path, MediaKind::Image, None, limit)
                    .unwrap()
                    .dimensions(),
                size
            );
        }
        assert!(Pictures.frame(&path, MediaKind::Video, None, 20).is_err());
        std::fs::write(&path, b"truncated").unwrap();
        assert!(Pictures.probe(&path, MediaKind::Image).is_err());
    }
}

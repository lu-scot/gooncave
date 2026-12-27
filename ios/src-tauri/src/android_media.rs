use gooncave_core::media::Probe;
use image::RgbImage;

fn probe(values: &[i32]) -> Result<Probe, String> {
    match values {
        &[w, h, duration, audio @ (0 | 1)] if w > 0 && h > 0 && duration >= 0 => Ok(Probe {
            width: Some(w.into()),
            height: Some(h.into()),
            duration_ms: (duration > 0).then_some(duration.into()),
            audio: audio == 1,
        }),
        _ => Err("Invalid Android media metadata".into()),
    }
}

fn frame(values: &[i32], max: u32) -> Result<RgbImage, String> {
    if let &[w, h, ref pixels @ ..] = values {
        if w > 0
            && h > 0
            && w.max(h) as u32 <= max
            && (w as usize).checked_mul(h as usize) == Some(pixels.len())
        {
            let rgb = pixels
                .iter()
                .flat_map(|pixel| {
                    let [_, r, g, b] = pixel.to_be_bytes();
                    [r, g, b]
                })
                .collect();
            return RgbImage::from_raw(w as u32, h as u32, rgb)
                .ok_or_else(|| "Invalid Android pixel buffer".into());
        }
    }
    Err("Invalid Android frame dimensions".into())
}

#[cfg(target_os = "android")]
pub use bridge::{load, Native};

#[cfg(target_os = "android")]
mod bridge {
    use super::*;
    use gooncave_core::{decoder::Decoder, media::MediaKind};
    use jni::{
        jni_sig, jni_str,
        objects::{Global, JClass, JClassLoader, JIntArray, JObject, JShortArray, JValue},
        Env, JavaVM,
    };
    use std::path::Path;

    pub struct Native {
        pub vm: JavaVM,
        pub class: Global<JClass<'static>>,
    }

    pub fn load(env: &mut Env, app: &JObject) -> jni::errors::Result<Global<JClass<'static>>> {
        let loader = env
            .call_method(
                app,
                jni_str!("getClassLoader"),
                jni_sig!(() -> JClassLoader),
                &[],
            )?
            .l()?;
        let loader = env.cast_local::<JClassLoader>(loader)?;
        let name = env.new_string("app.gooncave.android.Media")?;
        let class = loader.load_class(env, name)?;
        env.new_global_ref(class)
    }

    impl Native {
        fn read(
            &self,
            path: &Path,
            kind: MediaKind,
            seek: f64,
            max: i32,
        ) -> Result<Vec<i32>, String> {
            let path = path.to_str().ok_or("Invalid Android file path")?;
            self.vm
                .attach_current_thread_for_scope(|env| -> jni::errors::Result<_> {
                    let name = env.new_string(path)?;
                    let result = env.call_static_method(
                        &*self.class,
                        jni_str!("read"),
                        jni_sig!((java.lang.String, boolean, long, int) -> int[]),
                        &[
                            JValue::from(&name),
                            JValue::Bool(matches!(kind, MediaKind::Video)),
                            JValue::Long((seek * 1_000_000.0) as i64),
                            JValue::Int(max),
                        ],
                    );
                    if result.is_err() {
                        env.exception_clear();
                    }
                    let array = env.cast_local::<JIntArray>(result?.l()?)?;
                    let mut values = vec![0; array.len(env)?];
                    array.get_region(env, 0, &mut values)?;
                    Ok(values)
                })
                .map_err(|error| format!("Android could not decode the file: {error}"))
        }
    }

    impl Decoder for Native {
        fn sound(
            &self,
            path: &Path,
            start: f64,
            seconds: f64,
            rate: u32,
        ) -> Result<Vec<i16>, String> {
            let path = path.to_str().ok_or("Invalid Android file path")?;
            self.vm
                .attach_current_thread_for_scope(|env| -> jni::errors::Result<_> {
                    let name = env.new_string(path)?;
                    let result = env.call_static_method(
                        &*self.class,
                        jni_str!("sound"),
                        jni_sig!((java.lang.String, long, long, int) -> short[]),
                        &[
                            JValue::from(&name),
                            JValue::Long((start * 1e6) as i64),
                            JValue::Long((seconds * 1e6) as i64),
                            JValue::Int(rate as i32),
                        ],
                    );
                    if result.is_err() {
                        env.exception_clear();
                    }
                    let array = env.cast_local::<JShortArray>(result?.l()?)?;
                    let mut values = vec![0; array.len(env)?];
                    array.get_region(env, 0, &mut values)?;
                    Ok(values)
                })
                .map_err(|error| format!("Android could not read audio: {error}"))
        }

        fn probe(&self, path: &Path, kind: MediaKind) -> Result<Probe, String> {
            probe(&self.read(path, kind, 0.0, 0)?)
        }
        fn frame(
            &self,
            path: &Path,
            kind: MediaKind,
            seek: Option<f64>,
            max: u32,
        ) -> Result<RgbImage, String> {
            let limit = i32::try_from(max).map_err(|_| "Frame size exceeds Android limits")?;
            frame(
                &self.read(path, kind, seek.unwrap_or_default(), limit)?,
                max,
            )
        }
    }
}

#[test]
fn reads_android_metadata_and_rejects_bad_dimensions() {
    let video = probe(&[1080, 1920, 5200, 1]).unwrap();
    assert_eq!(
        (video.width, video.height, video.duration_ms, video.audio),
        (Some(1080), Some(1920), Some(5200), true)
    );
    assert!(probe(&[0, 20, 0, 0]).is_err());
    assert_eq!(probe(&[20, 30, 0, 0]).unwrap().duration_ms, None);
}

#[test]
fn converts_argb_without_trusting_the_frame_size() {
    assert_eq!(frame(&[1, 1, -65536], 1).unwrap().as_raw(), &[255, 0, 0]);
    assert!(frame(&[1, 2, 0], 2).is_err());
    assert!(frame(&[2, 1, 0, 0], 1).is_err());
}

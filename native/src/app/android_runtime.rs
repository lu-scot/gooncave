use gooncave_core::media::Probe;
use image::{Rgb, RgbImage};
use jni::{
    errors::Result as JavaResult,
    jni_sig, jni_str,
    objects::{JObject, JString, JValue},
    Env, JavaVM,
};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static SHARED_FILES_READY: AtomicBool = AtomicBool::new(false);

#[no_mangle]
pub extern "system" fn Java_app_gooncave_nativepreview_MakepadApp_sharedFilesReady(
    _: jni::EnvUnowned,
    _: jni::objects::JClass,
) {
    SHARED_FILES_READY.store(true, Ordering::Release);
    makepad_widgets::makepad_platform::thread::SignalToUI::set_ui_signal();
}

pub(super) fn take_shared_files_ready() -> bool {
    SHARED_FILES_READY.swap(false, Ordering::AcqRel)
}

#[no_mangle]
pub extern "system" fn Java_app_gooncave_nativepreview_MakepadApp_networkChanged(
    _: jni::EnvUnowned,
    _: jni::objects::JClass,
    unmetered: bool,
) {
    gooncave_core::background::network_changed(unmetered);
}

pub(super) fn vm() -> Result<JavaVM, String> {
    let ptr = makepad_android_state::get_java_vm();
    if ptr.is_null() {
        return Err("Android runtime unavailable".into());
    }
    // Makepad stores this process-wide JVM in JNI_OnLoad before starting the UI.
    Ok(unsafe { JavaVM::from_raw(ptr.cast()) })
}

pub(super) fn initialize_tls() -> Result<(), String> {
    vm()?
        .attach_current_thread_for_scope(|env| -> JavaResult<()> {
            let raw: jni::sys::jobject = makepad_android_state::get_activity().cast();
            if raw.is_null() {
                return Err(jni::errors::Error::WrongObjectType);
            }
            // The global activity belongs to Makepad. Give the verifier a local reference.
            let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
            let context = env
                .call_method(
                    &*activity,
                    jni_str!("getApplicationContext"),
                    jni_sig!("()Landroid/content/Context;"),
                    &[],
                )?
                .l()?;
            rustls_platform_verifier::android::init_with_env(env, context)
        })
        .map_err(|_| {
            "Could not initialize Android certificate verification. Restart the app.".to_owned()
        })
}

pub(super) fn credential(seal: bool, value: &str) -> Result<String, String> {
    vm()?
        .attach_current_thread_for_scope(|env| -> JavaResult<String> {
            let result = (|| {
                let raw: jni::sys::jobject = makepad_android_state::get_activity().cast();
                if raw.is_null() {
                    return Err(jni::errors::Error::WrongObjectType);
                }
                // The app class loader is available through Makepad's live activity.
                let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
                let value = env.new_string(value)?;
                let output = env
                    .call_method(
                        &*activity,
                        jni_str!("credential"),
                        jni_sig!("(ZLjava/lang/String;)Ljava/lang/String;"),
                        &[JValue::Bool(seal), (&value).into()],
                    )?
                    .l()?;
                env.cast_local::<JString>(output)?.try_to_string(env)
            })();
            if result.is_err() {
                env.exception_clear();
            }
            result
        })
        .map_err(|_| "Android Keystore unavailable. Unlock the device and retry.".to_owned())
}

fn read<T>(
    path: &Path,
    work: impl FnOnce(&mut Env, &JObject) -> JavaResult<T>,
) -> Result<T, String> {
    let path = path.to_str().ok_or("Invalid video path")?;
    let vm = vm()?;
    vm.attach_current_thread_for_scope(|env| -> JavaResult<T> {
        let reader = env.new_object(
            jni_str!("android/media/MediaMetadataRetriever"),
            jni_sig!("()V"),
            &[],
        )?;
        let result = (|| {
            let path = env.new_string(path)?;
            env.call_method(
                &reader,
                jni_str!("setDataSource"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::from(&path)],
            )?;
            work(env, &reader)
        })();
        if result.is_err() {
            env.exception_clear();
        }
        let release = env.call_method(&reader, jni_str!("release"), jni_sig!("()V"), &[]);
        if release.is_err() {
            env.exception_clear();
        }
        release?;
        result
    })
    .map_err(|e| format!("Cannot decode Android video: {e}"))
}

fn metadata(env: &mut Env, reader: &JObject, key: i32) -> JavaResult<String> {
    let value = env
        .call_method(
            reader,
            jni_str!("extractMetadata"),
            jni_sig!("(I)Ljava/lang/String;"),
            &[JValue::Int(key)],
        )?
        .l()?;
    if value.is_null() {
        return Ok(String::new());
    }
    env.cast_local::<JString>(value)?.try_to_string(env)
}

const WIDTH: i32 = 18;
const HEIGHT: i32 = 19;
const ROTATION: i32 = 24;
const DURATION: i32 = 9;
const HAS_AUDIO: i32 = 16;
const CLOSEST: i32 = 3;

pub(super) fn probe(path: &Path) -> Result<Probe, String> {
    let [width, height, rotation, duration, audio] = read(path, |env, reader| {
        Ok([
            metadata(env, reader, WIDTH)?,
            metadata(env, reader, HEIGHT)?,
            metadata(env, reader, ROTATION)?,
            metadata(env, reader, DURATION)?,
            metadata(env, reader, HAS_AUDIO)?,
        ])
    })?;
    let mut width = width.parse().ok().filter(|v| *v > 0);
    let mut height = height.parse().ok().filter(|v| *v > 0);
    if rotation.parse::<i32>().unwrap_or_default() % 180 != 0 {
        std::mem::swap(&mut width, &mut height);
    }
    Ok(Probe {
        width,
        height,
        duration_ms: duration.parse().ok().filter(|v| *v > 0),
        audio: audio == "yes",
    })
}

pub(super) fn frame(path: &Path, seek: f64, max: u32) -> Result<RgbImage, String> {
    let limit = i32::try_from(max).map_err(|_| "Frame too large")?;
    read(path, |env, reader| {
        let w = metadata(env, reader, WIDTH)?
            .parse::<i32>()
            .unwrap_or_default();
        let h = metadata(env, reader, HEIGHT)?
            .parse::<i32>()
            .unwrap_or_default();
        if w <= 0 || h <= 0 || limit <= 0 {
            return Ok(None);
        }
        let longest = i64::from(w.max(h));
        let scale = |v: i32| (i64::from(v) * longest.min(limit.into()) / longest).max(1) as i32;
        let bitmap = env
            .call_method(
                reader,
                jni_str!("getScaledFrameAtTime"),
                jni_sig!("(JIII)Landroid/graphics/Bitmap;"),
                &[
                    JValue::Long((seek * 1e6) as i64),
                    JValue::Int(CLOSEST),
                    JValue::Int(scale(w)),
                    JValue::Int(scale(h)),
                ],
            )?
            .l()?;
        if bitmap.is_null() {
            return Ok(None);
        }
        let width = env
            .call_method(&bitmap, jni_str!("getWidth"), jni_sig!("()I"), &[])?
            .i()?;
        let height = env
            .call_method(&bitmap, jni_str!("getHeight"), jni_sig!("()I"), &[])?
            .i()?;
        let Some(count) = width
            .checked_mul(height)
            .filter(|_| width > 0 && height > 0 && width.max(height) <= limit)
        else {
            return Ok(None);
        };
        let pixels = env.new_int_array(count as usize)?;
        env.call_method(
            &bitmap,
            jni_str!("getPixels"),
            jni_sig!("([IIIIIII)V"),
            &[
                JValue::from(&pixels),
                JValue::Int(0),
                JValue::Int(width),
                JValue::Int(0),
                JValue::Int(0),
                JValue::Int(width),
                JValue::Int(height),
            ],
        )?;
        env.call_method(&bitmap, jni_str!("recycle"), jni_sig!("()V"), &[])?;
        let mut data = vec![0i32; count as usize];
        pixels.get_region(env, 0, &mut data)?;
        Ok(Some(RgbImage::from_fn(
            width as u32,
            height as u32,
            |x, y| {
                let [_, r, g, b] = data[(y * width as u32 + x) as usize].to_be_bytes();
                Rgb([r, g, b])
            },
        )))
    })?
    .ok_or_else(|| "Invalid video frame".into())
}

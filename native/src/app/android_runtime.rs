use gooncave_core::media::Probe;
use image::{Rgb, RgbImage};
use jni::{
    errors::Result as JavaResult,
    jni_sig, jni_str,
    objects::{Global, JClass, JClassLoader, JObject, JShortArray, JString, JValue},
    Env, JavaVM,
};
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};

static SHARED_FILES_READY: AtomicBool = AtomicBool::new(false);
static ONLINE: AtomicBool = AtomicBool::new(true);

pub(super) fn online() -> bool {
    ONLINE.load(Ordering::Acquire)
}

#[no_mangle]
pub extern "system" fn Java_app_gooncave_nativepreview_SyncJob_networkAvailabilityChanged(
    _: jni::EnvUnowned,
    _: jni::objects::JClass,
    online: bool,
) {
    if ONLINE.swap(online, Ordering::AcqRel) != online {
        makepad_widgets::makepad_platform::thread::SignalToUI::set_ui_signal();
    }
}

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

pub(super) fn vm() -> Result<JavaVM, String> {
    let ptr = makepad_android_state::get_java_vm();
    if ptr.is_null() {
        return Err("Android runtime unavailable".into());
    }
    // Makepad stores this process-wide JVM in JNI_OnLoad before starting the UI.
    Ok(unsafe { JavaVM::from_raw(ptr.cast()) })
}

static CREDENTIAL_VAULT: OnceLock<Global<JClass<'static>>> = OnceLock::new();
static AUDIO_SAMPLES: OnceLock<Global<JClass<'static>>> = OnceLock::new();

pub(super) fn initialize(env: &mut Env, app: JObject) -> JavaResult<()> {
    static INITIALIZING: Mutex<()> = Mutex::new(());
    let _guard = INITIALIZING
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if CREDENTIAL_VAULT.get().is_some() {
        return Ok(());
    }
    let loader = env
        .call_method(
            &app,
            jni_str!("getClassLoader"),
            jni_sig!("()Ljava/lang/ClassLoader;"),
            &[],
        )?
        .l()?;
    let loader = env.cast_local::<JClassLoader>(loader)?;
    let vault_name = env.new_string("app.gooncave.android.CredentialVault")?;
    let vault = loader.load_class(env, vault_name)?;
    let vault = env.new_global_ref(vault)?;
    let audio_name = env.new_string("app.gooncave.android.AudioSamples")?;
    let audio = loader.load_class(env, audio_name)?;
    let audio = env.new_global_ref(audio)?;
    rustls_platform_verifier::android::init_with_env(env, app)?;
    AUDIO_SAMPLES
        .set(audio)
        .expect("Android audio reader registered twice under the initialization mutex");
    gooncave_core::credentials::register(credential);
    gooncave_core::decoder::register(Box::new(super::picture::Pictures));
    CREDENTIAL_VAULT
        .set(vault)
        .expect("Android credentials registered twice under the initialization mutex");
    Ok(())
}

pub(super) fn initialize_activity() -> Result<(), String> {
    vm()?
        .attach_current_thread_for_scope(|env| -> JavaResult<()> {
            let raw: jni::sys::jobject = makepad_android_state::get_activity().cast();
            if raw.is_null() {
                return Err(jni::errors::Error::WrongObjectType);
            }
            // Only UI startup looks up the Activity. The job starts with its application context.
            let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
            let context = env
                .call_method(
                    &*activity,
                    jni_str!("getApplicationContext"),
                    jni_sig!("()Landroid/content/Context;"),
                    &[],
                )?
                .l()?;
            initialize(env, context)
        })
        .map_err(|_| {
            "Could not initialize the Android library runtime. Reopen GoonCave.".to_owned()
        })
}

fn credential(seal: bool, value: &str) -> Result<String, String> {
    let class = CREDENTIAL_VAULT
        .get()
        .ok_or("Android Keystore is not available yet. Reopen GoonCave.")?;
    vm()?
        .attach_current_thread_for_scope(|env| -> JavaResult<String> {
            let result = (|| {
                let value = env.new_string(value)?;
                let output = env
                    .call_static_method(
                        &**class,
                        jni_str!("transform"),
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

fn lock_request(action: &str, code: Option<&str>) -> Result<String, String> {
    let needs_code = matches!(action, "set" | "check");
    if !matches!(
        action,
        "state" | "away" | "set" | "check" | "clear" | "faceOn" | "faceOff" | "biometric"
    ) {
        return Err("Unknown app lock action.".into());
    }
    match (needs_code, code) {
        (true, Some(code))
            if (4..=12).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit()) =>
        {
            Ok(serde_json::json!({"action": action, "code": code}).to_string())
        }
        (false, None) => Ok(serde_json::json!({"action": action}).to_string()),
        _ => Err("The app lock needs a code of 4 to 12 digits for this action only.".into()),
    }
}

pub(super) async fn lock(action: &str, code: Option<&str>) -> Result<serde_json::Value, String> {
    let request = lock_request(action, code)?;
    tokio::task::spawn_blocking(move || {
        let response = vm()?
            .attach_current_thread_for_scope(|env| -> JavaResult<String> {
                let result = (|| {
                    let raw: jni::sys::jobject = makepad_android_state::get_activity().cast();
                    if raw.is_null() {
                        return Err(jni::errors::Error::WrongObjectType);
                    }
                    let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
                    let request = env.new_string(request)?;
                    let answer = env
                        .call_method(
                            &*activity,
                            jni_str!("appLock"),
                            jni_sig!("(Ljava/lang/String;)Ljava/lang/String;"),
                            &[(&request).into()],
                        )?
                        .l()?;
                    env.cast_local::<JString>(answer)?.try_to_string(env)
                })();
                if result.is_err() {
                    env.exception_clear();
                }
                result
            })
            .map_err(|_| "The Android app lock is unavailable. Reopen GoonCave.".to_owned())?;
        let value: serde_json::Value = serde_json::from_str(&response)
            .map_err(|_| "The Android app lock returned an invalid response.".to_owned())?;
        match value["error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(value),
        }
    })
    .await
    .map_err(|_| "The Android app lock stopped unexpectedly.".to_owned())?
}

pub(super) fn reveal_lock_cover(lock_frame: bool) -> Result<(), String> {
    vm()?
        .attach_current_thread_for_scope(|env| -> JavaResult<()> {
            let result = (|| {
                let raw: jni::sys::jobject = makepad_android_state::get_activity().cast();
                if raw.is_null() {
                    return Err(jni::errors::Error::WrongObjectType);
                }
                let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
                env.call_method(
                    &*activity,
                    jni_str!("revealLockCover"),
                    jni_sig!("(Z)V"),
                    &[JValue::Bool(lock_frame)],
                )?;
                Ok(())
            })();
            if result.is_err() {
                env.exception_clear();
            }
            result
        })
        .map_err(|_| "The Android lock cover could not be updated.".to_owned())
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

pub(super) fn sound(path: &Path, start: f64, seconds: f64, rate: u32) -> Result<Vec<i16>, String> {
    let path = path.to_str().ok_or("Invalid Android file path")?;
    let rate = i32::try_from(rate).map_err(|_| "Invalid audio sample rate")?;
    let reader = AUDIO_SAMPLES
        .get()
        .ok_or("Android audio reader unavailable")?;
    vm()?
        .attach_current_thread_for_scope(|env| -> JavaResult<_> {
            let name = env.new_string(path)?;
            let result = env.call_static_method(
                &**reader,
                jni_str!("samples"),
                jni_sig!("(Ljava/lang/String;JJI)[S"),
                &[
                    (&name).into(),
                    JValue::Long((start * 1_000_000.0) as i64),
                    JValue::Long((seconds * 1_000_000.0) as i64),
                    JValue::Int(rate),
                ],
            );
            if result.is_err() {
                env.exception_clear();
            }
            let samples = env.cast_local::<JShortArray>(result?.l()?)?;
            let mut values = vec![0; samples.len(env)?];
            samples.get_region(env, 0, &mut values)?;
            Ok(values)
        })
        .map_err(|e| format!("Cannot decode Android audio: {e}"))
}

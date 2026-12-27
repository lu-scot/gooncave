use gooncave_core::{
    native_share::{self, ShareItem, ShareSheet},
    photos::Pending,
};
use jni::{
    jni_sig, jni_str,
    objects::{Global, JClass, JString, JValue},
    JavaVM,
};
use serde_json::{json, Value};
use std::sync::OnceLock;

static DEVICE: OnceLock<(JavaVM, Global<JClass<'static>>)> = OnceLock::new();

pub fn initialize(env: &mut jni::Env, app: jni::objects::JObject) -> jni::errors::Result<()> {
    static INIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = INIT.lock().unwrap_or_else(|p| p.into_inner());
    if DEVICE.get().is_some() {
        return Ok(());
    }
    let class = crate::android_media::load(env, &app)?;
    let vm = env.get_java_vm()?;
    let decoder = crate::android_media::Native {
        vm: vm.clone(),
        class: env.new_global_ref(&*class)?,
    };
    rustls_platform_verifier::android::init_with_env(env, app)?;
    gooncave_core::decoder::register(Box::new(decoder));
    DEVICE
        .set((vm, class))
        .expect("Android bridge registered twice");
    native_share::register(Box::new(Android));
    gooncave_core::photos::register(Box::new(Android));
    gooncave_core::app_update::register_play(|| {
        Box::pin(async {
            let reply = request(json!({"action":"updates"}).to_string()).await?;
            Ok(reply["available"]
                .as_i64()
                .and_then(|code| i32::try_from(code).ok()))
        })
    });
    gooncave_core::google::register_android(|account| {
        Box::pin(async move {
            let reply = request(json!({"action":"drive", "account":account}).to_string()).await?;
            Ok(reply["token"]
                .as_str()
                .zip(reply["account"].as_str())
                .map(|(token, account)| (token.to_owned(), account.to_owned())))
        })
    });
    gooncave_core::credentials::register(|seal, text| {
        let action = if seal { "seal" } else { "open" };
        call(&json!({"action":action,"value":text}).to_string())?["value"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "Android could not read this credential.".to_owned())
    });
    Ok(())
}

pub fn call(request: &str) -> Result<Value, String> {
    let (vm, class) = DEVICE.get().ok_or("Android is not ready.")?;
    let text = vm
        .attach_current_thread_for_scope(|env| -> jni::errors::Result<_> {
            let argument = env.new_string(request)?;
            let result = env.call_static_method(
                &**class,
                jni_str!("call"),
                jni_sig!((java.lang.String) -> java.lang.String),
                &[JValue::from(&argument)],
            );
            if result.is_err() {
                env.exception_clear();
            }
            let message = env.cast_local::<JString>(result?.l()?)?;
            Ok(message.to_string())
        })
        .map_err(|_| "Android could not complete the request. Reopen GoonCave.")?;
    let answer: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    match answer["error"].as_str() {
        Some(error) => Err(error.to_owned()),
        None => Ok(answer),
    }
}

pub async fn request(message: String) -> Result<Value, String> {
    tokio::task::spawn_blocking(move || call(&message))
        .await
        .map_err(|e| e.to_string())?
}

struct Android;
impl gooncave_core::photos::PhotoLibrary for Android {
    fn pick(&self) -> Pending<gooncave_core::photos::Picks> {
        Box::pin(async {
            let reply = request(json!({"action":"pick"}).to_string()).await?;
            crate::photos::parse_picked(&reply.to_string())
        })
    }

    fn delete(&self, _: Vec<String>) -> Pending<usize> {
        Box::pin(async { Err("Android imports leave the original in place.".into()) })
    }
}
impl ShareSheet for Android {
    fn share(&self, item: ShareItem) -> Pending<bool> {
        Box::pin(async move {
            let payload = match item {
                ShareItem::File(path) => json!({"action":"share","file":path}),
                ShareItem::Backup(path) => json!({"action":"backup","file":path}),
                ShareItem::Link(link) => json!({"action":"share","link":link}),
            };
            Ok(request(payload.to_string()).await?["shared"] == true)
        })
    }
}

// A scheduled wake and a foreground launch must not open competing database workers.
pub fn database(
    data: &std::path::Path,
    library: &std::path::Path,
    cache: &std::path::Path,
) -> gooncave_core::Result<gooncave_core::db::Database> {
    static OPEN: std::sync::Mutex<Option<gooncave_core::db::Database>> =
        std::sync::Mutex::new(None);
    let mut slot = OPEN.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(db) = &*slot {
        return Ok(db.clone());
    }
    let db = gooncave_core::db::Database::open_with_cache(data, library, cache)?;
    *slot = Some(db.clone());
    Ok(db)
}

#[derive(Default)]
struct Wake {
    stopped: i64,
    running: Option<(i64, tokio::sync::oneshot::Sender<()>)>,
}
static WAKE: std::sync::LazyLock<std::sync::Mutex<Wake>> =
    std::sync::LazyLock::new(Default::default);

#[no_mangle]
pub extern "system" fn Java_app_gooncave_android_SyncJob_networkChanged(
    _: jni::EnvUnowned,
    _: JClass,
    unmetered: bool,
) {
    gooncave_core::background::network_changed(unmetered);
}

#[no_mangle]
pub extern "system" fn Java_app_gooncave_android_SyncJob_cancel(
    _: jni::EnvUnowned,
    _: JClass,
    token: i64,
) {
    let mut wake = WAKE.lock().unwrap_or_else(|p| p.into_inner());
    wake.stopped = wake.stopped.max(token);
    if let Some((_, cancel)) = wake.running.take_if(|(id, _)| *id == token) {
        let _ = cancel.send(());
    }
}

#[no_mangle]
pub extern "system" fn Java_app_gooncave_android_SyncJob_refresh(
    mut unowned: jni::EnvUnowned,
    _: JClass,
    app: jni::objects::JObject,
    data: JString,
    cache: JString,
    token: i64,
) -> bool {
    unowned
        .with_env(|env| -> jni::errors::Result<bool> {
            initialize(env, app)?;
            let data = std::path::PathBuf::from(data.to_string());
            let cache = std::path::PathBuf::from(cache.to_string()).join("sites");
            let (stop, cancelled) = tokio::sync::oneshot::channel();
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return Ok(false);
            };
            let Ok(db) = database(&data, &data.join("library"), &cache) else {
                return Ok(false);
            };
            {
                let mut wake = WAKE.lock().unwrap_or_else(|p| p.into_inner());
                if token <= wake.stopped || wake.running.is_some() {
                    return Ok(false);
                }
                wake.running = Some((token, stop));
            }
            let done = runtime.block_on(async {
                tokio::select! {
                    _ = cancelled => false,
                    _ = gooncave_core::background::refresh_android(&db) => true
                }
            });
            WAKE.lock()
                .unwrap_or_else(|p| p.into_inner())
                .running
                .take_if(|(id, _)| *id == token);
            Ok(done)
        })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

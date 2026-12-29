use gooncave_core::db::Database;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
};
use tokio::sync::oneshot;

pub(super) struct Library {
    pub(super) db: Database,
    root: PathBuf,
    _lock: std::fs::File,
}

#[derive(Default)]
struct LibrarySlot(Mutex<Weak<Library>>);

impl LibrarySlot {
    fn open(&self, root: &Path, cache: Option<PathBuf>) -> Result<Arc<Library>, String> {
        let mut slot = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(library) = slot.upgrade() {
            if library.root != root {
                return Err("Android tried to open a different private library.".into());
            }
            return Ok(library);
        }
        let lock = gooncave_core::library::lock_library(root)?;
        let db = super::worker::open_database(root, cache)?;
        let library = Arc::new(Library {
            db,
            root: root.to_owned(),
            _lock: lock,
        });
        *slot = Arc::downgrade(&library);
        Ok(library)
    }
}

#[cfg(target_os = "android")]
pub(super) fn library(root: &Path, cache: Option<PathBuf>) -> Result<Arc<Library>, String> {
    static OPEN: std::sync::LazyLock<LibrarySlot> = std::sync::LazyLock::new(Default::default);
    OPEN.open(root, cache)
}

#[derive(Default)]
struct Wake {
    stopped: i64,
    running: Option<(i64, Option<oneshot::Sender<()>>)>,
}

impl Wake {
    fn start(&mut self, token: i64) -> Option<oneshot::Receiver<()>> {
        if token <= self.stopped || self.running.is_some() {
            return None;
        }
        let (send, receive) = oneshot::channel();
        self.running = Some((token, Some(send)));
        Some(receive)
    }

    fn cancel(&mut self, token: i64) {
        self.stopped = self.stopped.max(token);
        if let Some((id, sender)) = self.running.as_mut() {
            if *id == token {
                if let Some(sender) = sender.take() {
                    let _ = sender.send(());
                }
            }
        }
    }

    fn finish(&mut self, token: i64) {
        self.running.take_if(|(id, _)| *id == token);
    }
}

#[cfg(target_os = "android")]
mod service {
    use super::*;
    use jni::{
        errors::{Result as JavaResult, ThrowRuntimeExAndDefault},
        objects::{JClass, JObject, JString},
        EnvUnowned,
    };

    static WAKE: std::sync::LazyLock<Mutex<Wake>> = std::sync::LazyLock::new(Default::default);

    struct Active(i64);

    impl Drop for Active {
        fn drop(&mut self) {
            WAKE.lock()
                .unwrap_or_else(|error| error.into_inner())
                .finish(self.0);
        }
    }

    #[no_mangle]
    pub extern "system" fn Java_app_gooncave_nativepreview_SyncJob_networkChanged(
        _: EnvUnowned,
        _: JClass,
        unmetered: bool,
    ) {
        gooncave_core::background::network_changed(unmetered);
    }

    #[no_mangle]
    pub extern "system" fn Java_app_gooncave_nativepreview_SyncJob_cancel(
        _: EnvUnowned,
        _: JClass,
        token: i64,
    ) {
        WAKE.lock()
            .unwrap_or_else(|error| error.into_inner())
            .cancel(token);
    }

    #[no_mangle]
    pub extern "system" fn Java_app_gooncave_nativepreview_SyncJob_refresh(
        mut unowned: EnvUnowned,
        _: JClass,
        app: JObject,
        files: JString,
        cache: JString,
        token: i64,
    ) -> bool {
        unowned
            .with_env(|env| -> JavaResult<bool> {
                let Some(mut cancelled) = WAKE
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .start(token)
                else {
                    return Ok(false);
                };
                let _active = Active(token);
                super::super::android_runtime::initialize(env, app)?;
                if cancelled.try_recv().is_ok() {
                    return Ok(false);
                }
                let Some(root) = super::super::worker::private_root(Some(files.try_to_string(env)?))
                else {
                    eprintln!("[developer] Android background sync has no private storage.");
                    return Ok(false);
                };
                let library = match library(&root, Some(PathBuf::from(cache.try_to_string(env)?))) {
                    Ok(library) => library,
                    Err(error) => {
                        eprintln!("[developer] Android background sync could not open the library: {error}");
                        return Ok(false);
                    }
                };
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        eprintln!("[developer] Android background sync could not start: {error}");
                        return Ok(false);
                    }
                };
                Ok(runtime.block_on(async {
                    tokio::select! {
                        biased;
                        _ = cancelled => false,
                        _ = gooncave_core::background::refresh_android(&library.db) => true,
                    }
                }))
            })
            .resolve::<ThrowRuntimeExAndDefault>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_in_the_same_process_reuses_the_library_and_holds_its_lock() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let open = LibrarySlot::default();
        let first = open.open(root, None).unwrap();
        let temporary = root.join("data/temp/in-flight");
        std::fs::write(&temporary, b"still in use").unwrap();

        let second = open.open(root, None).unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        assert!(gooncave_core::library::lock_library(root).is_err());
        assert!(temporary.is_file());

        drop(first);
        assert!(gooncave_core::library::lock_library(root).is_err());
        drop(second);
        assert!(gooncave_core::library::lock_library(root).is_ok());
    }

    #[test]
    fn cancellation_covers_late_starts_and_prevents_overlapping_retries() {
        let mut wake = Wake::default();
        wake.cancel(1);
        assert!(wake.start(1).is_none());
        let mut running = wake.start(2).unwrap();
        wake.cancel(1);
        assert!(matches!(
            running.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        wake.cancel(2);
        assert!(running.try_recv().is_ok());

        assert!(wake.start(3).is_none());
        wake.finish(1);
        assert!(wake.start(3).is_none());
        wake.finish(2);
        assert!(wake.start(3).is_some());
    }
}

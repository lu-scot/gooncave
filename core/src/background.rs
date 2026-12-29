//! Background work scheduled by Android and iOS.
use crate::{
    booru_http::Transport,
    db::Database,
    favorites,
    favorites::Mode,
    subscription_feed,
    sync::{self, Trigger},
};
use std::time::Duration;

/// Services shared by the HTTP and native foreground runtimes. Dropping the owner
/// aborts its tasks, including when the enclosing runtime is dropped early.
pub struct CommonWorkers {
    tasks: tokio::task::JoinSet<()>,
}

impl CommonWorkers {
    pub fn start(db: Database) -> Self {
        let mut tasks = tokio::task::JoinSet::new();
        let adopting = db.clone();
        tasks.spawn(async move {
            if let Err(error) =
                crate::boorus::adopt_foreign_site_keys_in_background(&adopting).await
            {
                eprintln!("Cannot adopt the site keys of another device: {error}");
            }
        });
        let trimming = db.clone();
        tasks.spawn(async move {
            let trimmed = match crate::cache::sweep(&trimming).await {
                Ok(()) => crate::cache::evict(&trimming).await,
                Err(error) => Err(error),
            };
            if let Err(error) = trimmed {
                eprintln!("[developer] Cannot fit the cache to its limit: {error}");
            }
        });
        tasks.spawn(crate::tag_import::watch(db.clone()));
        tasks.spawn(crate::favorite_links::watch(db));
        Self { tasks }
    }

    /// Stop the services and wait for their futures to be dropped before flushing sync.
    pub async fn shutdown(mut self) {
        self.tasks.abort_all();
        while let Some(result) = self.tasks.join_next().await {
            match result {
                Err(error) if !error.is_cancelled() => eprintln!(
                    "[developer] A shared background service stopped unexpectedly: {error}"
                ),
                _ => {}
            }
        }
    }
}

const POLL: Duration = Duration::from_secs(1);

/// One background pass: a short favorites sync and a Subscriptions sync side by side, then one
/// database sync cycle that uploads what they changed. A failed step is logged and the next runs.
/// Dropping the future stops it between steps; call [`cancel_favorites`] to stop the sync too.
pub async fn refresh(db: &Database) {
    // Side by side: a short window spent on favorites alone would leave subscriptions for later.
    let favorites = async {
        if let Err(error) = favorites::sync_automatic(db, Mode::Short).await {
            eprintln!("[developer] The background favorites sync did not start: {error}");
        }
        while favorites_progress(db).is_some() {
            tokio::time::sleep(POLL).await;
        }
    };
    let transport = Transport::default();
    tokio::join!(favorites, subscription_feed::sync(db, &transport, true));
    if let Err(error) = sync::run(db, Trigger::Full).await {
        eprintln!("[developer] The background database sync failed: {error}");
    }
}

pub async fn refresh_android(db: &Database) {
    // A cold wake consumes its own queue. If the running app already owns it, let that
    // worker process the request. The Android window waits for a cold owner on startup.
    if let Ok(_runner) = db.favorites.runner.try_lock() {
        tokio::select! {
            () = refresh(db) => {},
            () = favorites::queue(db.clone()) => return,
        }
    } else {
        refresh(db).await;
    }
    if crate::best_quality::on_unmetered() {
        if let Err(error) = crate::originals::resume(db).await {
            eprintln!("[developer] Android could not resume library transfers: {error}");
        }
    }
}

/// Replaces library pictures with better copies until none is left to compare, when the person
/// turned it on. For a long window: the better copies are full files.
pub async fn improve(db: &Database) {
    if let Err(error) = crate::best_quality::catch_up(db, &Transport::default()).await {
        eprintln!("[developer] The background search for better copies failed: {error}");
    }
}

/// Tells the core whether the iPhone is on a network that costs nothing per byte: Wi-Fi or a cable
/// that is not a phone's hotspot, outside Low Data Mode. Once called, Keep the best quality
/// downloads videos and GIFs only on such a network.
pub fn network_changed(unmetered: bool) {
    crate::best_quality::network_changed(unmetered);
}

/// Whether tagging, moving originals or an image search not held by a request limit still has
/// work, which a long background window should let finish.
pub async fn working(db: &Database) -> bool {
    let tagging = db.wd14.progress.lock().await["state"].clone();
    let originals = db
        .originals
        .status
        .lock()
        .unwrap_or_else(|p| p.into_inner())["state"]
        .clone();
    matches!(
        tagging.as_str(),
        Some("starting" | "downloading" | "loading" | "tagging")
    ) || matches!(originals.as_str(), Some("uploading" | "downloading"))
        || crate::source_jobs::waiting(db)
}

/// Uploads the changes the WebDAV folder does not have yet, for when the app leaves the screen.
pub async fn upload(db: &Database) {
    sync::flush(db).await;
}

/// Waits until the person starts a favorites sync.
pub async fn manual_sync_started(db: &Database) {
    db.favorites.started.notified().await;
}

/// `(done, total)` posts of the favorites sync, or `None` when none is running. The total grows
/// while pages are read.
pub fn favorites_progress(db: &Database) -> Option<(u64, u64)> {
    let state = match db.favorites.state() {
        Ok(state) => state,
        Err(error) => {
            eprintln!("[developer] Cannot read the favorites sync state: {error}");
            return None;
        }
    };
    if state["status"] != "running" {
        return None;
    }
    let sum = |field: &str| {
        state["progress"]["providers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|provider| provider[field].as_u64())
            .sum()
    };
    Some((sum("processed"), sum("total")))
}

/// Stops the running favorites sync; imported files are kept.
pub fn cancel_favorites(db: &Database) {
    if let Err(error) = favorites::cancel_running(db) {
        eprintln!("[developer] Cannot stop the favorites sync: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn pending_worker(workers: &mut CommonWorkers) -> tokio::sync::oneshot::Receiver<()> {
        struct OnDrop(Option<tokio::sync::oneshot::Sender<()>>);
        impl Drop for OnDrop {
            fn drop(&mut self) {
                if let Some(done) = self.0.take() {
                    let _ = done.send(());
                }
            }
        }
        let (started, ready) = tokio::sync::oneshot::channel();
        let (done, stopped) = tokio::sync::oneshot::channel();
        workers.tasks.spawn(async move {
            let _guard = OnDrop(Some(done));
            let _ = started.send(());
            std::future::pending::<()>().await;
        });
        ready.await.unwrap();
        stopped
    }

    #[tokio::test]
    async fn startup_sweeps_unlisted_files_and_evicts_over_limit_entries() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        crate::cache::put(&db, "synthetic", "post", "application/json", b"{}")
            .await
            .unwrap();
        // Claim a large size without allocating a large file.
        db.call(|c| {
            c.execute("UPDATE cache_entries SET bytes = 4294967296", [])?;
            Ok(())
        })
        .await
        .unwrap();
        let unlisted = db.library().cache.join("a".repeat(64));
        std::fs::write(&unlisted, b"unlisted").unwrap();
        let mut workers = CommonWorkers::start(db.clone());
        // Wait for completed startup tasks, without sleeping or making a site request.
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                workers
                    .tasks
                    .join_next()
                    .await
                    .expect("startup task")
                    .unwrap();
                let bytes = db.call(|c| crate::cache::used(c)).await.unwrap();
                if bytes == 0 {
                    break;
                }
            }
        })
        .await
        .unwrap();
        assert!(!unlisted.exists());
        assert!(crate::cache::get(&db, "synthetic").await.unwrap().is_none());
        workers.shutdown().await;
    }

    #[tokio::test]
    async fn shared_workers_stop_on_shutdown_even_after_a_task_panics() {
        let mut workers = CommonWorkers {
            tasks: tokio::task::JoinSet::new(),
        };
        let stopped = pending_worker(&mut workers).await;
        let (started, ready) = tokio::sync::oneshot::channel();
        workers.tasks.spawn(async move {
            let _ = started.send(());
            panic!("synthetic service failure");
        });
        ready.await.unwrap();
        workers.shutdown().await;
        stopped.await.unwrap();
    }

    #[tokio::test]
    async fn dropping_shared_workers_cancels_their_tasks() {
        let mut workers = CommonWorkers {
            tasks: tokio::task::JoinSet::new(),
        };
        let stopped = pending_worker(&mut workers).await;
        drop(workers);
        tokio::time::timeout(Duration::from_secs(5), stopped)
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn a_pass_with_no_accounts_or_folder_finishes_and_reports_no_sync() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        network_changed(false);
        refresh_android(&db).await;
        assert_eq!(favorites_progress(&db), None);
        network_changed(true);
        refresh_android(&db).await;
        assert_eq!(favorites_progress(&db), None);
    }
}

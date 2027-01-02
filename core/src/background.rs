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

const POLL: Duration = Duration::from_secs(1);

/// Read other devices' changes before fetching favorites, then upload any new changes.
/// Dropping the future stops it between steps; call [`cancel_favorites`] to stop the sync too.
pub async fn refresh(db: &Database) {
    let read = sync::run(db, Trigger::Full).await;
    if let Err(error) = &read {
        eprintln!("[developer] The background folder read failed: {error}");
    }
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
    let trigger = if read.is_err() {
        Trigger::Full
    } else {
        Trigger::Change
    };
    if let Err(error) = sync::run(db, trigger).await {
        eprintln!("[developer] The background database sync failed: {error}");
    }
}

pub async fn finish_replacement(db: &Database) {
    drop(db.replacing.lock().await);
}

pub async fn refresh_android(db: &Database, charging: impl FnOnce() -> bool) {
    // A cold wake has no HTTP server to consume the queue. Each request is taken once.
    tokio::select! {
        () = refresh(db) => {},
        () = favorites::queue(db.clone()) => return,
    }
    if crate::best_quality::on_unmetered() {
        if let Err(error) = crate::originals::resume(db).await {
            eprintln!("[developer] Android could not resume library transfers: {error}");
        }
        if charging() && crate::best_quality::on_unmetered() {
            improve(db).await;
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

pub fn manual_run(db: &Database) -> Option<std::sync::Arc<()>> {
    db.favorites
        .manual_run
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

pub fn stop_manual_run(db: &Database, run: &std::sync::Arc<()>) {
    let current = db
        .favorites
        .manual_run
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    if current
        .as_ref()
        .is_some_and(|id| std::sync::Arc::ptr_eq(id, run))
    {
        cancel_favorites(db);
    }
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

    #[tokio::test]
    async fn a_pass_with_no_accounts_or_folder_finishes_and_reports_no_sync() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        network_changed(false);
        refresh_android(&db, || panic!("metered network")).await;
        assert_eq!(favorites_progress(&db), None);
        network_changed(true);
        refresh_android(&db, || true).await;
        assert_eq!(favorites_progress(&db), None);
    }
}

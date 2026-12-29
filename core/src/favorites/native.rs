use super::*;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FavoritesSyncPhase {
    #[default]
    Idle,
    Running,
    Done,
    Error,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FavoritesSyncStage {
    Idle,
    Fetching,
    Downloading,
    Deleting,
    Done,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoritesSyncProvider {
    pub provider: String,
    pub site_name: String,
    pub stage: FavoritesSyncStage,
    pub fetched: u64,
    pub total: u64,
    pub processed: u64,
    pub added: u64,
    pub removed: u64,
    pub skipped: u64,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FavoritesSyncProgress {
    pub providers: Vec<FavoritesSyncProvider>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoritesSyncStatus {
    pub status: FavoritesSyncPhase,
    pub message: String,
    pub started_at: Option<String>,
    pub updated_at: String,
    pub progress: Option<FavoritesSyncProgress>,
    pub results: Vec<FavoritesSyncProvider>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "status", content = "state", rename_all = "lowercase")]
pub enum FavoritesSyncStart {
    Started(FavoritesSyncStatus),
    Busy(FavoritesSyncStatus),
}

fn parse_status<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value)
        .map_err(|error| Error::Storage(format!("Invalid favorites sync status: {error}")))
}

fn cancel_phase(mut status: FavoritesSyncStatus) -> FavoritesSyncStatus {
    // The existing HTTP contract reports a cancellation as an error with this message.
    if status.status == FavoritesSyncPhase::Error && status.message == CANCELLED_MESSAGE {
        status.status = FavoritesSyncPhase::Cancelled;
    }
    status
}

pub fn favorites_sync_status(db: &Database) -> Result<FavoritesSyncStatus> {
    parse_status(db.favorites.state()?).map(cancel_phase)
}

/// Queues the full manual sync. None selects enabled accounts with usable credentials.
/// Keep delete_missing false unless the user explicitly chose to remove missing favorites.
pub async fn start_favorites_sync(
    db: &Database,
    providers: Option<&[String]>,
    delete_missing: bool,
) -> Result<FavoritesSyncStart> {
    let provided = providers.map(|ids| json!(ids));
    let wanted = wanted_providers(provided.as_ref())?;
    let begun: FavoritesSyncStart =
        parse_status(request_sync(db, wanted.as_ref(), delete_missing).await?)?;
    Ok(match begun {
        FavoritesSyncStart::Started(status) => FavoritesSyncStart::Started(cancel_phase(status)),
        FavoritesSyncStart::Busy(status) => FavoritesSyncStart::Busy(cancel_phase(status)),
    })
}

/// Requests a stop. The status can stay Running until the queue acknowledges the request.
pub fn cancel_favorites_sync(db: &Database) -> Result<FavoritesSyncStatus> {
    cancel_running(db)?;
    favorites_sync_status(db)
}

/// Runs the shared manual and automatic favorites sync for this database.
/// The account schedule reads enabled sites as runs become due. Pending favorite writes
/// are handled separately by the HTTP watch.
pub async fn run_favorites_sync(db: Database) {
    let Ok(_runner) = db.favorites.runner.try_lock() else {
        return;
    };
    drive_favorites(&db).await;
}

/// The Android window takes over the queue when a cold wake already started processing it.
pub async fn run_android_favorites_sync(db: Database) {
    let _runner = db.favorites.runner.lock().await;
    drive_favorites(&db).await;
}

async fn drive_favorites(db: &Database) {
    tokio::select! {
        () = queue(db.clone()) => {},
        () = schedule(db.clone()) => {},
    }
}

/// Wakes the native UI on manual and automatic starts. A short job can
/// already have finished by the time the UI reads its status.
pub async fn wait_for_favorites_start(db: &Database) {
    db.favorites.native_started.notified().await;
}

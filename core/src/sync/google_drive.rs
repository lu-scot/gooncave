//! Connecting Google Drive: one sign-in at a time, which the Settings page follows.

use super::*;
use crate::{drive::Drive, google};

/// The sign-in the person started last.
#[derive(Default)]
pub(crate) struct SignIn {
    /// Counts the sign-ins, so one that was replaced cannot report over the next.
    number: u64,
    task: Option<tokio::task::AbortHandle>,
    waiting: bool,
    error: Option<String>,
}

fn current(job: &Job) -> std::sync::MutexGuard<'_, SignIn> {
    job.sign_in.lock().unwrap_or_else(|p| p.into_inner())
}

/// Stops a sign-in that still waits for the person. Returns the number of the next one.
pub(super) fn stop_sign_in(job: &Job) -> u64 {
    let mut sign_in = current(job);
    if let Some(task) = sign_in.task.take() {
        task.abort();
    }
    *sign_in = SignIn {
        number: sign_in.number + 1,
        ..SignIn::default()
    };
    sign_in.number
}

fn public(job: &Job) -> Value {
    let sign_in = current(job);
    json!({"waiting": sign_in.waiting, "error": sign_in.error})
}

/// Starts a sign-in. The answer's `open` is the page to open in the browser; it is null when the
/// system shows the page itself. The folder connected now stays connected until this ends well.
pub async fn start_google_sign_in(db: &Database) -> Result<Value> {
    let number = stop_sign_in(&db.sync);
    let google::SignIn { open, granted } = google::sign_in().await?;
    let db = db.clone();
    let job = db.sync.clone();
    let mut sign_in = current(&job);
    // Another sign-in, or a WebDAV folder, came first.
    if sign_in.number != number {
        return Err(Error::Invalid(
            "Another connection started meanwhile. Try again.".into(),
        ));
    }
    sign_in.waiting = true;
    let task = tokio::spawn(async move {
        let result = async {
            match granted.await? {
                Some(granted) => connect(&db, granted).await,
                None => Ok(()),
            }
        }
        .await;
        let mut sign_in = current(&db.sync);
        if sign_in.number != number {
            return;
        }
        sign_in.waiting = false;
        if let Err(error) = result {
            eprintln!("Google Drive was not connected: {error}");
            sign_in.error = Some(error.to_string());
        }
    });
    sign_in.task = Some(task.abort_handle());
    drop(sign_in);
    Ok(json!({"open": open}))
}

pub(super) async fn start(State(db): State<Database>) -> Result<Json<Value>> {
    Ok(Json(start_google_sign_in(&db).await?))
}

async fn connect(db: &Database, granted: google::Granted) -> Result<()> {
    let drive = Arc::new(Drive::connect(granted).await?);
    save_connection(db, Some(&Saved::Drive(drive.login.clone()))).await?;
    *db.sync.drive.lock().unwrap_or_else(|p| p.into_inner()) = Some(drive);
    db.sync.wake.notify_one();
    Ok(())
}

/// Returns the pending sign-in state without exposing credentials.
pub fn google_sign_in_state(db: &Database) -> Value {
    public(&db.sync)
}

/// Cancels the pending sign-in and returns the resulting public state.
pub fn cancel_google_sign_in(db: &Database) -> Value {
    stop_sign_in(&db.sync);
    public(&db.sync)
}

pub(super) async fn state(State(db): State<Database>) -> Json<Value> {
    Json(google_sign_in_state(&db))
}

pub(super) async fn cancel(State(db): State<Database>) -> Json<Value> {
    Json(cancel_google_sign_in(&db))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[tokio::test]
    async fn starting_sign_in_returns_a_pkce_url_and_cancelling_clears_it() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open(
            &directory.path().join("data"),
            &directory.path().join("library"),
        )
        .unwrap();
        let result = start_google_sign_in(&db).await.unwrap();
        let url = reqwest::Url::parse(result["open"].as_str().unwrap()).unwrap();
        assert_eq!(url.host_str(), Some("accounts.google.com"));
        let fields: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(fields["code_challenge_method"], "S256");
        assert!(!fields["state"].is_empty());
        let redirect = reqwest::Url::parse(&fields["redirect_uri"]).unwrap();
        assert_eq!(redirect.host_str(), Some("127.0.0.1"));
        assert!(redirect.port().is_some());
        assert_eq!(google_sign_in_state(&db)["waiting"], true);
        assert_eq!(cancel_google_sign_in(&db)["waiting"], false);
    }

    #[tokio::test]
    async fn cancelling_sign_in_aborts_the_pending_task_and_clears_public_state() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open(
            &directory.path().join("data"),
            &directory.path().join("library"),
        )
        .unwrap();
        let task = tokio::spawn(std::future::pending::<()>());
        {
            let mut sign_in = current(&db.sync);
            sign_in.waiting = true;
            sign_in.task = Some(task.abort_handle());
        }
        assert_eq!(
            google_sign_in_state(&db),
            json!({"waiting": true, "error": null})
        );
        assert_eq!(
            cancel_google_sign_in(&db),
            json!({"waiting": false, "error": null})
        );
        assert!(task.await.unwrap_err().is_cancelled());
    }
}

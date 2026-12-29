//! Whether GitHub has a newer GoonCave than the one running, for the update notice, the dot on the
//! menu and the row in Settings. Only the published releases count: drafts are not listed by
//! GitHub's API. Where a shell registers an [`Updater`], the app installs the version itself.

use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    sync::{Arc, Mutex, Once, OnceLock},
    time::Duration,
};

use crate::{
    browser::Pending,
    cache::{self, Keep},
    db::Database,
    Error, Result,
};

const LATEST: &str = "https://api.github.com/repos/lu-scot/gooncave/releases/latest";
const RELEASES: &str = "https://github.com/lu-scot/gooncave/releases";
const TIMEOUT: Duration = Duration::from_secs(10);

/// Installs a published version over the running app.
pub trait Updater: Send + Sync {
    /// Installs the newest version while the app keeps running, passing the percent done to
    /// `progress`. False when there was nothing to install yet.
    fn install(&self, progress: Box<dyn Fn(u8) + Send + Sync>) -> Pending<bool>;
    /// Closes the app and opens the installed version.
    fn restart(&self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Install {
    Idle,
    Installing {
        percent: u8,
    },
    Ready,
    /// GitHub has the version, the place this app updates from does not yet.
    NotReadyYet,
    Failed,
}

struct Installer {
    updater: Box<dyn Updater>,
    install: Mutex<Install>,
    restart: Once,
}

impl Installer {
    fn new(updater: Box<dyn Updater>) -> Arc<Self> {
        Arc::new(Self {
            updater,
            install: Mutex::new(Install::Idle),
            restart: Once::new(),
        })
    }

    fn state(&self) -> Install {
        *self.install.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn set(&self, install: Install) {
        *self.install.lock().unwrap_or_else(|p| p.into_inner()) = install;
    }

    /// Starts an install in the background, unless one runs or has finished.
    fn start(self: &Arc<Self>) -> Install {
        {
            let mut install = self.install.lock().unwrap_or_else(|p| p.into_inner());
            if matches!(*install, Install::Installing { .. } | Install::Ready) {
                return *install;
            }
            *install = Install::Installing { percent: 0 };
        }
        let installer = self.clone();
        tokio::spawn(async move {
            let shown = installer.clone();
            let progress = Box::new(move |percent| shown.set(Install::Installing { percent }));
            installer.set(match installer.updater.install(progress).await {
                Ok(true) => Install::Ready,
                Ok(false) => {
                    eprintln!("[developer] GitHub has a newer version, but there is no update to install yet");
                    Install::NotReadyYet
                }
                Err(error) => {
                    eprintln!("[developer] Cannot install the new version: {error}");
                    Install::Failed
                }
            });
        });
        self.state()
    }

    fn restart(&self) -> Result<()> {
        if self.state() != Install::Ready {
            return Err(Error::Invalid(
                "There is no installed update to restart into.".into(),
            ));
        }
        self.restart.call_once(|| self.updater.restart());
        Ok(())
    }
}

static INSTALLER: OnceLock<Arc<Installer>> = OnceLock::new();

/// Registers the shell's updater once at startup; later calls are ignored.
pub fn register(updater: Box<dyn Updater>) {
    let _ = INSTALLER.set(Installer::new(updater));
}

fn installer() -> Result<&'static Arc<Installer>> {
    INSTALLER.get().ok_or(Error::Unavailable(
        "This GoonCave cannot install updates by itself. Open the releases page to get the new version.",
    ))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AppUpdate {
    pub current: String,
    pub latest: Option<String>,
    pub newer: bool,
    pub notes: String,
    pub installs: bool,
    pub url: String,
}

pub(crate) const CLOSED_NOTICE: &str = "device.updateNoticeClosed";

/// The notice is dismissed only for this device and this release.
pub async fn closed_notice(db: &Database) -> Result<Option<String>> {
    db.call(|connection| {
        let value = crate::db::read_setting(connection, CLOSED_NOTICE, &Value::Null)?;
        match value {
            Value::Null => Ok(None),
            Value::String(version) => Ok(Some(version)),
            _ => Err(Error::Storage("Invalid saved update notice.".into())),
        }
    })
    .await
}

pub async fn dismiss_notice(db: &Database, version: String) -> Result<()> {
    db.call(move |connection| crate::db::write_setting(connection, CLOSED_NOTICE, &json!(version)))
        .await
}

pub fn install_state() -> Result<Install> {
    Ok(installer()?.state())
}

pub fn start_install() -> Result<Install> {
    Ok(installer()?.start())
}

pub fn restart_into_update() -> Result<()> {
    installer()?.restart()
}

pub(crate) fn routes() -> Router<Database> {
    Router::new()
        .route("/update", get(update))
        .route(
            "/update/install",
            get(|| async { Ok::<_, Error>(Json(install_state()?)) })
                .post(|| async { Ok::<_, Error>(Json(start_install()?)) }),
        )
        .route(
            "/update/restart",
            post(|| async {
                restart_into_update()?;
                Ok::<_, Error>(Json(json!({ "restarting": true })))
            }),
        )
}

type PlayCheck = fn() -> Pending<Option<i32>>;
static PLAY: OnceLock<PlayCheck> = OnceLock::new();

/// None for a direct APK install. Play controls availability during a staged rollout.
pub fn register_play(check: PlayCheck) {
    PLAY.set(check).expect("Play update check registered twice");
}

async fn update(State(db): State<Database>) -> Json<AppUpdate> {
    Json(check(&db).await)
}

#[cfg(target_os = "linux")]
pub(crate) fn application_id(info: &str) -> Option<&str> {
    let mut application = false;
    for line in info.lines() {
        if line.starts_with('[') {
            application = line == "[Application]";
        } else if application {
            if let Some(name) = line.strip_prefix("name=") {
                return Some(name);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn native_preview() -> bool {
    std::fs::read_to_string("/.flatpak-info")
        .ok()
        .as_deref()
        .and_then(application_id)
        == Some("app.gooncave.nativepreview")
}

/// Checks the published release using the same cached result as the web shell.
pub async fn check(db: &Database) -> AppUpdate {
    let current = crate::app_log::version();
    #[cfg(target_os = "linux")]
    if native_preview() {
        return serde_json::from_value(answer(current, None, false))
            .expect("update response has a fixed shape");
    }
    // A build made by hand has no version to compare.
    let latest = match parse(current) {
        Some(_) => {
            match cache::remember(db, "app-update", Keep::Revalidate(cache::DAY), latest).await {
                Ok(answer) => Some(answer),
                Err(error) => {
                    eprintln!("[developer] Cannot check GitHub for a newer version: {error}");
                    None
                }
            }
        }
        None => None,
    };
    let shown = answer(current, latest.as_ref(), INSTALLER.get().is_some());
    let shown = android_update(shown, PLAY.get().copied()).await;
    serde_json::from_value(shown).expect("update response has a fixed shape")
}

async fn android_update(mut shown: Value, check: Option<PlayCheck>) -> Value {
    let Some(check) = check.filter(|_| shown["newer"] == true) else {
        return shown;
    };
    match check().await {
        Ok(Some(available)) => {
            shown["url"] =
                json!("https://play.google.com/store/apps/details?id=app.gooncave.android");
            shown["newer"] = json!(available > 0);
            shown["latest"] = json!(format!("build {available}"));
            shown["notes"] =
                json!("See Google Play for changes in the build offered to this device.");
        }
        Ok(None) => {}
        Err(error) => {
            eprintln!("[developer] Android could not check for an update: {error}");
            shown["newer"] = json!(false);
        }
    }
    shown
}

/// What the app shows about `latest`, GitHub's latest release, or `None` when it is unknown.
fn answer(current: &str, latest: Option<&Value>, installs: bool) -> Value {
    let field = |name| latest.and_then(|release| release[name].as_str());
    let tag = field("tag_name");
    json!({
        "current": current,
        "latest": tag,
        "newer": tag.is_some_and(|tag| newer(tag, current)),
        "notes": field("body").unwrap_or_default(),
        "installs": installs,
        "url": RELEASES,
    })
}

async fn latest() -> Result<Value> {
    let failed = |error: reqwest::Error| Error::Remote(format!("GitHub did not answer: {error}"));
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent("GoonCave")
        .build()
        .map_err(failed)?
        .get(LATEST)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(failed)?
        .json()
        .await
        .map_err(failed)
}

pub(crate) fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.trim_start_matches('v').split('.').map(str::parse);
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(Ok(major)), Some(Ok(minor)), Some(Ok(patch)), None) => Some((major, minor, patch)),
        _ => None,
    }
}

fn newer(latest: &str, current: &str) -> bool {
    matches!((parse(latest), parse(current)), (Some(latest), Some(current)) if latest > current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tower::ServiceExt;

    #[tokio::test]
    async fn update_route_keeps_the_legacy_json_contract() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        let release = json!({"tag_name": "v999999.0.0", "body": "**New**\n- Gallery"});
        cache::put(
            &db,
            "app-update",
            "app-update",
            "application/json",
            release.to_string().as_bytes(),
        )
        .await
        .unwrap();
        let response = routes()
            .with_state(db)
            .oneshot(
                axum::http::Request::get("/update")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 16 * 1024)
            .await
            .unwrap();
        let shown: Value = serde_json::from_slice(&body).unwrap();
        let current = crate::app_log::version();
        let published = parse(current).is_some();
        #[cfg(target_os = "linux")]
        let published = published && !native_preview();
        assert_eq!(
            shown,
            json!({
                "current": current,
                "latest": if published { Some("v999999.0.0") } else { None },
                "newer": published && newer("v999999.0.0", current),
                "notes": if published { "**New**\n- Gallery" } else { "" },
                "installs": published && INSTALLER.get().is_some(),
                "url": RELEASES,
            })
        );
    }

    #[tokio::test]
    async fn play_controls_rollout_while_sideloads_keep_the_github_link() {
        let release = answer("3.0.0", Some(&json!({"tag_name":"v3.0.1"})), false);
        let direct = android_update(release.clone(), Some(|| Box::pin(async { Ok(None) }))).await;
        assert_eq!(direct, release);
        let waiting =
            android_update(release.clone(), Some(|| Box::pin(async { Ok(Some(0)) }))).await;
        assert_eq!(waiting["newer"], false);
        let ready =
            android_update(release.clone(), Some(|| Box::pin(async { Ok(Some(123)) }))).await;
        assert_eq!(ready["newer"], true);
        assert_eq!(ready["latest"], "build 123");
        assert_ne!(ready["notes"], release["notes"]);
        assert_eq!(
            ready["url"],
            "https://play.google.com/store/apps/details?id=app.gooncave.android"
        );
        let failed =
            android_update(release, Some(|| Box::pin(async { Err("offline".into()) }))).await;
        assert_eq!(failed["newer"], false);
        assert_eq!(
            android_update(waiting.clone(), Some(|| panic!("no update"))).await,
            waiting
        );
    }

    #[tokio::test]
    async fn dismissed_notice_survives_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let library = dir.path().join("library");
        let db = Database::open(&data, &library).unwrap();
        assert_eq!(closed_notice(&db).await.unwrap(), None);
        dismiss_notice(&db, "v1.2.0".into()).await.unwrap();
        drop(db);
        let db = Database::open(&data, &library).unwrap();
        assert_eq!(closed_notice(&db).await.unwrap().as_deref(), Some("v1.2.0"));
    }

    #[test]
    fn only_a_higher_release_tag_is_newer() {
        assert!(newer("v1.10.0", "1.9.3"));
        assert!(newer("v2.0.0", "1.12.4"));
        assert!(!newer("v1.9.3", "1.9.3"));
        assert!(!newer("v1.9.2", "1.9.3"));
        assert!(!newer("v1.9.3", "development"));
        assert!(!newer("nightly", "1.9.3"));
    }

    #[test]
    fn an_unreachable_github_reports_no_newer_version() {
        let shown = answer("1.9.3", None, true);
        assert_eq!(shown["newer"], false);
        assert_eq!(shown["latest"], Value::Null);
    }

    #[test]
    fn a_newer_release_comes_with_its_notes() {
        let release = json!({"tag_name": "v1.10.0", "body": "**New**\n- A thing"});
        let shown = answer("1.9.3", Some(&release), false);
        assert_eq!(shown["newer"], true);
        assert_eq!(shown["notes"], "**New**\n- A thing");
        assert_eq!(shown["installs"], false);
        // GitHub sends null for a release without notes.
        let bare = json!({"tag_name": "v1.10.0", "body": null});
        assert_eq!(answer("1.9.3", Some(&bare), false)["notes"], "");
    }

    /// Answers each install with the next of `results`, after reporting 40%.
    struct Fake {
        results: Mutex<Vec<std::result::Result<bool, String>>>,
        go: Arc<tokio::sync::Semaphore>,
        restarts: Arc<AtomicUsize>,
    }

    impl Updater for Fake {
        fn install(&self, progress: Box<dyn Fn(u8) + Send + Sync>) -> Pending<bool> {
            let result = self.results.lock().unwrap().remove(0);
            let go = self.go.clone();
            Box::pin(async move {
                progress(40);
                go.acquire().await.unwrap().forget();
                result
            })
        }
        fn restart(&self) {
            self.restarts.fetch_add(1, Ordering::Relaxed);
        }
    }

    async fn reaches(installer: &Installer, wanted: Install) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while installer.state() != wanted {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("still {:?}, not {wanted:?}", installer.state()));
    }

    #[tokio::test]
    async fn a_failed_install_can_be_tried_again_and_only_a_finished_one_restarts() {
        let go = Arc::new(tokio::sync::Semaphore::new(0));
        let restarts = Arc::new(AtomicUsize::new(0));
        let installer = Installer::new(Box::new(Fake {
            results: Mutex::new(vec![Err("offline".into()), Ok(false), Ok(true)]),
            go: go.clone(),
            restarts: restarts.clone(),
        }));

        for outcome in [Install::Failed, Install::NotReadyYet, Install::Ready] {
            assert!(installer.restart().is_err());
            installer.start();
            reaches(&installer, Install::Installing { percent: 40 }).await;
            // A second click while it runs must not start another install.
            assert_eq!(installer.start(), Install::Installing { percent: 40 });
            go.add_permits(1);
            reaches(&installer, outcome).await;
        }

        assert_eq!(installer.start(), Install::Ready);
        installer.restart().unwrap();
        installer.restart().unwrap();
        assert_eq!(restarts.load(Ordering::Relaxed), 1);
    }
}

use crate::{
    db::{read_setting, write_setting, Database, OWNER_ID},
    Error, Result,
};
use axum::{
    extract::{rejection::JsonRejection, DefaultBodyLimit, State},
    routing::put,
    Json, Router,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const KEY: &str = "device.webPreferencesTransitionV1";
const VIDEO_SOUND: &str = "device.videoSound";

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Transition {
    pub appearance: Option<Appearance>,
    pub setup: Option<Setup>,
    gallery_sort: Option<String>,
    explore_unread: Option<bool>,
    dismissed_release: Option<String>,
    video_sound: Option<LegacyVideoSound>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LegacyVideoSound {
    volume: Option<f64>,
    muted: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct VideoSound {
    pub volume: f64,
    pub muted: bool,
}

impl Default for VideoSound {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
        }
    }
}

impl VideoSound {
    pub fn load(connection: &Connection) -> Result<Self> {
        let saved: Option<Self> =
            serde_json::from_value(read_setting(connection, VIDEO_SOUND, &Value::Null)?)
                .map_err(|error| Error::Storage(error.to_string()))?;
        let sound = saved.unwrap_or_default();
        if !(0.0..=1.0).contains(&sound.volume) {
            return Err(Error::Storage("Invalid saved video volume.".into()));
        }
        Ok(sound)
    }

    pub fn save(self, connection: &Connection) -> Result<()> {
        if !(0.0..=1.0).contains(&self.volume) {
            return Err(Error::Invalid(
                "Video volume must be between zero and one.".into(),
            ));
        }
        write_setting(connection, VIDEO_SOUND, &json!(self))
    }
}

fn valid_release_notice(tag: &str) -> bool {
    if tag.len() > 64 {
        return false;
    }
    if let Some(number) = tag.strip_prefix("build ") {
        return number
            .parse::<i32>()
            .is_ok_and(|build| build > 0 && build.to_string() == number);
    }
    crate::app_update::parse(tag).is_some()
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Appearance {
    mode: String,
    accent: String,
    quick_actions: QuickActions,
    hidden_sections: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QuickActions {
    gallery: String,
    explore: String,
    file: String,
    post: String,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Hint {
    Sources,
    Backup,
    Matching,
    Blacklist,
    Extra,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Setup {
    pub first_launch: Option<u64>,
    pub closed: std::collections::BTreeSet<Hint>,
}

impl Appearance {
    fn valid(&self) -> bool {
        let has_accent = self.accent == "blue"
            || self.accent.strip_prefix("tint-").is_some_and(|index| {
                index
                    .parse::<u8>()
                    .is_ok_and(|value| value < 12 && index == value.to_string())
            });
        matches!(self.mode.as_str(), "light" | "dark" | "system")
            && has_accent
            && matches!(self.quick_actions.gallery.as_str(), "add" | "sync" | "none")
            && matches!(
                self.quick_actions.explore.as_str(),
                "unread" | "subscribe" | "none"
            )
            && matches!(
                self.quick_actions.file.as_str(),
                "share" | "vote" | "delete" | "keep" | "none"
            )
            && matches!(
                self.quick_actions.post.as_str(),
                "favorite" | "vote" | "share" | "none"
            )
            && self.hidden_sections.len() <= 6
            && self.hidden_sections.iter().all(|section| {
                matches!(
                    section.as_str(),
                    "pools" | "related" | "description" | "tags" | "comments" | "info"
                )
            })
    }
}

fn load(value: Value) -> Result<Option<Transition>> {
    serde_json::from_value(value)
        .map_err(|_| Error::Storage("Invalid saved device preferences transition.".into()))
}

/// Restore choices the legacy shell exported into this database. An explicit native
/// choice, including the default, takes precedence over the web transition.
pub async fn inherit(db: &Database) -> Result<Option<Transition>> {
    db.call(|connection| {
        let Some(snapshot) = load(read_setting(connection, KEY, &Value::Null)?)? else {
            return Ok(None);
        };
        let transaction = connection.transaction()?;
        inherit_views(&transaction, &snapshot)?;
        transaction.commit()?;
        Ok(Some(snapshot))
    })
    .await
}

fn inherit_views(connection: &Connection, snapshot: &Transition) -> Result<()> {
    let video_sound = snapshot.video_sound.map(|sound| {
        json!(VideoSound {
            volume: sound.volume.unwrap_or_else(|| VideoSound::default().volume),
            muted: sound.muted.unwrap_or_default(),
        })
    });
    for (key, value) in [
        (VIDEO_SOUND, video_sound),
        (
            crate::files::GALLERY_ORDER,
            snapshot.gallery_sort.as_deref().map(Value::from),
        ),
        (
            crate::explore::UNREAD_ONLY,
            snapshot.explore_unread.map(Value::from),
        ),
        (
            crate::app_update::CLOSED_NOTICE,
            snapshot.dismissed_release.as_deref().map(Value::from),
        ),
    ] {
        if let Some(value) = value {
            connection.execute(
                "INSERT INTO user_settings (user_id, key, value) VALUES (?1, ?2, ?3)
                 ON CONFLICT(user_id, key) DO NOTHING",
                params![OWNER_ID, key, value.to_string()],
            )?;
        }
    }
    Ok(())
}

pub(crate) fn routes() -> Router<Database> {
    Router::new().route(
        "/device/preferences/transition",
        put(write).layer(DefaultBodyLimit::max(4096)),
    )
}

async fn write(
    State(db): State<Database>,
    input: std::result::Result<Json<Transition>, JsonRejection>,
) -> Result<Json<Value>> {
    let invalid = || Error::Invalid("Send valid device preferences.".into());
    let Json(update) = input.map_err(|_| invalid())?;
    if update
        .appearance
        .as_ref()
        .is_some_and(|value| !value.valid())
        || update
            .setup
            .as_ref()
            .and_then(|value| value.first_launch)
            .is_some_and(|timestamp| {
                timestamp == 0 || timestamp > chrono::Utc::now().timestamp_millis().max(0) as u64
            })
    {
        return Err(invalid());
    }
    if update
        .gallery_sort
        .as_deref()
        .is_some_and(|order| !matches!(order, "rated" | "mtime_desc" | "mtime_asc" | "random"))
        || update
            .dismissed_release
            .as_deref()
            .is_some_and(|tag| !valid_release_notice(tag))
        || update
            .video_sound
            .and_then(|sound| sound.volume)
            .is_some_and(|volume| !(0.0..=1.0).contains(&volume))
    {
        return Err(invalid());
    }
    let mut update = update;
    update.video_sound = update
        .video_sound
        .filter(|sound| *sound != LegacyVideoSound::default());
    if update == Transition::default() {
        return Ok(Json(json!({"ok": true})));
    }
    db.call(move |connection| {
        let previous = read_setting(connection, KEY, &Value::Null)?;
        let saved = load(previous.clone())?.unwrap_or_default();
        let value = serde_json::to_value(Transition {
            appearance: update.appearance.or(saved.appearance),
            setup: update.setup.or(saved.setup),
            gallery_sort: update.gallery_sort.or(saved.gallery_sort),
            explore_unread: update.explore_unread.or(saved.explore_unread),
            dismissed_release: update.dismissed_release.or(saved.dismissed_release),
            video_sound: match (update.video_sound, saved.video_sound) {
                (Some(update), Some(saved)) => Some(LegacyVideoSound {
                    volume: update.volume.or(saved.volume),
                    muted: update.muted.or(saved.muted),
                }),
                (update, saved) => update.or(saved),
            },
        })
        .map_err(|error| Error::Storage(error.to_string()))?;
        if value != previous {
            write_setting(connection, KEY, &value)?;
        }
        Ok(())
    })
    .await?;
    Ok(Json(json!({"ok": true})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::State;
    use serde_json::json;

    fn web_appearance() -> Value {
        json!({
            "appearance": {
                "mode": "light", "accent": "blue",
                "quickActions": {"gallery": "sync", "explore": "unread", "file": "keep", "post": "share"},
                "hiddenSections": ["tags", "info"]
            }
        })
    }

    #[tokio::test]
    async fn a_web_snapshot_survives_reopen_and_partial_updates() {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path().join("data");
        let library = directory.path().join("library");
        let db = Database::open(&data, &library).unwrap();
        let appearance: Transition = serde_json::from_value(web_appearance()).unwrap();
        assert_eq!(
            write(State(db.clone()), Ok(Json(appearance.clone())))
                .await
                .unwrap()
                .0,
            json!({"ok": true})
        );
        let setup: Transition =
            serde_json::from_value(json!({"setup":{"firstLaunch":42_000,"closed":["extra"]}}))
                .unwrap();
        assert_eq!(
            write(State(db.clone()), Ok(Json(setup.clone())))
                .await
                .unwrap()
                .0,
            json!({"ok": true})
        );
        drop(db);
        let reopened = Database::open(&data, &library).unwrap();
        let saved = inherit(&reopened).await.unwrap().unwrap();
        assert_eq!(saved.appearance, appearance.appearance);
        assert_eq!(saved.setup, setup.setup);
    }

    #[tokio::test]
    async fn initializes_missing_view_choices_but_keeps_explicit_native_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open(
            &directory.path().join("data"),
            &directory.path().join("library"),
        )
        .unwrap();
        let legacy = serde_json::from_value(json!({
            "gallerySort": "mtime_asc", "exploreUnread": true, "dismissedRelease": "v1.2.3"
        }))
        .unwrap();
        assert_eq!(
            write(State(db.clone()), Ok(Json(legacy))).await.unwrap().0,
            json!({"ok": true})
        );
        assert_eq!(
            db.read(crate::files::gallery_order).await.unwrap(),
            "mtime_desc"
        );

        db.call(|connection| {
            crate::explore::ExploreReadPreferences::save_unread(connection, false)
        })
        .await
        .unwrap();
        inherit(&db).await.unwrap();
        assert_eq!(
            db.read(crate::files::gallery_order).await.unwrap(),
            "mtime_asc"
        );
        assert!(
            !db.read(crate::explore::ExploreReadPreferences::load)
                .await
                .unwrap()
                .unread_only
        );
        assert_eq!(
            crate::app_update::closed_notice(&db)
                .await
                .unwrap()
                .as_deref(),
            Some("v1.2.3")
        );

        db.call(|connection| crate::files::save_gallery_order(connection, "mtime_desc"))
            .await
            .unwrap();
        inherit(&db).await.unwrap();
        assert_eq!(
            db.read(crate::files::gallery_order).await.unwrap(),
            "mtime_desc"
        );
    }

    #[tokio::test]
    async fn restores_zero_volume_and_independent_mute_and_keeps_native_changes() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open(
            &directory.path().join("data"),
            &directory.path().join("library"),
        )
        .unwrap();
        assert_eq!(
            db.read(VideoSound::load).await.unwrap(),
            VideoSound::default()
        );
        for payload in [
            json!({"videoSound": {"volume": 0.0, "muted": true}, "dismissedRelease": "build 42"}),
            json!({"videoSound": {"muted": false}}),
        ] {
            assert_eq!(
                write(
                    State(db.clone()),
                    Ok(Json(serde_json::from_value(payload).unwrap())),
                )
                .await
                .unwrap()
                .0,
                json!({"ok": true})
            );
        }
        inherit(&db).await.unwrap();
        assert_eq!(
            db.read(VideoSound::load).await.unwrap(),
            VideoSound {
                volume: 0.0,
                muted: false
            }
        );
        assert_eq!(
            crate::app_update::closed_notice(&db)
                .await
                .unwrap()
                .as_deref(),
            Some("build 42")
        );

        db.call(|connection| VideoSound::default().save(connection))
            .await
            .unwrap();
        inherit(&db).await.unwrap();
        assert_eq!(
            db.read(VideoSound::load).await.unwrap(),
            VideoSound::default()
        );
    }

    #[tokio::test]
    async fn rejects_bad_video_levels_and_noncanonical_play_build_numbers() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open(
            &directory.path().join("data"),
            &directory.path().join("library"),
        )
        .unwrap();
        for payload in [
            json!({"videoSound": {"volume": -0.5}}),
            json!({"videoSound": {"volume": 1.01}}),
            json!({"dismissedRelease": "build 0"}),
            json!({"dismissedRelease": "build 012"}),
            json!({"dismissedRelease": "build 2147483648"}),
        ] {
            assert!(write(
                State(db.clone()),
                Ok(Json(serde_json::from_value(payload).unwrap()))
            )
            .await
            .is_err());
        }
        assert!(db
            .call(|conn| VideoSound {
                volume: f64::NAN,
                muted: true
            }
            .save(conn))
            .await
            .is_err());
        assert_eq!(inherit(&db).await.unwrap(), None);
    }

    #[tokio::test]
    async fn rejects_fields_and_settings_that_cannot_be_device_choices() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open(
            &directory.path().join("data"),
            &directory.path().join("library"),
        )
        .unwrap();
        let mut payload = web_appearance();
        payload["appearance"]["quickActions"]["gallery"] = json!("delete");
        let value: Transition = serde_json::from_value(payload).unwrap();
        assert!(write(State(db.clone()), Ok(Json(value))).await.is_err());
        assert_eq!(inherit(&db).await.unwrap(), None);
        assert!(serde_json::from_value::<Transition>(json!({"password":"unrelated"})).is_err());
    }
}

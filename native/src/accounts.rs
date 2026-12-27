pub mod form;
use gooncave_core::{db::Database, AccountDetection, AccountWrite};
use serde::Deserialize;
use serde_json::Value;

pub use gooncave_core::AccountRemoval as Removal;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub base_url: String,
    pub username: Option<String>,
    pub has_api_key: bool,
    pub has_session_cookie: bool,
    pub is_preset: bool,
    pub preset_key: Option<String>,
    pub enabled: bool,
    pub site_auto_sync_midnight: bool,
    pub site_reverse_sync_enabled: bool,
    pub site_auto_fav_enabled: bool,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
    pub engine_credential_schema: String,
    pub engine_supports_session_cookie: bool,
    pub browser_sign_in: Option<String>,
    pub access: Access,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Access {
    pub read: AccessState,
    pub favorites: Option<AccessState>,
    pub login: Option<AccessState>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AccessState {
    pub state: String,
    pub message: Option<String>,
}

impl Access {
    pub(crate) fn apply_check(&mut self, checked: &Self) {
        for (saved, result) in [
            (Some(&mut self.read), Some(&checked.read)),
            (self.favorites.as_mut(), checked.favorites.as_ref()),
            (self.login.as_mut(), checked.login.as_ref()),
        ] {
            if let (Some(saved), Some(result)) = (saved, result) {
                if saved.state != "missing" {
                    saved.clone_from(result);
                }
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Catalog {
    pub engines: Vec<Engine>,
    pub presets: Vec<Preset>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Engine {
    #[serde(rename = "type")]
    pub engine: String,
    pub credential_schema: String,
    pub default_capabilities: Capabilities,
    pub supported_explore_sorts: Vec<String>,
    pub supports_explore_tag_search: bool,
    pub supports_session_cookie: bool,
    pub supports_relations: bool,
    pub supports_pools: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub favorites: bool,
    pub tags: bool,
    pub source_match: bool,
    pub search: bool,
    pub vote: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub key: String,
    pub name: String,
    pub engine: String,
    pub base_url: String,
}

#[derive(Clone, Debug)]
pub enum Detection {
    Found(DetectedEngine),
    Unknown(UnknownEngine),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedEngine {
    pub engine: String,
    pub confidence: String,
    pub credential_schema: String,
    pub default_capabilities: Capabilities,
    pub supports_session_cookie: bool,
    pub attempts: Vec<DetectionAttempt>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct UnknownEngine {
    pub message: String,
    pub tried: Vec<String>,
    pub attempts: Vec<DetectionAttempt>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DetectionAttempt {
    pub engine: String,
    pub status: String,
}

pub fn catalog() -> Result<Catalog, String> {
    serde_json::from_value(gooncave_core::account_catalog()).map_err(|error| error.to_string())
}

pub async fn list(db: &Database) -> Result<Vec<Site>, String> {
    gooncave_core::account_sites(db)
        .await
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|site| serde_json::from_value(site).map_err(|error| error.to_string()))
        .collect()
}

fn written(result: AccountWrite) -> Result<Site, String> {
    match result {
        AccountWrite::Saved(site) => {
            serde_json::from_value(site).map_err(|error| error.to_string())
        }
        AccountWrite::Duplicate => Err("A site with this address already exists.".into()),
        AccountWrite::Missing => Err("Site not found.".into()),
    }
}

pub async fn create(db: &Database, config: Value) -> Result<Site, String> {
    written(
        gooncave_core::account_create(db, config)
            .await
            .map_err(|error| error.to_string())?,
    )
}

pub async fn update(db: &Database, id: String, patch: Value) -> Result<Site, String> {
    written(
        gooncave_core::account_update(db, id, patch)
            .await
            .map_err(|error| error.to_string())?,
    )
}

pub async fn removal(db: &Database, id: String) -> Result<Removal, String> {
    gooncave_core::account_removal(db, id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Site not found.".into())
}

pub async fn remove(db: &Database, id: String, delete_downloaded: bool) -> Result<(), String> {
    gooncave_core::account_remove(db, id, delete_downloaded)
        .await
        .map_err(|error| error.to_string())?
        .then_some(())
        .ok_or_else(|| "Site not found.".into())
}

pub async fn detect(base: &str) -> Result<Detection, String> {
    match gooncave_core::account_detect(base)
        .await
        .map_err(|error| error.to_string())?
    {
        AccountDetection::Found(value) => serde_json::from_value(value)
            .map(Detection::Found)
            .map_err(|error| error.to_string()),
        AccountDetection::Unknown(value) => serde_json::from_value(value)
            .map(Detection::Unknown)
            .map_err(|error| error.to_string()),
    }
}

pub async fn test(db: &Database, id: String) -> Result<Access, String> {
    let access = gooncave_core::account_test(db, id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or("Site not found.")?;
    serde_json::from_value(access).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn account_config_preserves_public_state_and_clears_only_requested_secrets() {
        let root = tempfile::tempdir().unwrap();
        let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
        let config = json!({
            "name": "Fixture Site",
            "engine": "gelbooru",
            "baseUrl": "https://gallery.example.invalid/",
            "username": "fixture",
            "apiKey": "fixture-key",
            "sessionCookie": "fixture-cookie",
            "enabled": false
        });
        let saved = create(&db, config.clone()).await.unwrap();
        assert_eq!(saved.base_url, "https://gallery.example.invalid");
        assert!(saved.has_api_key && saved.has_session_cookie);
        assert!(saved.site_auto_sync_midnight && saved.site_auto_fav_enabled);
        assert!(!saved.enabled);
        assert!(create(&db, config)
            .await
            .unwrap_err()
            .contains("already exists"));
        let public = gooncave_core::account_sites(&db).await.unwrap();
        assert!(public[0].get("apiKey").is_none());
        assert!(public[0].get("sessionCookie").is_none());

        let saved = update(
            &db,
            saved.id,
            json!({"siteAutoFavEnabled": false, "apiKey": null}),
        )
        .await
        .unwrap();
        assert!(saved.has_session_cookie && !saved.has_api_key && !saved.site_auto_fav_enabled);

        let saved = update(
            &db,
            saved.id,
            json!({"baseUrl": "https://new.example.invalid"}),
        )
        .await
        .unwrap();
        assert!(!saved.has_api_key && !saved.has_session_cookie);
        assert!(update(&db, saved.id.clone(), Value::Null).await.is_err());
        assert_eq!(list(&db).await.unwrap()[0].id, saved.id);

        let counts = removal(&db, saved.id.clone()).await.unwrap();
        assert_eq!((counts.online_only, counts.downloaded), (0, 0));
        remove(&db, saved.id.clone(), false).await.unwrap();
        assert!(list(&db).await.unwrap().is_empty());
        assert!(removal(&db, saved.id.clone()).await.is_err());
        assert!(test(&db, saved.id).await.is_err());
    }

    #[tokio::test]
    async fn known_presets_detect_without_probing() {
        let catalog = catalog().unwrap();
        let preset = catalog
            .presets
            .iter()
            .find(|p| p.key == "DANBOORU")
            .unwrap();
        let catalog_engine = catalog
            .engines
            .iter()
            .find(|e| e.engine == preset.engine)
            .unwrap();
        let Detection::Found(detected) = detect(&preset.base_url).await.unwrap() else {
            panic!("Known site was not recognized");
        };
        assert_eq!(detected.confidence, "hostname");
        assert!(detected.attempts.is_empty());
        assert_eq!(detected.engine, preset.engine);
        assert_eq!(detected.credential_schema, catalog_engine.credential_schema);
        assert!(detect("file:///tmp/fixture").await.is_err());
    }
}

#[test]
fn access_keeps_missing_credentials_and_unsupported_facets_after_a_check() {
    let state = |s: &str| AccessState {
        state: s.into(),
        message: None,
    };
    let mut saved = Access {
        read: state("unknown"),
        favorites: Some(state("missing")),
        login: None,
    };
    let checked = Access {
        read: state("refused"),
        favorites: Some(state("ok")),
        login: Some(state("ok")),
    };
    saved.apply_check(&checked);
    assert_eq!(saved.read.state, "refused");
    assert_eq!(saved.favorites.as_ref().unwrap().state, "missing");
    assert!(saved.login.is_none());
}

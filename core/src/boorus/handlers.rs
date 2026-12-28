//! The booru site routes: create, update, remove, sign in, test and detect.

use super::*;

pub enum AccountWrite {
    Saved(Value),
    Duplicate,
    Missing,
}

fn write_response(result: AccountWrite) -> Response {
    match result {
        AccountWrite::Saved(site) => Json(json!({"site":site})).into_response(),
        AccountWrite::Duplicate => (
            StatusCode::CONFLICT,
            Json(json!({"error":"A site with this address already exists."})),
        )
            .into_response(),
        AccountWrite::Missing => crate::files::not_found("Site"),
    }
}

pub(super) async fn create(
    State(db): State<Database>,
    p: std::result::Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Response> {
    Ok(write_response(account_create(&db, payload(p)?).await?))
}

pub async fn account_create(db: &Database, v: Value) -> Result<AccountWrite> {
    validate(&v, true)?;
    let id = uuid::Uuid::new_v4().to_string();
    let return_id = id.clone();
    let duplicate=db.call(move|c|{
 let tx=c.transaction()?;let base=text(&v,"baseUrl",2000,true)?.unwrap().trim_end_matches('/').to_owned();
 let count:i64=tx.query_row("SELECT count(*) FROM user_booru_sites WHERE user_id=?1",[OWNER_ID],|r|r.get(0))?;
 if count>=MAX_SITES as i64{return Err(Error::Invalid(format!("Use at most {MAX_SITES} booru sites.")));}
 let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM user_booru_sites WHERE user_id=?1 AND base_url=?2)",params![OWNER_ID,base],|r|r.get(0))?;
 if exists{return Ok(true);}
 let order:i64=tx.query_row("SELECT COALESCE(MAX(sort_order)+1,0) FROM user_booru_sites WHERE user_id=?1",[OWNER_ID],|r|r.get(0))?;
 let engine=text(&v,"engine",30,true)?;
 // A known site keeps its preset key when added by hand: favorites, read marks and sync records
 // name it by that key, and under its own id they would look missing and download again.
 let preset=presets().as_array().into_iter().flatten().find(|p|p["baseUrl"]==base.as_str()&&p["engine"].as_str()==engine.as_deref()).and_then(|p|p["key"].as_str()).map(str::to_owned);
 tx.execute(&format!("INSERT INTO user_booru_sites (id,user_id,name,engine,base_url,username,api_key,session_cookie,is_preset,preset_key,enabled,sort_order,site_auto_sync_midnight,site_reverse_sync_enabled,site_auto_fav_enabled,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?14,?15,?9,?10,?11,?12,?13,{NOW},{NOW})"),params![id,OWNER_ID,text(&v,"name",100,true)?,engine,base,text(&v,"username",100,false)?,crate::credentials::seal(text(&v,"apiKey",4096,false)?)?,crate::credentials::seal(text(&v,"sessionCookie",8192,false)?)?,v["enabled"].as_bool().unwrap_or(true),order,v["siteAutoSyncMidnight"].as_bool().unwrap_or(true),v["siteReverseSyncEnabled"].as_bool().unwrap_or(false),v["siteAutoFavEnabled"].as_bool().unwrap_or(true),preset.is_some(),preset])?;
 tx.commit()?;Ok(false)}).await?;
    if duplicate {
        return Ok(AccountWrite::Duplicate);
    }
    Ok(site(db, return_id)
        .await?
        .map_or(AccountWrite::Missing, |row| AccountWrite::Saved(row.public)))
}
pub(super) async fn update(
    State(db): State<Database>,
    Path(id): Path<String>,
    p: std::result::Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Response> {
    Ok(write_response(account_update(&db, id, payload(p)?).await?))
}

pub async fn account_update(db: &Database, id: String, v: Value) -> Result<AccountWrite> {
    validate(&v, false)?;
    db.call(move |c| {
        let tx = c.transaction()?;
        let current = tx.query_row(
            "SELECT base_url,is_preset FROM user_booru_sites WHERE id=?1 AND user_id=?2",
            params![id, OWNER_ID],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
        ).optional()?;
        let Some((existing_base, is_preset)) = current else {
            return Ok(AccountWrite::Missing);
        };
        if !is_preset {
            if let Some(base) = text(&v, "baseUrl", 2000, false)? {
                let base = base.trim_end_matches('/');
                let conflict: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM user_booru_sites WHERE user_id=?1 AND id<>?2 AND base_url=?3)",
                    params![OWNER_ID, id, base],
                    |r| r.get(0),
                )?;
                if conflict {
                    return Ok(AccountWrite::Duplicate);
                }
                tx.execute(
                    "UPDATE user_booru_sites SET base_url=?1 WHERE id=?2 AND user_id=?3",
                    params![base, id, OWNER_ID],
                )?;
                // Compare within this transaction so a concurrent edit cannot move old credentials.
                if !crate::booru_http::same_origin(&existing_base, base) {
                    tx.execute(
                        "UPDATE user_booru_sites SET api_key=NULL,session_cookie=NULL WHERE id=?1 AND user_id=?2",
                        params![id, OWNER_ID],
                    )?;
                }
            }
            if let Some(engine) = text(&v, "engine", 30, false)? {
                tx.execute(
                    "UPDATE user_booru_sites SET engine=?1 WHERE id=?2 AND user_id=?3",
                    params![engine, id, OWNER_ID],
                )?;
            }
        }
        for (key, column, max) in [
            ("name", "name", 100), ("username", "username", 100),
            ("apiKey", "api_key", 4096), ("sessionCookie", "session_cookie", 8192),
        ] {
            if v.get(key).is_some() {
                let value = text(&v, key, max, key == "name")?;
                let value = if matches!(column, "api_key" | "session_cookie") {
                    crate::credentials::seal(value)?
                } else {
                    value
                };
                tx.execute(
                    &format!("UPDATE user_booru_sites SET {column}=?1 WHERE id=?2 AND user_id=?3"),
                    params![value, id, OWNER_ID],
                )?;
            }
        }
        for (key, column) in [
            ("enabled", "enabled"), ("siteAutoSyncMidnight", "site_auto_sync_midnight"),
            ("siteReverseSyncEnabled", "site_reverse_sync_enabled"),
            ("siteAutoFavEnabled", "site_auto_fav_enabled"),
        ] {
            if let Some(value) = v[key].as_bool() {
                tx.execute(
                    &format!("UPDATE user_booru_sites SET {column}=?1 WHERE id=?2 AND user_id=?3"),
                    params![value, id, OWNER_ID],
                )?;
            }
        }
        // What the site answered was about the old address or credentials.
        if ["baseUrl", "engine", "username", "apiKey", "sessionCookie"]
            .iter().any(|key| v.get(*key).is_some())
        {
            access::forget(&tx, &id)?;
        }
        tx.execute(
            &format!("UPDATE user_booru_sites SET updated_at={NOW} WHERE id=?1 AND user_id=?2"),
            params![id, OWNER_ID],
        )?;
        let saved = tx.query_row(
            "SELECT * FROM user_booru_sites WHERE id=?1 AND user_id=?2",
            params![id, OWNER_ID],
            row,
        )?;
        tx.commit()?;
        Ok(AccountWrite::Saved(saved.public))
    }).await
}

pub struct AccountRemoval {
    pub online_only: usize,
    pub downloaded: usize,
}

pub async fn account_removal(db: &Database, id: String) -> Result<Option<AccountRemoval>> {
    db.call(move |c| {
        Ok(
            crate::site_removal::counts(c, &id)?.map(|counts| AccountRemoval {
                online_only: counts.online_only,
                downloaded: counts.downloaded,
            }),
        )
    })
    .await
}

pub(super) async fn removal(
    State(db): State<Database>,
    Path(id): Path<String>,
) -> Result<Response> {
    let Some(counts) = account_removal(&db, id).await? else {
        return Ok(crate::files::not_found("Site"));
    };
    Ok(
        Json(json!({"onlineOnly":counts.online_only,"downloaded":counts.downloaded}))
            .into_response(),
    )
}
pub(super) async fn remove(
    State(db): State<Database>,
    Path(id): Path<String>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Result<Response> {
    let delete_downloaded = match query.get("downloaded").map(String::as_str) {
        None | Some("keep") => false,
        Some("delete") => true,
        Some(_) => return Err(Error::Invalid("downloaded must be keep or delete.".into())),
    };
    if !account_remove(&db, id, delete_downloaded).await? {
        return Ok(crate::files::not_found("Site"));
    }
    Ok(Json(json!({"ok":true})).into_response())
}

pub async fn account_remove(db: &Database, id: String, delete_downloaded: bool) -> Result<bool> {
    let removed = db
        .call(move |c| {
            let tx = c.transaction()?;
            let removed = crate::site_removal::remove_site(&tx, &id, delete_downloaded)?;
            tx.commit()?;
            Ok(removed)
        })
        .await?;
    let Some(removed) = removed else {
        return Ok(false);
    };
    crate::site_removal::clean_up(db, removed).await?;
    Ok(true)
}
/// Opens the browser engine's sign-in window and returns the session it ended with.
/// The frontend saves it through the normal credential update.
pub(super) async fn sign_in(
    State(db): State<Database>,
    Path(id): Path<String>,
) -> Result<Response> {
    let Some(site) = site(&db, id).await? else {
        return Ok(crate::files::not_found("Site"));
    };
    let result = sign_in_site(&site).await?;
    Ok(Json(match result {
        Some((cookie, username)) => json!({"sessionCookie": cookie, "username": username}),
        None => json!({"sessionCookie": null, "username": null}),
    })
    .into_response())
}

/// Opens the registered browser for a site's sign-in. Closing the window returns `None`.
pub async fn account_sign_in(
    db: &Database,
    id: String,
) -> Result<Option<(String, Option<String>)>> {
    let site = site(db, id)
        .await?
        .ok_or_else(|| Error::Invalid("Site not found.".into()))?;
    sign_in_site(&site).await
}

async fn sign_in_site(site: &Site) -> Result<Option<(String, Option<String>)>> {
    if browser_site(&site.engine, &site.base).is_none() {
        return Err(Error::Invalid(
            "Signing in from GoonCave works only for FurAffinity and Rule34.".into(),
        ));
    }
    let browser = crate::browser::get().ok_or(Error::Unavailable(
        "Signing in from GoonCave needs the GoonCave app. Paste the cookies instead.",
    ))?;
    browser
        .sign_in(booru_engines::website(site))
        .await
        .map_err(Error::Remote)
}
pub(super) async fn test(State(db): State<Database>, Path(id): Path<String>) -> Result<Response> {
    let Some(found) = account_test(&db, id).await? else {
        return Ok(crate::files::not_found("Site"));
    };
    Ok(Json(found).into_response())
}

pub async fn account_test(db: &Database, id: String) -> Result<Option<Value>> {
    let Some(site) = site(db, id).await? else {
        return Ok(None);
    };
    let found = access::check(&booru_http::Transport::default(), &site).await;
    access::record_check(db, &site, &found).await;
    Ok(Some(found))
}
pub(super) async fn detect(
    p: std::result::Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Response> {
    let v = payload(p)?;
    let base = text(&v, "baseUrl", 2000, true)?.unwrap();
    Ok(match account_detect(&base).await? {
        AccountDetection::Found(value) => Json(value).into_response(),
        AccountDetection::Unknown(value) => {
            (StatusCode::UNPROCESSABLE_ENTITY, Json(value)).into_response()
        }
    })
}

pub enum AccountDetection {
    Found(Value),
    Unknown(Value),
}

pub async fn account_detect(base: &str) -> Result<AccountDetection> {
    let base = text(&json!({"baseUrl":base}), "baseUrl", 2000, true)?.unwrap();
    booru_http::url(&base)?;
    if let Some(preset) = presets()
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["baseUrl"].as_str() == Some(base.trim_end_matches('/')))
    {
        let engine = preset["engine"].as_str().unwrap();
        return Ok(AccountDetection::Found(
            json!({"engine":engine,"confidence":"hostname","credentialSchema":schema(engine),"defaultCapabilities":capabilities(engine),"supportsSessionCookie":matches!(engine,"gelbooru"|"furaffinity"),"sample":null,"attempts":[]}),
        ));
    }
    // Detection probes public reads only; credentials are added after the engine is known.
    let transport = booru_http::Transport::default();
    let mut attempts = Vec::new();
    let deadline = tokio::time::Instant::now() + DETECTION_TIMEOUT;
    for engine in ENGINES {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let site = Site {
            id: String::new(),
            name: "Site".into(),
            engine: (*engine).into(),
            base: base.clone(),
            username: None,
            key: None,
            cookie: None,
            enabled: true,
            public: Value::Null,
        };
        match tokio::time::timeout(
            remaining.min(PROBE_TIMEOUT),
            booru_engines::probe(&transport, &site),
        )
        .await
        {
            Ok(Ok(true)) => {
                return Ok(AccountDetection::Found(
                    json!({"engine":engine,"confidence":"probe","credentialSchema":schema(engine),"defaultCapabilities":capabilities(engine),"supportsSessionCookie":matches!(*engine,"gelbooru"|"furaffinity"),"sample":null,"attempts":attempts}),
                ))
            }
            Ok(Ok(false)) => attempts.push(json!({"engine":engine,"status":"no-match"})),
            Ok(Err(_)) | Err(_) => attempts.push(json!({"engine":engine,"status":"network-error"})),
        }
    }
    Ok(AccountDetection::Unknown(
        json!({"error":"unknown","message":"The site's engine could not be identified. Choose its engine manually.","attempts":attempts,"tried":ENGINES}),
    ))
}

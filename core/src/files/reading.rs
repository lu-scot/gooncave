//! Marking files read and unread.

use super::*;

pub(super) fn read_scope(value: Option<&Value>) -> Result<&'static str> {
    match value.and_then(Value::as_str) {
        Some("file") => Ok("file"),
        Some("post") => Ok("post"),
        Some("opened") => Ok("opened"),
        _ => Err(Error::Invalid("scope must be file, post or opened.".into())),
    }
}

pub(super) async fn mark_read(
    State(database): State<Database>,
    payload: std::result::Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>> {
    let Json(body) =
        payload.map_err(|_| Error::Invalid("Send a JSON body with scope and keys.".into()))?;
    let scope = read_scope(body.get("scope"))?;
    let keys: Vec<String> = body
        .get("keys")
        .and_then(Value::as_array)
        .filter(|keys| (1..=MAX_READ_KEYS).contains(&keys.len()))
        .and_then(|keys| {
            keys.iter()
                .map(|key| key.as_str().filter(|key| (1..=MAX_READ_KEY_LENGTH).contains(&key.len())).map(str::to_owned))
                .collect()
        })
        .ok_or_else(|| Error::Invalid(format!("keys must hold 1 through {MAX_READ_KEYS} strings of 1 through {MAX_READ_KEY_LENGTH} characters.")))?;
    // Explore sends the posts it marked, so History can show them again.
    let posts = match body.get("posts") {
        None | Some(Value::Null) => None,
        Some(Value::Object(posts)) if scope == "post" => Some(posts.clone()),
        Some(_) => {
            return Err(Error::Invalid(
                "posts must map post keys to the posts.".into(),
            ))
        }
    };
    let marked = write_read_marks(&database, scope, keys, posts, false).await?;
    Ok(Json(json!({"marked": marked})))
}

/// Marks one batch using the same read marks and post snapshots as the HTTP API.
pub async fn mark_explore_posts_read(db: &Database, posts: &[crate::ExplorePost]) -> Result<usize> {
    if !(1..=MAX_READ_KEYS).contains(&posts.len()) {
        return Err(Error::Invalid(format!(
            "Mark 1 through {MAX_READ_KEYS} posts at a time."
        )));
    }
    let mut snapshots = serde_json::Map::new();
    for post in posts {
        let key = format!("{}:{}", post.site_id, post.remote_id);
        if post.site_id == crate::read_history::LIBRARY_SITE
            || post.site_id.is_empty()
            || post.site_id.contains(':')
            || post.remote_id.is_empty()
            || key.len() > MAX_READ_KEY_LENGTH
        {
            return Err(Error::Invalid("Supply valid Explore post keys.".into()));
        }
        let value = serde_json::to_value(post)
            .map_err(|_| Error::Storage("Cannot keep an Explore post in History.".into()))?;
        snapshots.insert(key, value);
    }
    let keys = snapshots.keys().cloned().collect();
    write_read_marks(db, "post", keys, Some(snapshots), true).await
}

/// Records opening a Library file, for History's mixed post and file feed.
pub async fn mark_library_opened(db: &Database, file_id: &str) -> Result<()> {
    if !(1..=MAX_READ_KEY_LENGTH).contains(&file_id.len()) {
        return Err(Error::Invalid("Supply a Library file ID.".into()));
    }
    write_read_marks(db, "opened", vec![file_id.to_owned()], None, true)
        .await
        .map(|_| ())
}

async fn write_read_marks(
    database: &Database,
    scope: &'static str,
    keys: Vec<String>,
    posts: Option<serde_json::Map<String, Value>>,
    require_tracking: bool,
) -> Result<usize> {
    let media_key = match posts {
        Some(_) => Some(crate::explore::media_key(database).await?),
        None => None,
    };
    database
        .call(move |connection| {
            let transaction = connection.transaction()?;
            if require_tracking && !crate::settings::read_tracking_enabled(&transaction)? {
                return Ok(0);
            }
            let mut unique = keys;
            unique.sort();
            unique.dedup();
            let mut unusable = 0;
            for key in &unique {
                let post = posts.as_ref().and_then(|posts| posts.get(key)).and_then(|post| {
                    let (site, remote) = key.split_once(':')?;
                    let kept = crate::read_history::snapshot(media_key.as_deref()?, site, remote, post);
                    if kept.is_none() {
                        unusable += 1;
                    }
                    kept
                });
                // Showing a History entry omits its tags. Reopening it must keep the saved search data.
                transaction.execute(
                    &format!("INSERT INTO read_marks (scope, item_key, user_id, read_at, post) VALUES (?1, ?2, ?3, {NOW}, ?4)
                     ON CONFLICT(scope, item_key, user_id) DO UPDATE SET read_at = excluded.read_at,
                       post = CASE WHEN ?5 AND COALESCE(json_array_length(excluded.post, '$.tagNames'), 0) = 0
                                   THEN COALESCE(read_marks.post, excluded.post)
                                   ELSE COALESCE(excluded.post, read_marks.post) END"),
                    params![scope, key, OWNER_ID, post, require_tracking],
                )?;
            }
            if unusable > 0 {
                eprintln!("Read marks: kept {unusable} post(s) out of History; their copy was not a post of that key.");
            }
            transaction.commit()?;
            Ok(unique.len())
        })
        .await
}

pub(super) async fn clear_read(
    State(database): State<Database>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Value>> {
    let scope = read_scope(
        query
            .get("scope")
            .map(|scope| Value::from(scope.as_str()))
            .as_ref(),
    )?;
    database
        .call(move |connection| {
            let cleared = connection.execute(
                "DELETE FROM read_marks WHERE scope = ?1 AND user_id = ?2",
                params![scope, OWNER_ID],
            )?;
            Ok(Json(json!({"cleared": cleared})))
        })
        .await
}

//! Saving searches and following or unfollowing artists.

use super::*;

pub(super) async fn save_tags(State(db): State<Database>, p: Payload) -> Result<Json<Value>> {
    let tags = store::normalize_searches(&body(p)?["tags"])?;
    update_tags(&db, SearchEdit::Replace(tags)).await
}
/// Adds one tag (`tag`, written the way a booru names it) or one whole search (`search`, whose
/// spaces and operators such as `~`, `-` and `score:>5` are kept). A single name that is an artist
/// is followed as an artist instead (see `follows_as_artist`); `artist: true` says the caller
/// already knows it is one.
pub(super) async fn add_tag(State(db): State<Database>, p: Payload) -> Result<Json<Value>> {
    add_entry(&db, body(p)?).await
}

async fn add_entry(db: &Database, body: Value) -> Result<Json<Value>> {
    let entry = if body.get("search").is_some() {
        text(&body, "search", 100)?
    } else {
        crate::tags::normalize(&text(&body, "tag", 100)?)
    };
    let tags = store::normalize_searches(&json!([entry]))?;
    if follows_as_artist(db, &tags[0], body["artist"] == true).await? {
        return set_artist(db, json!({"artist":tags[0]}), true).await;
    }
    update_tags(db, SearchEdit::Append(tags)).await
}
/// Whether `entry` is one plain name (no spaces, `~`, `-` or `:` operators) that FurAffinity can
/// follow and that `hinted` or the tag vocabulary or the library's own tags call an artist.
pub(super) async fn follows_as_artist(db: &Database, entry: &str, hinted: bool) -> Result<bool> {
    if entry.contains([' ', ':']) || entry.starts_with(['-', '~']) || remote::artist(entry).is_err()
    {
        return Ok(false);
    }
    if hinted {
        return Ok(true);
    }
    let tag = entry.to_owned();
    db.call(move |c| {
        Ok(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM tag_categories WHERE tag=?1 AND category='artist')
                OR EXISTS(SELECT 1 FROM file_tags WHERE canonical_tag=?1 AND category='artist')",
            [&tag],
            |r| r.get(0),
        )?)
    })
    .await
}
enum SearchEdit {
    Replace(Vec<String>),
    Append(Vec<String>),
    Remove(String),
    RemoveExact(String),
    Restore {
        search: String,
        following: Vec<String>,
    },
}

struct SearchUpdate {
    tags: Vec<String>,
    artists: Vec<String>,
    following: Vec<String>,
}

async fn update_tags(db: &Database, edit: SearchEdit) -> Result<Json<Value>> {
    let SearchUpdate { tags, artists, .. } = edit_searches(db, edit).await?;
    Ok(Json(json!({"tags": tags, "artists": artists})))
}

async fn edit_searches(db: &Database, edit: SearchEdit) -> Result<SearchUpdate> {
    db.call(move |c| {
        let tx = c.transaction()?;
        let previous = store::searches(&tx)?;
        let mut following = Vec::new();
        let tags = match edit {
            SearchEdit::Replace(tags) => tags,
            SearchEdit::Append(tags) => {
                store::normalize_searches(&json!(previous.iter().chain(&tags).collect::<Vec<_>>()))?
            }
            SearchEdit::Remove(tag) => previous
                .iter()
                .filter(|s| !plain_tag(s) || crate::tags::normalize(s) != tag)
                .cloned()
                .collect(),
            SearchEdit::RemoveExact(search) => {
                let index = previous
                    .iter()
                    .position(|entry| entry == &search)
                    .ok_or_else(|| Error::Invalid("This search is no longer followed.".into()))?;
                following = previous[index + 1..].to_vec();
                let mut next = previous.clone();
                next.remove(index);
                next
            }
            SearchEdit::Restore { search, following } if !previous.contains(&search) => {
                let index = following
                    .iter()
                    .find_map(|candidate| previous.iter().position(|entry| entry == candidate))
                    .unwrap_or(previous.len());
                let mut next = previous.clone();
                next.insert(index, search);
                store::normalize_searches(&json!(next))?
            }
            SearchEdit::Restore { .. } => previous.clone(),
        };
        if previous != tags {
            write_setting(&tx, "subscriptions.tags", &json!(tags))?;
        }
        let artists = store::artists(&tx)?;
        tx.commit()?;
        Ok(SearchUpdate {
            tags,
            artists,
            following,
        })
    })
    .await
}

/// Replaces the saved search list using the same normalization as the Settings text editor.
pub async fn save_subscription_searches(db: &Database, searches: &[String]) -> Result<()> {
    let searches = store::normalize_searches(&json!(searches))?;
    edit_searches(db, SearchEdit::Replace(searches)).await?;
    Ok(())
}

/// Removes one whole search and returns its former successors in order for Undo.
pub async fn remove_subscription_search(db: &Database, search: &str) -> Result<Vec<String>> {
    let search = store::normalize_searches(&json!([search]))?.remove(0);
    Ok(edit_searches(db, SearchEdit::RemoveExact(search))
        .await?
        .following)
}

/// Restores a search before its first surviving successor, preserving edits made after removal.
pub async fn restore_subscription_search(
    db: &Database,
    search: &str,
    following: &[String],
) -> Result<()> {
    let search = store::normalize_searches(&json!([search]))?.remove(0);
    edit_searches(
        db,
        SearchEdit::Restore {
            search,
            following: following.to_vec(),
        },
    )
    .await?;
    Ok(())
}

/// Changes one artist locally and queues the shared watchlist sync.
pub async fn set_subscription_artist(db: &Database, artist: &str, followed: bool) -> Result<()> {
    let _ = set_artist(db, json!({"artist": artist}), followed).await?;
    Ok(())
}

pub(super) async fn follow(State(db): State<Database>, p: Payload) -> Result<Json<Value>> {
    set_artist(&db, body(p)?, true).await
}
pub(super) async fn unfollow(State(db): State<Database>, p: Payload) -> Result<Json<Value>> {
    set_artist(&db, body(p)?, false).await
}
/// Adds or removes one artist in GoonCave's list and answers at once; the sync that passes the
/// change on to FurAffinity runs afterwards (see [`sync_watchlists_soon`]).
pub(super) async fn set_artist(db: &Database, v: Value, desired: bool) -> Result<Json<Value>> {
    let sites = boorus::sites(db).await?;
    change_artist(db, Transport::default(), sites, v, desired).await
}
pub(super) async fn change_artist(
    db: &Database,
    t: Transport,
    sites: Vec<Site>,
    v: Value,
    desired: bool,
) -> Result<Json<Value>> {
    let artist = remote::artist(&text(&v, "artist", 50)?)?.to_lowercase();
    // Not under the `subscriptions` lock, which a running sync holds while it reads a whole
    // watchlist: that sync saves nothing once the list has changed under it, so this change stays.
    db.call(move |c| {
        let tx = c.transaction()?;
        let mut artists = store::artists(&tx)?;
        let before = artists.len();
        if desired {
            if !artists.contains(&artist) {
                if before >= store::MAX_ARTISTS {
                    return Err(Error::Invalid(format!(
                        "Follow at most {} artists.",
                        store::MAX_ARTISTS
                    )));
                }
                artists.push(artist);
            }
        } else {
            artists.retain(|a| *a != artist);
        }
        if artists.len() != before {
            store::save_artists(&tx, &artists)?;
        }
        tx.commit()?;
        Ok(())
    })
    .await?;
    sync_watchlists_soon(db, t, sites);
    overview(db, false).await
}
/// Syncs the FurAffinity watchlists in the background, after any sync already running. Several
/// changes made while one waits share it: it reads the list when it starts.
pub(super) fn sync_watchlists_soon(db: &Database, t: Transport, sites: Vec<Site>) {
    use std::sync::atomic::Ordering;
    if db.watchlist_sync_queued.swap(true, Ordering::SeqCst) {
        return;
    }
    let db = db.clone();
    tokio::spawn(async move {
        let _guard = db.subscriptions.lock().await;
        db.watchlist_sync_queued.store(false, Ordering::SeqCst);
        match sync_artists(&db, &t, &sites).await {
            Ok(errors) => {
                for error in errors {
                    eprintln!("[developer] FurAffinity watchlist sync failed after a follow change for {}: {}", error.site_name, error.error);
                }
            }
            Err(error) => eprintln!(
                "[developer] FurAffinity watchlist sync failed after a follow change: {error}"
            ),
        }
    });
}

fn pill_tags(searches: &[String], artists: &[String]) -> HashSet<String> {
    searches
        .iter()
        .filter(|search| plain_tag(search))
        .chain(artists)
        .map(|name| crate::tags::normalize(name))
        .collect()
}

fn pill_tags_after_write(Json(result): Json<Value>) -> Result<HashSet<String>> {
    #[derive(serde::Deserialize)]
    struct Saved {
        tags: Vec<String>,
        artists: Vec<String>,
    }
    let saved: Saved = serde_json::from_value(result).map_err(|e| Error::Storage(e.to_string()))?;
    Ok(pill_tags(&saved.tags, &saved.artists))
}

/// Returns saved searches as stored, including spaces and search operators.
pub async fn subscription_searches(db: &Database) -> Result<HashSet<String>> {
    db.call(|c| Ok(store::searches(c)?.into_iter().collect()))
        .await
}

/// Returns the tag and artist names that can carry subscription badges.
pub async fn subscription_tags(db: &Database) -> Result<HashSet<String>> {
    db.call(|c| Ok(pill_tags(&store::searches(c)?, &store::artists(c)?)))
        .await
}

/// Appends a search using the same rules as POST /settings/subscriptions/tags.
pub async fn subscribe_search(db: &Database, search: &str) -> Result<HashSet<String>> {
    pill_tags_after_write(add_entry(db, json!({"search":search})).await?)
}

pub async fn set_tag_subscription(
    db: &Database,
    name: &str,
    artist: bool,
    desired: bool,
) -> Result<HashSet<String>> {
    let result = if desired {
        add_entry(db, json!({"tag":name,"artist":artist})).await?
    } else {
        let tag = crate::tags::normalize(name);
        let lookup = tag.clone();
        let followed = db
            .call(move |c| {
                Ok(store::artists(c)?
                    .into_iter()
                    .find(|a| crate::tags::normalize(a) == lookup))
            })
            .await?;
        if let Some(artist) = followed {
            set_artist(db, json!({"artist":artist}), false).await?
        } else {
            update_tags(db, SearchEdit::Remove(tag)).await?
        }
    };
    pill_tags_after_write(result)
}

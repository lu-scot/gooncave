//! Cached reads of searches, posts, text, comments and pools, shared with the subscription feed.

use super::*;

fn post_key(site: &str, id: &str) -> String {
    format!("post:{site}:{id}")
}

pub(crate) async fn saved_post(db: &Database, site: &str, id: &str) -> Result<Option<Value>> {
    let Some(entry) = cache::get(db, &post_key(site, id)).await? else {
        return Ok(None);
    };
    serde_json::from_slice(&entry.bytes)
        .map_err(|_| Error::Storage("A cached post is damaged.".into()))
}

/// One site search, kept as `keep` says.
pub(crate) async fn cached_search(
    db: &Database,
    t: &Transport,
    site: &Site,
    s: &Search,
    keep: Keep,
) -> Result<Vec<Value>> {
    let key = format!("search:{}:{s:?}", site.id);
    let (t, site, s, db2) = (t.clone(), site.clone(), s.clone(), db.clone());
    let found = cache::remember(db, &key, keep, move || async move {
        // Only a search that reached the site says whether reading works, not one from the cache.
        let found = booru_engines::search(&t, &site, &s).await;
        crate::boorus::access::record(&db2, &site, "read", &found).await;
        Ok(json!(found?))
    })
    .await?;
    serde_json::from_value(found).map_err(|_| Error::Storage("A cached search is damaged.".into()))
}
/// `booru_engines::single`, kept as `keep` says. `Keep::Fallback` when the caller needs whether
/// the owner favorited or voted the post; `Keep::Revalidate` for what rarely changes, like its
/// parent and whether it has children.
pub(crate) async fn cached_post(
    db: &Database,
    t: &Transport,
    site: &Site,
    id: &str,
    keep: Keep,
) -> Result<Option<Value>> {
    let key = post_key(&site.id, id);
    let (t, site, id) = (t.clone(), site.clone(), id.to_owned());
    let post = cache::remember(db, &key, keep, move || async move {
        Ok(json!(booru_engines::single(&t, &site, &id).await?))
    })
    .await?;
    Ok((!post.is_null()).then_some(post))
}
fn text_key(site_id: &str, id: &str) -> String {
    format!("text:{site_id}:{id}")
}

/// `post_text_of`, answered from the cache and refreshed after a day.
pub(crate) async fn cached_post_text(
    db: &Database,
    t: &Transport,
    site: &Site,
    id: &str,
) -> Result<Value> {
    let key = text_key(&site.id, id);
    let (t, site, id) = (t.clone(), site.clone(), id.to_owned());
    cache::remember(db, &key, Keep::Revalidate(cache::DAY), move || async move {
        post_text_of(&t, &site, &id).await
    })
    .await
}

/// Reads the saved post text without contacting or refreshing the site.
pub async fn saved_post_text(
    db: &Database,
    site_id: &str,
    id: &str,
) -> Result<Option<ExplorePostText>> {
    let Some(entry) = cache::get(db, &text_key(site_id, id)).await? else {
        return Ok(None);
    };
    match serde_json::from_slice(&entry.bytes) {
        Ok(text) => Ok(Some(text)),
        Err(error) => {
            eprintln!("[developer] A saved post text is damaged: {error}");
            Ok(None)
        }
    }
}
fn comments_key(site: &str, id: &str) -> String {
    format!("comments:{site}:{id}")
}

pub(crate) async fn saved_comments(
    db: &Database,
    site: &str,
    id: &str,
) -> Result<Vec<ExploreComment>> {
    let Some(entry) = cache::get(db, &comments_key(site, id)).await? else {
        return Err(Error::Unavailable("These comments are not saved on this device."));
    };
    serde_json::from_slice(&entry.bytes)
        .map_err(|_| Error::Storage("Cached comments are damaged.".into()))
}

/// A post's comments, answered from the cache and refreshed after an hour.
pub(crate) async fn cached_comments(
    db: &Database,
    t: &Transport,
    site: &Site,
    id: &str,
) -> Result<Vec<ExploreComment>> {
    let key = comments_key(&site.id, id);
    let (t, site, id) = (t.clone(), site.clone(), id.to_owned());
    let comments = cache::remember(
        db,
        &key,
        Keep::Revalidate(cache::HOUR),
        move || async move { Ok(json!(crate::post_comments::fetch(&t, &site, &id).await?)) },
    )
    .await?;
    serde_json::from_value(comments)
        .map_err(|_| Error::Storage("Cached comments are damaged.".into()))
}
fn pools_key(site: &str, id: &str) -> String {
    format!("pools:{site}:{id}")
}

pub(crate) async fn saved_pool_navigators(
    db: &Database,
    site: &str,
    id: &str,
) -> Result<Vec<Value>> {
    let Some(entry) = cache::get(db, &pools_key(site, id)).await? else {
        return Ok(Vec::new());
    };
    serde_json::from_slice(&entry.bytes)
        .map_err(|_| Error::Storage("Cached pools are damaged.".into()))
}

/// `post_pool_navigators`, answered from the cache and refreshed after a day.
pub(crate) async fn cached_pool_navigators(
    db: &Database,
    t: &Transport,
    site: &Site,
    id: &str,
    known: Option<&str>,
) -> Result<Vec<Value>> {
    let key = pools_key(&site.id, id);
    let (t, site, id, known) = (
        t.clone(),
        site.clone(),
        id.to_owned(),
        known.map(str::to_owned),
    );
    let pools = cache::remember(db, &key, Keep::Revalidate(cache::DAY), move || async move {
        Ok(json!(
            post_pool_navigators(&t, &site, &id, known.as_deref()).await?
        ))
    })
    .await?;
    serde_json::from_value(pools).map_err(|_| Error::Storage("Cached pools are damaged.".into()))
}

fn tags_key(site: &str, id: &str) -> String {
    format!("tags:{site}:{id}")
}

pub(super) async fn saved_post_tags(db: &Database, site: &str, id: &str) -> Result<Option<Value>> {
    let Some(entry) = cache::get(db, &tags_key(site, id)).await? else {
        return Ok(None);
    };
    serde_json::from_slice(&entry.bytes)
        .map_err(|_| Error::Storage("A cached post is damaged.".into()))
}

/// A post with the categories and full media address supplied by the detail response.
pub(super) async fn cached_post_tags(
    db: &Database,
    t: &Transport,
    site: &Site,
    id: &str,
) -> Result<Option<Value>> {
    let key = tags_key(&site.id, id);
    let (t, site, id) = (t.clone(), site.clone(), id.to_owned());
    let post = cache::remember(db, &key, Keep::Revalidate(cache::DAY), move || async move {
        Ok(json!(tagged_post(&t, &site, &id).await?))
    })
    .await?;
    Ok((!post.is_null()).then_some(post))
}

pub(crate) async fn tagged_post(
    transport: &Transport,
    site: &Site,
    id: &str,
) -> Result<Option<Value>> {
    let Some(mut post) = booru_engines::single(transport, site, id).await? else {
        return Ok(None);
    };
    with_categories(transport, site, id, &mut post).await?;
    Ok(Some(post))
}

/// Gives `post` its tag categories where the site's API sends every tag as general (gelbooru,
/// Rule34): they are on the post's web page. Other engines' posts already carry them.
pub(crate) async fn with_categories(
    transport: &Transport,
    site: &Site,
    id: &str,
    post: &mut Value,
) -> Result<()> {
    if site.engine == "gelbooru" {
        let mut address = site.clone();
        address.base = booru_engines::website(site);
        let mut url = booru_engines::endpoint(&address, "/index.php")?;
        url.query_pairs_mut()
            .append_pair("page", "post")
            .append_pair("s", "view")
            .append_pair("id", id);
        let html = transport
            .text(url, booru_engines::web_headers(site)?)
            .await?;
        post["tags"] = gel_tags(&html)?;
    }
    Ok(())
}

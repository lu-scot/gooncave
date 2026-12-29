//! The posts a file was saved from: relations, pools, comments and the post text.

use super::*;

/// Remembers whether a post has relatives, so a page of the Gallery knows without asking
/// the site per tile. A post from a page that does not say, like a favorites page read
/// as HTML, leaves what is known. An unchanged answer writes nothing, so it does not sync.
pub(crate) fn save_relations(
    connection: &rusqlite::Connection,
    file_id: &str,
    provider: &str,
    remote_id: &str,
    post: &Value,
) -> rusqlite::Result<()> {
    let Some(children) = post.get("hasChildren").and_then(Value::as_bool) else {
        return Ok(());
    };
    connection.execute(
        &format!(
            "INSERT INTO file_post_relations (file_id, source, remote_id, parent_id, has_children, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, {NOW})
             ON CONFLICT(file_id, source) DO UPDATE SET remote_id = excluded.remote_id, parent_id = excluded.parent_id,
               has_children = excluded.has_children, updated_at = excluded.updated_at
             WHERE remote_id IS NOT excluded.remote_id OR parent_id IS NOT excluded.parent_id OR has_children IS NOT excluded.has_children"
        ),
        rusqlite::params![file_id, provider, remote_id, post["parentId"].as_str(), children],
    )?;
    Ok(())
}

/// The parent/child group of the first post this file was saved from that has one.
pub(super) async fn relations(
    State(database): State<Database>,
    Path(id): Path<String>,
) -> Result<Response> {
    let sites = crate::boorus::sites(&database).await?;
    related_posts(
        &database,
        id,
        &sites,
        &crate::booru_http::Transport::default(),
    )
    .await
}

/// The booru posts a file was saved from, or `None` when the file does not exist.
pub(super) async fn saved_posts(
    database: &Database,
    id: String,
) -> Result<Option<Vec<(String, String)>>> {
    database
        .call(move |connection| {
            if !file_exists(connection, &id)? {
                return Ok(None);
            }
            let mut statement = connection.prepare(
                "SELECT fav.provider, fav.remote_id FROM favorite_items fav
                 JOIN files f ON f.path = fav.file_path WHERE f.id = ?1
                 ORDER BY fav.created_at, fav.remote_id",
            )?;
            let rows = statement
                .query_map([&id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Some(rows))
        })
        .await
}

/// The site a saved post is on. Opening a file must not contact a site the person turned off.
pub(super) fn enabled_site<'a>(
    sites: &'a [crate::boorus::Site],
    provider: &str,
) -> Option<&'a crate::boorus::Site> {
    sites
        .iter()
        .find(|site| site.enabled && crate::booru_favorites::provider(site) == provider)
}

pub(super) async fn related_posts(
    database: &Database,
    id: String,
    sites: &[crate::boorus::Site],
    transport: &crate::booru_http::Transport,
) -> Result<Response> {
    let Some(posts) = related_for(database, id, sites, Some(transport)).await? else {
        return Ok(not_found("File"));
    };
    Ok(Json(json!({"posts": posts})).into_response())
}

pub async fn load_file_relations(
    database: &Database,
    id: String,
    offline: bool,
) -> Result<Vec<crate::ExploreRelatedPost>> {
    let sites = crate::boorus::sites(database).await?;
    let transport = (!offline).then(crate::booru_http::Transport::default);
    let posts = related_for(database, id, &sites, transport.as_ref())
        .await?
        .unwrap_or_default();
    crate::explore::native_related_posts(database, posts).await
}

async fn related_for(
    database: &Database,
    id: String,
    sites: &[crate::boorus::Site],
    transport: Option<&crate::booru_http::Transport>,
) -> Result<Option<Vec<Value>>> {
    let Some(saved) = saved_posts(database, id.clone()).await? else {
        return Ok(None);
    };
    // One booru being down must not hide a group another favorite can still show.
    let mut failure = None;
    for (provider, remote_id) in saved {
        let Some(site) = enabled_site(sites, &provider) else {
            continue;
        };
        // A site without groups would only cost a request, which on a browser-read site waits in a queue.
        if !crate::explore::has_groups(site) {
            continue;
        }
        let result = if let Some(transport) = transport {
            group_of(database, transport, site, &id, &remote_id).await
        } else {
            saved_group_of(database, site, &remote_id).await
        };
        match result {
            Ok(posts) if posts.is_empty() => {}
            Ok(posts) => return Ok(Some(posts)),
            Err(error) => failure = failure.or(Some(error)),
        }
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(Some(Vec::new())),
    }
}

pub(super) async fn group_of(
    database: &Database,
    transport: &crate::booru_http::Transport,
    site: &crate::boorus::Site,
    file_id: &str,
    remote_id: &str,
) -> Result<Vec<Value>> {
    let Some(post) = crate::explore::cached_post(
        database,
        transport,
        site,
        remote_id,
        crate::cache::Keep::Revalidate(crate::cache::DAY),
    )
    .await?
    else {
        return Ok(Vec::new());
    };
    let (file, provider, id, answer) = (
        file_id.to_owned(),
        crate::booru_favorites::provider(site),
        remote_id.to_owned(),
        post.clone(),
    );
    database
        .call(move |c| Ok(save_relations(c, &file, &provider, &id, &answer)?))
        .await?;
    let parent = post["parentId"].as_str().map(str::to_owned);
    let children = post["hasChildren"].as_bool().unwrap_or(false);
    crate::explore::group(database, transport, site, remote_id, parent, children).await
}
async fn saved_group_of(
    database: &Database,
    site: &crate::boorus::Site,
    remote_id: &str,
) -> Result<Vec<Value>> {
    let Some(post) = crate::explore::saved_post(database, &site.id, remote_id).await? else {
        return Ok(Vec::new());
    };
    let parent = post["parentId"].as_str().map(str::to_owned);
    let children = post["hasChildren"].as_bool().unwrap_or(false);
    crate::explore::saved_group(database, site, remote_id, parent, children).await
}

/// The pools of the first post this file was saved from that is in one.
pub(super) async fn pools(
    State(database): State<Database>,
    Path(id): Path<String>,
) -> Result<Response> {
    let sites = crate::boorus::sites(&database).await?;
    file_pools(
        &database,
        id,
        &sites,
        &crate::booru_http::Transport::default(),
    )
    .await
}

pub(super) async fn file_pools(
    database: &Database,
    id: String,
    sites: &[crate::boorus::Site],
    transport: &crate::booru_http::Transport,
) -> Result<Response> {
    let Some(pools) = pools_for(database, id, sites, Some(transport)).await? else {
        return Ok(not_found("File"));
    };
    Ok(Json(json!({"pools": pools})).into_response())
}

pub async fn load_file_pools(
    database: &Database,
    id: String,
    offline: bool,
) -> Result<Vec<crate::ExplorePoolNavigator>> {
    let sites = crate::boorus::sites(database).await?;
    let transport = (!offline).then(crate::booru_http::Transport::default);
    let pools = pools_for(database, id, &sites, transport.as_ref())
        .await?
        .unwrap_or_default();
    crate::explore::native_pool_navigators(pools)
}

async fn pools_for(
    database: &Database,
    id: String,
    sites: &[crate::boorus::Site],
    transport: Option<&crate::booru_http::Transport>,
) -> Result<Option<Vec<Value>>> {
    let Some(saved) = saved_posts(database, id).await? else {
        return Ok(None);
    };
    // One booru being down must not hide a pool another favorite can still show.
    let mut failure = None;
    for (provider, remote_id) in saved {
        let Some(site) = enabled_site(sites, &provider) else {
            continue;
        };
        let result = if let Some(transport) = transport {
            crate::explore::cached_pool_navigators(database, transport, site, &remote_id, None)
                .await
        } else {
            crate::explore::saved_pool_navigators(database, &site.id, &remote_id).await
        };
        match result {
            Ok(pools) if pools.is_empty() => {}
            Ok(pools) => return Ok(Some(pools)),
            Err(error) => failure = failure.or(Some(error)),
        }
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(Some(Vec::new())),
    }
}
/// The comments of every post this file was saved from, by site, without the posts that have none.
pub(super) async fn comments(
    State(database): State<Database>,
    Path(id): Path<String>,
) -> Result<Response> {
    let sites = crate::boorus::sites(&database).await?;
    file_comments(
        &database,
        id,
        &sites,
        &crate::booru_http::Transport::default(),
    )
    .await
}

pub(super) async fn file_comments(
    database: &Database,
    id: String,
    sites: &[crate::boorus::Site],
    transport: &crate::booru_http::Transport,
) -> Result<Response> {
    let Some(comments) = comments_for(database, id, sites, Some(transport)).await? else {
        return Ok(not_found("File"));
    };
    Ok(Json(comments).into_response())
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct FileComments {
    pub supported: bool,
    pub sources: Vec<FileCommentSource>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCommentSource {
    pub site_name: String,
    pub source_url: String,
    pub comments: Vec<crate::ExploreComment>,
}

pub async fn load_file_comments(
    database: &Database,
    id: String,
    offline: bool,
) -> Result<Option<FileComments>> {
    let sites = crate::boorus::sites(database).await?;
    let transport = (!offline).then(crate::booru_http::Transport::default);
    comments_for(database, id, &sites, transport.as_ref()).await
}

async fn comments_for(
    database: &Database,
    id: String,
    sites: &[crate::boorus::Site],
    transport: Option<&crate::booru_http::Transport>,
) -> Result<Option<FileComments>> {
    let Some(saved) = saved_posts(database, id).await? else {
        return Ok(None);
    };
    let mut supported = false;
    let mut sources = Vec::new();
    // One booru being down must not hide the comments another favorite can still show.
    let mut failure = None;
    for (provider, remote_id) in saved {
        let Some(site) = enabled_site(sites, &provider)
            .filter(|site| crate::post_comments::supported(&site.engine))
        else {
            continue;
        };
        supported = true;
        let result = if let Some(transport) = transport {
            crate::explore::cached_comments(database, transport, site, &remote_id).await
        } else {
            crate::explore::saved_comments(database, &site.id, &remote_id).await
        };
        match result {
            Ok(comments) if comments.is_empty() => {}
            Ok(comments) => sources.push(FileCommentSource {
                site_name: site.name.clone(),
                source_url: crate::booru_engines::post_url(site, &remote_id)?,
                comments,
            }),
            // A post removed from the site has no comments; the file is still here.
            Err(error) if crate::booru_http::is_not_found(&error) => {}
            Err(error) => {
                eprintln!(
                    "Cannot read the comments of post {remote_id} on {}: {error}",
                    site.name
                );
                failure = failure.or(Some(error));
            }
        }
    }
    match failure {
        Some(error) if sources.is_empty() => Err(error),
        _ => Ok(Some(FileComments { supported, sources })),
    }
}
/// What the booru said about the first post this file was saved from, as stored at sync time.
pub(super) async fn site_info(
    State(database): State<Database>,
    Path(id): Path<String>,
) -> Result<Response> {
    let Some(info) = stored_site_info(&database, id).await? else {
        return Ok(not_found("File"));
    };
    Ok(Json(json!({ "info": info })).into_response())
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSiteInfo {
    pub engine: String,
    pub uploader: Option<String>,
    pub posted_at: Option<String>,
    pub rating: Option<String>,
    pub score: Option<f64>,
    pub favorites: Option<f64>,
}

pub async fn load_file_site_info(database: &Database, id: String) -> Result<Option<FileSiteInfo>> {
    let info = stored_site_info(database, id).await?.unwrap_or(Value::Null);
    serde_json::from_value(info)
        .map_err(|_| crate::Error::Storage("The saved site info is damaged.".into()))
}

async fn stored_site_info(database: &Database, id: String) -> Result<Option<Value>> {
    database
        .call(move |c| {
            if !file_exists(c, &id)? {
                return Ok(None);
            }
            let stored: Option<String> = c
                .query_row(
                    "SELECT fav.site_info FROM favorite_items fav JOIN files f ON f.path = fav.file_path
                     WHERE f.id = ?1 AND fav.site_info IS NOT NULL
                     ORDER BY fav.created_at, fav.remote_id LIMIT 1",
                    [&id],
                    |row| row.get(0),
                )
                .optional()?;
            let info = stored
                .map(|text| serde_json::from_str::<Value>(&text))
                .transpose()
                .map_err(|_| crate::Error::Storage("The saved site info is damaged.".into()))?;
            Ok(Some(info.unwrap_or(Value::Null)))
        })
        .await
}
pub(super) async fn source_text(
    State(database): State<Database>,
    Path(id): Path<String>,
) -> Result<Response> {
    let sites = crate::boorus::sites(&database).await?;
    file_source_text(
        &database,
        id,
        &sites,
        &crate::booru_http::Transport::default(),
    )
    .await
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSourceText {
    pub site_name: String,
    pub source_url: String,
    pub title: Option<String>,
    pub description: Option<String>,
}

fn source_from_text(
    site: &crate::boorus::Site,
    remote_id: &str,
    title: Option<&str>,
    description: Option<&str>,
) -> Result<Option<FileSourceText>> {
    if title.is_none_or(str::is_empty) && description.is_none_or(str::is_empty) {
        return Ok(None);
    }
    Ok(Some(FileSourceText {
        site_name: site.name.clone(),
        source_url: crate::booru_engines::post_url(site, remote_id)?,
        title: title.map(str::to_owned),
        description: description.map(str::to_owned),
    }))
}

/// Reads only cached descriptions for this file's enabled source sites.
/// Returns `None` for a missing file. A supported source without cached text
/// fails when no other source has text to show.
pub async fn saved_source_text(
    database: &Database,
    id: String,
) -> Result<Option<Vec<FileSourceText>>> {
    let sites = crate::boorus::sites(database).await?;
    saved_sources_for(database, id, &sites).await
}

/// Reads source descriptions through the same cached, revalidating path as the HTTP route.
pub async fn load_source_text(
    database: &Database,
    id: String,
) -> Result<Option<Vec<FileSourceText>>> {
    let sites = crate::boorus::sites(database).await?;
    load_sources_for(
        database,
        id,
        &sites,
        &crate::booru_http::Transport::default(),
    )
    .await
}

pub(super) async fn saved_sources_for(
    database: &Database,
    id: String,
    sites: &[crate::boorus::Site],
) -> Result<Option<Vec<FileSourceText>>> {
    let Some(saved) = saved_posts(database, id).await? else {
        return Ok(None);
    };
    let mut sources = Vec::new();
    let mut missing = false;
    for (provider, remote_id) in saved {
        let Some(site) = enabled_site(sites, &provider) else {
            continue;
        };
        if let Some(text) = crate::explore::saved_post_text(database, &site.id, &remote_id).await? {
            if let Some(source) = source_from_text(
                site,
                &remote_id,
                text.title.as_deref(),
                text.description.as_deref(),
            )? {
                sources.push(source);
            }
        } else if matches!(site.engine.as_str(), "furaffinity" | "e621" | "philomena") {
            missing = true;
        }
    }
    if sources.is_empty() && missing {
        return Err(crate::Error::Unavailable(
            "The description is not saved on this device.",
        ));
    }
    Ok(Some(sources))
}

pub(super) async fn file_source_text(
    database: &Database,
    id: String,
    sites: &[crate::boorus::Site],
    transport: &crate::booru_http::Transport,
) -> Result<Response> {
    let Some(sources) = load_sources_for(database, id, sites, transport).await? else {
        return Ok(not_found("File"));
    };
    Ok(Json(json!({ "sources": sources })).into_response())
}

async fn load_sources_for(
    database: &Database,
    id: String,
    sites: &[crate::boorus::Site],
    transport: &crate::booru_http::Transport,
) -> Result<Option<Vec<FileSourceText>>> {
    let Some(saved) = saved_posts(database, id).await? else {
        return Ok(None);
    };
    let mut sources = Vec::new();
    // One booru being down must not hide the text another favorite can still show.
    let mut failure = None;
    for (provider, remote_id) in saved {
        let Some(site) = enabled_site(sites, &provider) else {
            continue;
        };
        match crate::explore::cached_post_text(database, transport, site, &remote_id).await {
            Ok(text) => {
                if let Some(source) = source_from_text(
                    site,
                    &remote_id,
                    text["title"].as_str(),
                    text["description"].as_str(),
                )? {
                    sources.push(source);
                }
            }
            // A post removed from the site has no text; the file is still here.
            Err(error) if crate::booru_http::is_not_found(&error) => {}
            Err(error) => {
                eprintln!(
                    "Cannot read the text of post {remote_id} on {}: {error}",
                    site.name
                );
                failure = failure.or(Some(error));
            }
        }
    }
    match failure {
        Some(error) if sources.is_empty() => Err(error),
        _ => Ok(Some(sources)),
    }
}

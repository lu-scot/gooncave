use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreSite {
    pub account_revision: String,
    pub base_url: String,
    pub id: String,
    pub name: String,
    pub engine: String,
    pub enabled: bool,
    pub can_favorite: bool,
    pub can_vote: bool,
    pub supports_vote: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExploreQuery {
    pub tags: String,
    pub sort: ExploreSort,
    pub window: ExploreWindow,
    pub date: Option<String>,
    /// None selects all eligible sites. An empty list selects none.
    pub site_ids: Option<Vec<String>>,
    /// Page number on each selected site, starting at one.
    pub page: usize,
    /// Number to request per site.
    pub limit: usize,
}

impl Default for ExploreQuery {
    fn default() -> Self {
        let defaults = Search::default();
        Self {
            tags: String::new(),
            sort: ExploreSort::New,
            window: ExploreWindow::Day,
            date: None,
            site_ids: None,
            page: defaults.page,
            limit: defaults.limit,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExploreSort {
    #[default]
    New,
    Hot,
    Popular,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExploreWindow {
    #[default]
    Day,
    Week,
    Month,
    Year,
    All,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreTag {
    pub tag: String,
    pub category: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorePost {
    pub remote_id: String,
    pub site_id: String,
    pub site_name: String,
    pub engine: String,
    pub source_url: String,
    #[serde(default)]
    pub source_urls: Vec<String>,
    #[serde(default)]
    pub same_look_as: Vec<String>,
    #[serde(default)]
    pub(crate) match_preview_url: Option<String>,
    pub preview_url: Option<String>,
    pub sample_url: Option<String>,
    pub file_url: Option<String>,
    pub motion_thumbnail_url: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub score: Option<f64>,
    pub rating: Option<String>,
    pub created_at: Option<String>,
    pub tags: Vec<ExploreTag>,
    pub title: Option<String>,
    pub description: Option<String>,
    #[serde(skip)]
    description_known: bool,
    pub file_ext: Option<String>,
    pub md5: Option<String>,
    pub file_size: Option<f64>,
    pub uploader: Option<String>,
    pub fav_count: Option<f64>,
    pub comment_count: Option<f64>,
    pub parent_id: Option<String>,
    #[serde(default)]
    pub has_children: bool,
    /// None means the listing omitted the pool list, Some(empty) means none.
    pub pool_ids: Option<Vec<String>>,
    pub read: bool,
    pub favorited: bool,
    pub voted: Option<i8>,
    pub library_file_id: Option<String>,
    pub library_location: Option<String>,
    pub favorite_declined: bool,
}

impl ExplorePost {
    pub(crate) fn from_native_value(value: Value) -> Result<Self> {
        let known = value.get("description").is_some();
        let mut post: Self = serde_json::from_value(value)
            .map_err(|_| Error::Storage("A cached Explore post is damaged.".into()))?;
        post.description_known = known;
        Ok(post)
    }

    pub fn has_matching_preview(&self) -> bool {
        self.match_preview_url.is_some()
    }

    /// Search results can carry tags without their original categories.
    pub fn needs_detail_tags(&self) -> bool {
        self.engine == "gelbooru" || self.tags.iter().all(|tag| tag.category == "general")
    }

    pub fn needs_detail_relations(&self) -> bool {
        self.parent_id.is_some() || self.has_children
    }

    pub fn needs_detail_pools(&self) -> bool {
        matches!(self.engine.as_str(), "e621" | "danbooru")
            && self.pool_ids.as_ref().is_none_or(|ids| !ids.is_empty())
    }

    /// An explicitly empty description was already provided by the listing.
    pub fn needs_detail_text(&self) -> bool {
        self.description.is_none() && !self.description_known
    }
}

#[derive(Clone, Debug)]
pub struct ExplorePostTags {
    pub tags: Vec<ExploreTag>,
    /// Native media always uses a provider-bound address.
    pub file_url: Option<String>,
    /// Present when the same site response also answered the text lookup.
    pub text: Option<ExplorePostText>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ExplorePostText {
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreRelatedPost {
    #[serde(flatten)]
    pub post: ExplorePost,
    pub is_parent: bool,
    pub is_current: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorePoolNavigator {
    pub pool_id: String,
    pub site_id: String,
    pub site_name: String,
    pub name: String,
    pub position: usize,
    pub post_count: usize,
    pub prev_id: Option<String>,
    pub next_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorePoolPost {
    #[serde(flatten)]
    pub post: ExplorePost,
    pub position: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorePoolPage {
    pub pool_id: String,
    pub site_id: String,
    pub site_name: String,
    pub name: String,
    pub post_count: usize,
    pub page: usize,
    pub page_size: usize,
    pub posts: Vec<ExplorePoolPost>,
    pub post_ids: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreComment {
    pub id: String,
    pub author: String,
    pub body: String,
    pub score: Option<i64>,
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreSiteError {
    pub site_id: String,
    pub site_name: String,
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorePage {
    pub posts: Vec<ExplorePost>,
    pub site_errors: Vec<ExploreSiteError>,
    pub sites: Vec<String>,
    /// Sites that can be asked for the following page, in search order.
    #[serde(skip)]
    pub next_site_ids: Vec<String>,
}

pub(crate) const UNREAD_ONLY: &str = "imagesearch.unreadOnly.explore";

#[derive(Clone, Copy, Debug)]
pub struct ExploreReadPreferences {
    pub tracking: bool,
    pub unread_only: bool,
    pub favorite_matches: bool,
}

impl ExploreReadPreferences {
    pub fn load(conn: &rusqlite::Connection) -> Result<Self> {
        Ok(Self {
            tracking: crate::settings::read_tracking_enabled(conn)?,
            favorite_matches: crate::duplicate_policy::reads_keep_every_favorite(conn)?,
            unread_only: crate::db::read_setting(conn, UNREAD_ONLY, &json!(false))?
                .as_bool()
                .ok_or_else(|| Error::Storage("Saved unread filter is invalid.".into()))?,
        })
    }

    pub fn save_unread(conn: &rusqlite::Connection, enabled: bool) -> Result<()> {
        crate::db::write_setting(conn, UNREAD_ONLY, &json!(enabled))
    }
}

pub async fn explore_sites(db: &Database) -> Result<Vec<ExploreSite>> {
    Ok(boorus::sites_with_favorite_revisions(db)
        .await?
        .into_iter()
        .map(|(site, account_revision)| {
            let can_favorite = crate::booru_favorites::require(&site, true).is_ok();
            let can_vote = crate::booru_votes::vote_username(&site).is_ok();
            let supports_vote = crate::booru_votes::supported(&site.engine);
            ExploreSite {
                account_revision,
                base_url: site.base,
                id: site.id,
                name: site.name,
                engine: site.engine,
                enabled: site.enabled,
                can_favorite,
                can_vote,
                supports_vote,
            }
        })
        .collect())
}

pub async fn explore_search(db: &Database, query: &ExploreQuery) -> Result<ExplorePage> {
    explore_search_with(db, query, Keep::Fallback).await
}

pub async fn explore_search_saved(db: &Database, query: &ExploreQuery) -> Result<ExplorePage> {
    explore_search_with(db, query, Keep::Saved).await
}

async fn explore_search_with(
    db: &Database,
    query: &ExploreQuery,
    keep: Keep,
) -> Result<ExplorePage> {
    let (value, next_site_ids) = search_page_with(db, search_query_map(query), keep).await?;
    let mut page = native_page(value)?;
    sign_native_files(db, page.posts.iter_mut()).await?;
    page.next_site_ids = next_site_ids;
    Ok(page)
}

/// Counts results by site with the same query rules and cache as the web renderer.
pub async fn explore_totals(
    db: &Database,
    query: &ExploreQuery,
    offline: bool,
) -> Result<HashMap<String, Option<u64>>> {
    let mut q = search_query_map(query);
    q.remove("page");
    q.remove("limit");
    if query.window == ExploreWindow::All {
        q.remove("date");
    }
    let keep = if offline {
        Keep::Saved
    } else {
        Keep::Revalidate(cache::HOUR)
    };
    super::handlers::search_totals(db, &q, keep).await
}

fn search_query_map(query: &ExploreQuery) -> QueryMap {
    let mut q = HashMap::from([
        ("tags".into(), query.tags.clone()),
        (
            "sort".into(),
            match query.sort {
                ExploreSort::New => "new",
                ExploreSort::Hot => "hot",
                ExploreSort::Popular => "popular",
            }
            .into(),
        ),
        (
            "window".into(),
            match query.window {
                ExploreWindow::Day => "day",
                ExploreWindow::Week => "week",
                ExploreWindow::Month => "month",
                ExploreWindow::Year => "year",
                ExploreWindow::All => "all",
            }
            .into(),
        ),
    ]);
    q.insert("page".into(), query.page.to_string());
    q.insert("limit".into(), query.limit.to_string());
    if let Some(date) = &query.date {
        q.insert("date".into(), date.clone());
    }
    if let Some(ids) = &query.site_ids {
        q.insert("sites".into(), ids.join(","));
    }
    q
}

// Web browsers can load some originals directly. Native playback uses the
// provider-bound media path, including public CDN videos.
pub(crate) async fn sign_native_files<'a>(
    db: &Database,
    posts: impl IntoIterator<Item = &'a mut ExplorePost>,
) -> Result<()> {
    let unsigned: Vec<_> = posts
        .into_iter()
        .filter_map(|post| {
            post.file_url
                .as_mut()
                .filter(|url| !url.starts_with("/explore/media"))
                .map(|url| (&post.site_id, url))
        })
        .collect();
    if unsigned.is_empty() {
        return Ok(());
    }
    let key = media_key(db).await?;
    for (site, url) in unsigned {
        *url = signed(&key, site, &json!(url))
            .as_str()
            .ok_or_else(|| Error::Remote("Invalid media address in Explore.".into()))?
            .to_owned();
    }
    Ok(())
}

fn descriptions_known(value: &Value) -> Vec<bool> {
    value["posts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|post| post.get("description").is_some())
        .collect()
}

fn native_page(value: Value) -> Result<ExplorePage> {
    let known = descriptions_known(&value);
    let mut page: ExplorePage = serde_json::from_value(value)
        .map_err(|error| Error::Storage(format!("Invalid Explore search response: {error}")))?;
    for (post, known) in page.posts.iter_mut().zip(known) {
        post.description_known = known;
    }
    Ok(page)
}

async fn post_target(db: &Database, site_id: &str, remote_id: &str) -> Result<(Site, String)> {
    let q = HashMap::from([
        ("siteId".into(), site_id.to_owned()),
        ("remoteId".into(), remote_id.to_owned()),
    ]);
    let id = super::remote_id(&q, "remoteId")?;
    let site = require_site(db, &q)
        .await?
        .ok_or_else(|| Error::Invalid("This site is no longer configured.".into()))?;
    Ok((site, id))
}

pub async fn explore_post_tags(
    db: &Database,
    site_id: &str,
    remote_id: &str,
) -> Result<ExplorePostTags> {
    explore_post_tags_with(db, site_id, remote_id, false).await
}

pub async fn explore_post_tags_saved(
    db: &Database,
    site_id: &str,
    remote_id: &str,
) -> Result<ExplorePostTags> {
    explore_post_tags_with(db, site_id, remote_id, true).await
}

async fn explore_post_tags_with(
    db: &Database,
    site_id: &str,
    remote_id: &str,
    offline: bool,
) -> Result<ExplorePostTags> {
    let (site, id) = post_target(db, site_id, remote_id).await?;
    let mut post = if offline {
        saved_post_tags(db, &site.id, &id)
            .await?
            .ok_or(Error::Unavailable(
                "This post's tags are not saved on this device.",
            ))?
    } else {
        cached_post_tags(db, &Transport::default(), &site, &id)
            .await?
            .ok_or_else(|| Error::Gone("This post is no longer available on its site.".into()))?
    };
    let file_url = if post["fileUrl"].is_string() {
        signed(&media_key(db).await?, &site.id, &post["fileUrl"])
            .as_str()
            .map(str::to_owned)
    } else {
        None
    };
    let text = if post.get("description").is_some() {
        Some(post_text_fields(json!({
            "title": post["title"].take(),
            "description": post["description"].take(),
        }))?)
    } else {
        None
    };
    let tags = serde_json::from_value(post["tags"].take())
        .map_err(|_| Error::Storage("Cached Explore tags are damaged.".into()))?;
    Ok(ExplorePostTags {
        tags,
        file_url,
        text,
    })
}

pub async fn explore_post_text(
    db: &Database,
    site_id: &str,
    remote_id: &str,
) -> Result<ExplorePostText> {
    let (site, id) = post_target(db, site_id, remote_id).await?;
    post_text_fields(display_post_text(db, &site, &id).await?)
}

fn post_text_fields(value: Value) -> Result<ExplorePostText> {
    serde_json::from_value(value)
        .map_err(|_| Error::Storage("Cached Explore post text is damaged.".into()))
}

/// Opens the post named by a link, related tile or pool position through the regular post cache.
pub async fn explore_post(db: &Database, site_id: &str, remote_id: &str) -> Result<ExplorePost> {
    let (site, id) = post_target(db, site_id, remote_id).await?;
    let Some(value) = single_post(db, &site, &id).await? else {
        return Err(Error::Gone(
            "This post is no longer available on its site.".into(),
        ));
    };
    let mut post = ExplorePost::from_native_value(value)?;
    sign_native_files(db, [&mut post]).await?;
    Ok(post)
}

/// Opens a post already saved in the detail cache without contacting the site.
pub async fn explore_saved_post(
    db: &Database,
    site_id: &str,
    remote_id: &str,
) -> Result<Option<ExplorePost>> {
    let (site, id) = post_target(db, site_id, remote_id).await?;
    let Some(value) = saved_post(db, &site.id, &id).await? else {
        return Ok(None);
    };
    let key = media_key(db).await?;
    let Some(value) = decorate(db, &site, vec![value], &key).await?.pop() else {
        return Ok(None);
    };
    let mut post = ExplorePost::from_native_value(value)?;
    sign_native_files(db, [&mut post]).await?;
    Ok(Some(post))
}

/// Returns the parent first, then its related posts, with the current post marked.
pub async fn explore_post_relations(
    db: &Database,
    post: &ExplorePost,
) -> Result<Vec<ExploreRelatedPost>> {
    explore_post_relations_with(db, post, false).await
}

pub async fn explore_post_relations_saved(
    db: &Database,
    post: &ExplorePost,
) -> Result<Vec<ExploreRelatedPost>> {
    explore_post_relations_with(db, post, true).await
}

async fn explore_post_relations_with(
    db: &Database,
    post: &ExplorePost,
    offline: bool,
) -> Result<Vec<ExploreRelatedPost>> {
    if !post.needs_detail_relations() {
        return Ok(Vec::new());
    }
    let (site, id) = post_target(db, &post.site_id, &post.remote_id).await?;
    let parent = post
        .parent_id
        .as_ref()
        .map(|parent| {
            remote_id(
                &HashMap::from([("parentId".into(), parent.clone())]),
                "parentId",
            )
        })
        .transpose()?;
    let entries = if offline {
        saved_group(db, &site, &id, parent, post.has_children).await?
    } else {
        group(
            db,
            &Transport::default(),
            &site,
            &id,
            parent,
            post.has_children,
        )
        .await?
    };
    native_related_posts(db, entries).await
}

pub(crate) async fn native_related_posts(
    db: &Database,
    entries: Vec<Value>,
) -> Result<Vec<ExploreRelatedPost>> {
    let mut entries = entries
        .into_iter()
        .map(related_post)
        .collect::<Result<Vec<_>>>()?;
    sign_native_files(db, entries.iter_mut().map(|entry| &mut entry.post)).await?;
    Ok(entries)
}

fn related_post(value: Value) -> Result<ExploreRelatedPost> {
    let known = value.get("description").is_some();
    let mut related: ExploreRelatedPost = serde_json::from_value(value)
        .map_err(|_| Error::Storage("A cached Explore relation is damaged.".into()))?;
    related.post.description_known = known;
    Ok(related)
}

pub async fn explore_post_pools_saved(
    db: &Database,
    post: &ExplorePost,
) -> Result<Vec<ExplorePoolNavigator>> {
    if !post.needs_detail_pools() {
        return Ok(Vec::new());
    }
    let (site, id) = post_target(db, &post.site_id, &post.remote_id).await?;
    native_pool_navigators(saved_pool_navigators(db, &site.id, &id).await?)
}

/// Identifies each pool position and its adjacent IDs. A listing with no pools costs no request.
pub async fn explore_post_pools(
    db: &Database,
    post: &ExplorePost,
) -> Result<Vec<ExplorePoolNavigator>> {
    if !post.needs_detail_pools() {
        return Ok(Vec::new());
    }
    let (site, id) = post_target(db, &post.site_id, &post.remote_id).await?;
    let mut q = HashMap::new();
    if let Some(ids) = &post.pool_ids {
        let ids = ids
            .iter()
            .map(|id| booru_engines::id(&json!(id)))
            .collect::<Result<Vec<_>>>()?;
        q.insert("poolIds".into(), ids.join(","));
    }
    let known = query_text(&q, "poolIds", 500)?;
    let pools = cached_pool_navigators(db, &Transport::default(), &site, &id, known).await?;
    native_pool_navigators(pools)
}

pub(crate) fn native_pool_navigators(pools: Vec<Value>) -> Result<Vec<ExplorePoolNavigator>> {
    pools
        .into_iter()
        .map(|pool| {
            serde_json::from_value(pool)
                .map_err(|_| Error::Storage("Cached Explore pool navigators are damaged.".into()))
        })
        .collect()
}

/// Reads one pool page in provider order, including the full ordered list of post IDs.
pub async fn explore_pool_page(
    db: &Database,
    site_id: &str,
    pool_id: &str,
    page: usize,
) -> Result<ExplorePoolPage> {
    explore_pool_page_with(db, site_id, pool_id, page, Keep::Fallback).await
}

pub async fn explore_pool_saved_page(
    db: &Database,
    site_id: &str,
    pool_id: &str,
    page: usize,
) -> Result<ExplorePoolPage> {
    explore_pool_page_with(db, site_id, pool_id, page, Keep::Saved).await
}

async fn explore_pool_page_with(
    db: &Database,
    site_id: &str,
    pool_id: &str,
    page: usize,
    keep: Keep,
) -> Result<ExplorePoolPage> {
    let q = HashMap::from([
        ("siteId".into(), site_id.to_owned()),
        ("poolId".into(), pool_id.to_owned()),
        ("page".into(), page.to_string()),
    ]);
    let id = remote_id(&q, "poolId")?;
    let page = number(&q, "page", 1, 1000)?;
    let site = require_site(db, &q)
        .await?
        .ok_or_else(|| Error::Invalid("This site is no longer configured.".into()))?;
    let Some(value) = pool_page_with(db, &site, &id, page, keep).await? else {
        return Err(Error::Invalid(
            "This site does not provide pool pages.".into(),
        ));
    };
    let mut page = native_pool_page(value)?;
    sign_native_files(db, page.posts.iter_mut().map(|entry| &mut entry.post)).await?;
    Ok(page)
}

fn native_pool_page(value: Value) -> Result<ExplorePoolPage> {
    let known = descriptions_known(&value);
    let mut pool: ExplorePoolPage = serde_json::from_value(value)
        .map_err(|_| Error::Storage("A cached Explore pool page is damaged.".into()))?;
    for (entry, known) in pool.posts.iter_mut().zip(known) {
        entry.post.description_known = known;
    }
    Ok(pool)
}

pub async fn explore_post_comments_saved(
    db: &Database,
    site_id: &str,
    remote_id: &str,
) -> Result<Vec<ExploreComment>> {
    let (site, id) = post_target(db, site_id, remote_id).await?;
    if !crate::post_comments::supported(&site.engine) {
        return Ok(Vec::new());
    }
    saved_comments(db, &site.id, &id).await
}

pub async fn explore_post_text_saved(
    db: &Database,
    site_id: &str,
    remote_id: &str,
) -> Result<ExplorePostText> {
    let (site, id) = post_target(db, site_id, remote_id).await?;
    saved_post_text(db, &site.id, &id)
        .await?
        .ok_or(Error::Unavailable(
            "This post's description is not saved on this device.",
        ))
}

/// Reads comments in provider order, oldest first, or an empty list if the engine has no comments.
pub async fn explore_post_comments(
    db: &Database,
    site_id: &str,
    remote_id: &str,
) -> Result<Vec<ExploreComment>> {
    let (site, id) = post_target(db, site_id, remote_id).await?;
    if !crate::post_comments::supported(&site.engine) {
        return Ok(Vec::new());
    }
    cached_comments(db, &Transport::default(), &site, &id).await
}

async fn native_media(db: &Database, signed_link: &str, offline: bool) -> Result<Response> {
    let invalid =
        || Error::Invalid("This media link is invalid. Search again to load the post.".into());
    if !signed_link.starts_with("/explore/media/") && !signed_link.starts_with("/explore/media?") {
        return Err(invalid());
    }
    let address = Url::parse(&format!("http://localhost{signed_link}")).map_err(|_| invalid())?;
    let q = address.query_pairs().into_owned().collect();
    if offline {
        load_saved_response(db, q).await
    } else {
        load_response(db, q, None).await
    }
}

/// The temporary video is removed when the player drops its path.
pub async fn explore_video(db: &Database, signed_link: &str) -> Result<tempfile::TempPath> {
    explore_video_with(db, signed_link, false).await
}

pub async fn explore_saved_video(db: &Database, signed_link: &str) -> Result<tempfile::TempPath> {
    explore_video_with(db, signed_link, true).await
}

/// Loads a bounded animated thumbnail using the same signed link as the web grid.
pub async fn explore_motion(db: &Database, signed_link: &str) -> Result<tempfile::TempPath> {
    let response = native_media(db, signed_link, false).await?;
    save_native_motion(db, response, true, MAX_IMAGE_BYTES).await
}

async fn explore_video_with(
    db: &Database,
    signed_link: &str,
    offline: bool,
) -> Result<tempfile::TempPath> {
    let response = native_media(db, signed_link, offline).await?;
    save_native_motion(db, response, false, MAX_VIDEO_BYTES).await
}

async fn save_native_motion(
    db: &Database,
    response: Response,
    allow_gif: bool,
    limit: usize,
) -> Result<tempfile::TempPath> {
    use futures_util::StreamExt;
    let mime = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(';').next());
    let suffix = match (response.status(), mime) {
        (StatusCode::OK, Some("image/gif")) if allow_gif => ".gif",
        (StatusCode::OK, Some("video/mp4")) => ".mp4",
        (StatusCode::OK, Some("video/webm")) => ".webm",
        (StatusCode::OK, Some("video/quicktime")) => ".mov",
        _ => {
            return Err(Error::Remote(
                "The post did not return a playable video.".into(),
            ))
        }
    };
    let (file, path) = tempfile::Builder::new()
        .suffix(suffix)
        .tempfile_in(&db.library().temp)?
        .into_parts();
    let mut file = tokio::fs::File::from_std(file);
    let mut chunks = response.into_body().into_data_stream();
    let mut written = 0usize;
    while let Some(chunk) = chunks.next().await {
        let chunk =
            chunk.map_err(|_| Error::Remote("The video download was interrupted.".into()))?;
        if chunk.len() > limit - written {
            return Err(Error::Remote("Media size limit exceeded".into()));
        }
        file.write_all(&chunk).await?;
        written += chunk.len();
    }
    if written == 0 {
        return Err(Error::Remote("The video was empty.".into()));
    }
    file.flush().await?;
    Ok(path)
}

/// Reads a still preview or a full image using the same signed link and cache as the web UI.
pub async fn explore_image(db: &Database, signed_link: &str) -> Result<Vec<u8>> {
    explore_image_with(db, signed_link, false).await
}

pub async fn explore_saved_image(db: &Database, signed_link: &str) -> Result<Vec<u8>> {
    explore_image_with(db, signed_link, true).await
}

async fn explore_image_with(db: &Database, signed_link: &str, offline: bool) -> Result<Vec<u8>> {
    let response = native_media(db, signed_link, offline).await?;
    if !response.status().is_success()
        || !response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|kind| kind.starts_with("image/"))
    {
        return Err(Error::Remote(
            "The post did not return an image preview.".into(),
        ));
    }
    axum::body::to_bytes(response.into_body(), MAX_IMAGE_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| Error::Remote("The image could not be read within the supported size.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn native_totals_read_the_web_cache_independently_of_page_size() {
        let fixture = tempfile::tempdir().unwrap();
        let db = Database::open(
            &fixture.path().join("data"),
            &fixture.path().join("library"),
        )
        .unwrap();
        db.call(|connection| {
            connection.execute(
                "INSERT INTO user_booru_sites
                 (id,user_id,name,engine,base_url,is_preset,enabled,sort_order,created_at,updated_at)
                 VALUES ('counter',?1,'Fixture','danbooru','https://example.invalid',0,1,0,'now','now')",
                [crate::db::OWNER_ID],
            )?;
            Ok(())
        }).await.unwrap();
        let web_search = options(&QueryMap::new()).unwrap();
        cache::remember(
            &db,
            &format!("total:counter:{web_search:?}"),
            Keep::Fallback,
            || async { Ok(json!(51_234)) },
        )
        .await
        .unwrap();

        let mut query = ExploreQuery {
            page: 9,
            limit: 77,
            ..Default::default()
        };
        assert_eq!(
            explore_totals(&db, &query, true).await.unwrap(),
            HashMap::from([("counter".into(), Some(51_234))])
        );
        query.site_ids = Some(Vec::new());
        assert!(explore_totals(&db, &query, true).await.unwrap().is_empty());
    }

    fn post(tags: Value) -> Value {
        json!({
            "remoteId":"1", "siteId":"site", "siteName":"Fixture", "engine":"e621",
            "sourceUrl":"https://example.invalid/posts/1",
            "tags": tags, "read":false, "favorited":false, "favoriteDeclined":false
        })
    }

    #[test]
    fn search_detail_distinguishes_an_unknown_description_from_a_known_empty_one() {
        let listing = post(json!([]));
        let mut explicit_null = listing.clone();
        explicit_null["description"] = Value::Null;
        let mut empty = listing.clone();
        empty["description"] = json!("");
        let mut present = listing.clone();
        present["description"] = json!("Known text");

        let page = native_page(json!({
            "posts": [listing, explicit_null, empty, present], "siteErrors": [], "sites": ["site"]
        }))
        .unwrap();
        let wanted = page
            .posts
            .iter()
            .map(ExplorePost::needs_detail_text)
            .collect::<Vec<_>>();
        assert_eq!(wanted, [true, false, false, false]);
        assert_eq!(page.posts[1].description, None);
        assert_eq!(page.posts[2].description.as_deref(), Some(""));
        assert_eq!(page.posts[3].description.as_deref(), Some("Known text"));
    }

    #[test]
    fn tags_need_provider_detail_when_generic_or_missing_or_from_gelbooru() {
        let unclassified = post(json!([{"tag": "tail", "category": "general"}]));
        let classified = post(json!([{"tag": "lynx", "category": "species"}]));
        let mut gelbooru = classified.clone();
        gelbooru["engine"] = json!("gelbooru");
        for (raw, expected) in [
            (unclassified, true),
            (classified, false),
            (gelbooru, true),
            (post(json!([])), true),
        ] {
            let item: ExplorePost = serde_json::from_value(raw).unwrap();
            assert_eq!(item.needs_detail_tags(), expected);
        }
    }

    #[test]
    fn typed_post_text_keeps_empty_content_but_rejects_malformed_cache_data() {
        let text = post_text_fields(json!({"title":"Known title", "description":null})).unwrap();
        assert_eq!(text.title.as_deref(), Some("Known title"));
        assert_eq!(text.description, None);
        assert!(matches!(
            post_text_fields(json!({"description":34})),
            Err(Error::Storage(_))
        ));
    }

    #[test]
    fn native_post_requests_only_needed_relations_and_pools() {
        let mut listing: ExplorePost = serde_json::from_value(post(json!([]))).unwrap();
        assert!(!listing.needs_detail_relations());
        assert!(
            listing.needs_detail_pools(),
            "a missing pool list is unknown"
        );
        listing.pool_ids = Some(Vec::new());
        assert!(!listing.needs_detail_pools());
        listing.pool_ids = Some(vec!["3".into()]);
        assert!(listing.needs_detail_pools());
        listing.parent_id = Some("7".into());
        assert!(listing.needs_detail_relations());
        listing.parent_id = None;
        listing.has_children = true;
        assert!(listing.needs_detail_relations());
        listing.engine = "gelbooru".into();
        assert!(!listing.needs_detail_pools());
    }

    #[test]
    fn related_post_keeps_parent_and_current_markers_and_known_empty_text() {
        let mut raw = post(json!([]));
        raw["isParent"] = json!(true);
        raw["isCurrent"] = json!(false);
        raw["description"] = Value::Null;
        let relation = related_post(raw).unwrap();
        assert!(relation.is_parent);
        assert!(!relation.is_current);
        assert!(!relation.post.needs_detail_text());
    }

    #[test]
    fn typed_pool_keeps_provider_order_positions_and_missing_post_metadata() {
        let mut first = post(json!([]));
        first["remoteId"] = json!("30");
        first["position"] = json!(2);
        first["description"] = Value::Null;
        let mut second = post(json!([]));
        second["remoteId"] = json!("7");
        second["position"] = json!(3);
        let page = native_pool_page(json!({
            "poolId":"3", "siteId":"site", "siteName":"Fixture", "name":"Test Pool",
            "postCount":4, "page":1, "pageSize":60,
            "posts":[first, second], "postIds":["90", "30", "7", "22"],
        }))
        .unwrap();
        assert_eq!(page.post_ids, ["90", "30", "7", "22"]);
        assert_eq!(page.posts[0].position, 2);
        assert_eq!(page.posts[1].position, 3);
        assert_eq!(page.posts[0].post.remote_id, "30");
        assert_eq!(page.posts[1].post.remote_id, "7");
        assert!(!page.posts[0].post.needs_detail_text());
        assert!(page.posts[1].post.needs_detail_text());
    }
}

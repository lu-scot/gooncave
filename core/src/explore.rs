use crate::{
    booru_engines::{self, Search},
    booru_http::{self, Transport},
    boorus::{self, Site},
    cache::{self, Keep},
    db::{Database, OWNER_ID},
    Error, Result,
};
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use reqwest::Url;
use ring::hmac;
use rusqlite::OptionalExtension;
use scraper::{Html, Selector};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::Semaphore,
    task::JoinSet,
};

mod groups;
mod media;
mod scraping;
use media::*;
pub(crate) use {groups::*, scraping::*};

mod cached;
pub use cached::saved_post_text;
mod query;
mod signing;
use query::*;
pub(crate) use {cached::*, signing::*};

mod decorate;
mod handlers;
mod native;
pub use native::{
    explore_image, explore_motion, explore_pool_page, explore_pool_saved_page, explore_post,
    explore_post_comments, explore_post_comments_saved, explore_post_pools,
    explore_post_pools_saved, explore_post_relations, explore_post_relations_saved,
    explore_post_tags, explore_post_tags_saved, explore_post_text, explore_post_text_saved,
    explore_saved_image, explore_saved_post, explore_saved_video, explore_search,
    explore_search_saved, explore_sites, explore_totals, explore_video, ExploreComment,
    ExplorePage, ExplorePoolNavigator, ExplorePoolPage, ExplorePoolPost, ExplorePost,
    ExplorePostTags, ExplorePostText, ExploreQuery, ExploreReadPreferences, ExploreRelatedPost,
    ExploreSite, ExploreSiteError, ExploreSort, ExploreTag, ExploreWindow,
};
pub(crate) use native::{native_pool_navigators, native_related_posts};
pub(crate) use native::{sign_native_files, UNREAD_ONLY};
pub(crate) use {decorate::*, handlers::*};
const MAX_POOLS: usize = 20;
const MAX_POOL_POSTS: usize = 100_000;
const POOL_PAGE_SIZE: usize = 60;
const MAX_IMAGE_BYTES: usize = 25 * 1024 * 1024;
const MAX_VIDEO_BYTES: usize = 500 * 1024 * 1024;
static MEDIA_SLOTS: Semaphore = Semaphore::const_new(4);
/// Other CDNs serve a whole grid of thumbnails in parallel.
static CDN_SLOTS: Semaphore = Semaphore::const_new(16);
static MOTION_SLOTS: Semaphore = Semaphore::const_new(2);

type QueryMap = HashMap<String, String>;
pub(crate) fn routes() -> Router<Database> {
    Router::new()
        .route("/explore/posts", get(search))
        .route("/explore/totals", get(totals))
        .route("/explore/vote", post(crate::booru_votes::route))
        .route("/explore/post", get(single))
        .route("/explore/post-tags", get(post_tags))
        .route("/explore/post-text", get(post_text))
        .route("/explore/post-comments", get(post_comments))
        .route("/explore/post-relations", get(relations))
        .route("/explore/post-pools", get(post_pools))
        .route("/explore/pool", get(pool_page))
        .route("/explore/media", get(media))
        .route("/explore/media/{filename}", get(media))
        .route(
            "/explore/gallery-matches",
            post(crate::gallery_matches::route),
        )
        .route(
            "/explore/copies",
            post(crate::explore_copies::route)
                .layer(DefaultBodyLimit::max(crate::explore_copies::MAX_BODY_BYTES)),
        )
}
#[cfg(test)]
mod tests;

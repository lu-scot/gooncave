use super::*;
use crate::{ExplorePost, ExploreSiteError};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug)]
pub struct ExploreSubscriptionsQuery {
    /// None selects every enabled site. An empty list selects none.
    pub site_ids: Option<Vec<String>>,
    /// The cursor returned by the previous page, if any.
    pub cursor: Option<String>,
    pub limit: usize,
    pub unread: bool,
}

impl Default for ExploreSubscriptionsQuery {
    fn default() -> Self {
        Self {
            site_ids: None,
            cursor: None,
            limit: subs::PAGE_SIZE,
            unread: false,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreSubscriptionsPage {
    #[serde(deserialize_with = "native_posts")]
    pub posts: Vec<ExplorePost>,
    #[serde(skip)]
    pub needs_setup: bool,
    pub has_more: bool,
    pub next_cursor: Option<String>,
    /// Seconds since the Unix epoch, used to count new posts above this page.
    pub newest_at: Option<i64>,
    pub site_errors: Vec<ExploreSiteError>,
    /// Nonempty reasons, keyed by (site ID, remote post ID).
    #[serde(skip)]
    pub reasons: HashMap<(String, String), Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreSubscriptionsProgress {
    pub read: Option<usize>,
    pub total: Option<usize>,
    pub sites: Option<Vec<String>>,
    pub slow_sites: Vec<String>,
    pub slow_connection: bool,
}

fn native_posts<'de, D>(de: D) -> std::result::Result<Vec<ExplorePost>, D::Error>
where
    D: Deserializer<'de>,
{
    Vec::<Value>::deserialize(de)?
        .into_iter()
        .map(|value| ExplorePost::from_native_value(value).map_err(serde::de::Error::custom))
        .collect()
}

fn filters(site_ids: Option<&[String]>, unread: bool) -> HashMap<String, String> {
    let mut params = HashMap::new();
    if let Some(ids) = site_ids {
        params.insert("sites".into(), ids.join(","));
    }
    if unread {
        params.insert("unread".into(), "1".into());
    }
    params
}

pub async fn explore_subscriptions(
    db: &Database,
    query: &ExploreSubscriptionsQuery,
) -> Result<ExploreSubscriptionsPage> {
    let mut params = filters(query.site_ids.as_deref(), query.unread);
    params.insert("limit".into(), query.limit.to_string());
    if let Some(cursor) = &query.cursor {
        params.insert("cursor".into(), cursor.clone());
    }
    let raw = feed_page(db, &params).await?;
    let mut page: ExploreSubscriptionsPage = serde_json::from_value(raw)
        .map_err(|error| Error::Storage(format!("Invalid subscription feed response: {error}")))?;
    explore::sign_native_files(db, page.posts.iter_mut()).await?;
    if page.posts.is_empty() && query.cursor.is_none() {
        page.needs_setup = db
            .call(|c| {
                Ok(store::searches(c)?.is_empty()
                    && store::artists(c)?.is_empty()
                    && store::pools(c)?.is_empty())
            })
            .await?;
    } else if !page.posts.is_empty() {
        let (searches, aliases, pools) = db
            .call(|c| {
                let mut searches = store::searches(c)?;
                let aliases = subs::aliases(c, &searches)?;
                searches.extend(store::artists(c)?);
                Ok((searches, aliases, store::pools(c)?))
            })
            .await?;
        page.reasons = page
            .posts
            .iter()
            .filter_map(|post| {
                let reasons = reasons(post, &searches, &aliases, &pools);
                (!reasons.is_empty())
                    .then(|| ((post.site_id.clone(), post.remote_id.clone()), reasons))
            })
            .collect();
    }
    Ok(page)
}

/// Counts saved posts above `after` without fetching or moving posts already on screen.
pub async fn explore_subscriptions_new(
    db: &Database,
    site_ids: Option<&[String]>,
    after: i64,
    unread: bool,
) -> Result<usize> {
    let params = filters(site_ids, unread);
    new_post_count(db, feed_query(&params)?, after).await
}

pub fn explore_subscriptions_progress(db: &Database) -> ExploreSubscriptionsProgress {
    let progress = db
        .subscription_progress
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    progress
        .as_ref()
        .map_or_else(ExploreSubscriptionsProgress::default, |p| {
            ExploreSubscriptionsProgress {
                read: Some(p.read),
                total: Some(p.total),
                sites: Some(p.sites.clone()),
                slow_sites: p.slow.clone(),
                slow_connection: p.measured.len() >= 2 && p.slow.len() == p.measured.len(),
            }
        })
}

fn reasons(
    post: &ExplorePost,
    searches: &[String],
    aliases: &HashMap<String, String>,
    pools: &[store::PoolSubscription],
) -> Vec<String> {
    if post.engine == "furaffinity" {
        return post
            .uploader
            .as_deref()
            .map(|artist| artist.strip_prefix('~').unwrap_or(artist).trim())
            .filter(|artist| !artist.is_empty())
            .map(str::to_owned)
            .into_iter()
            .collect();
    }
    let tags: HashSet<_> = post
        .tags
        .iter()
        .map(|tag| crate::tags::normalize(&tag.tag))
        .collect();
    searches
        .iter()
        .filter(|tag| {
            tags.contains(&crate::tags::normalize(tag))
                || aliases
                    .get(*tag)
                    .is_some_and(|alias| tags.contains(&crate::tags::normalize(alias)))
        })
        .cloned()
        .chain(
            pools
                .iter()
                .filter(|pool| {
                    pool.site_id == post.site_id
                        && post
                            .pool_ids
                            .as_ref()
                            .is_some_and(|ids| ids.contains(&pool.pool_id))
                })
                .map(|pool| pool.name.clone()),
        )
        .collect()
}

#[cfg(test)]
mod tests;

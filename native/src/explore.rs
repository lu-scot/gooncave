pub use gooncave_core::{
    explore_image as image, explore_search as search, explore_sites as sites, ExplorePage as Page,
    ExplorePost as Post, ExploreQuery as Query, ExploreSite as Site, ExploreSiteError as SiteError,
    ExploreSort as Sort, ExploreTag as Tag, ExploreWindow as Window,
};

mod slow;

pub use slow::SlowSites;

use gooncave_core::{db::Database, normalize_tag, read_settings, Result};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::{sync::Semaphore, task::JoinSet};

const TARGET: usize = 40;
const MAX_ROUNDS: usize = 5;
const MIN_POSTS: usize = 12;
const MAX_PROVIDER_PAGE: usize = 100;
const SITE_TIMEOUT: Duration = Duration::from_secs(15);
const HOT_FRESHNESS_DAYS: f64 = 7.;
const HOT_AGE_WEIGHT: f64 = 0.75;
const SECONDS_PER_DAY: f64 = 86400.;

#[derive(Default)]
pub struct Load {
    pub needs_setup: bool,
    pub newest_at: Option<i64>,
    pub reasons: HashMap<(String, String), Vec<String>>,
    pub posts: Vec<Post>,
    pub site_errors: Vec<SiteError>,
    pub has_more: bool,
    pub more_manually: bool,
    pub read_hidden: bool,
}

/// A search with its unshown posts and the last request to each site.
pub struct Stream {
    feed: Option<Feed>,
    query: Query,
    sites: Vec<SiteStream>,
    unread_only: bool,
    seen: HashSet<(String, String)>,
    copies: Option<gooncave_core::ExploreCopyHistory>,
    read_hidden: bool,
    slow: SlowSites,
}

enum Feed {
    History(gooncave_core::ExploreHistoryQuery),
    Subscriptions(gooncave_core::ExploreSubscriptionsQuery),
}

struct SiteStream {
    id: String,
    name: String,
    buffer: Vec<(f64, Post)>,
    page: usize,
    last_rank: f64,
    exhausted: bool,
}

pub(crate) fn searchable(site: &Site, query: &Query) -> bool {
    site.enabled
        && (query.sort == Sort::New || !matches!(site.engine.as_str(), "furaffinity" | "shimmie"))
        && (site.engine != "furaffinity"
            || query
                .tags
                .trim_matches(|c: char| c.is_whitespace() || c == ',')
                .is_empty())
}

fn hidden_tags(settings: &serde_json::Value, subscriptions: bool, search: &str) -> HashSet<String> {
    let key = if subscriptions {
        "applyToSubscriptions"
    } else {
        "applyToExplore"
    };
    if settings[key].as_bool() != Some(true) {
        return HashSet::new();
    }
    let tags: Vec<_> = settings["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str())
        .map(normalize_tag)
        .collect();
    crate::query::effective_blacklist(&tags, search)
        .cloned()
        .collect()
}

fn blocked(post: &Post, blacklist: &HashSet<String>) -> bool {
    !blacklist.is_empty()
        && post
            .tags
            .iter()
            .any(|tag| blacklist.contains(&normalize_tag(&tag.tag)))
}

impl Load {
    fn continue_subscriptions(
        &mut self,
        cursor: &mut Option<String>,
        next: Option<String>,
        has_more: bool,
    ) {
        self.has_more = has_more && next.is_some();
        self.more_manually = self.has_more && next == *cursor;
        *cursor = next;
    }
}

pub(crate) fn feed_sites(query: &Query, sites: &[Site]) -> Vec<String> {
    sites
        .iter()
        .filter(|site| {
            site.enabled
                && query
                    .site_ids
                    .as_ref()
                    .is_none_or(|ids| ids.contains(&site.id))
        })
        .map(|site| site.id.clone())
        .collect()
}

impl Stream {
    pub(crate) fn count_query(&self) -> Option<Query> {
        self.feed.is_none().then(|| self.query.clone())
    }

    pub fn new(mut query: Query, sites: &[Site], unread_only: bool) -> Self {
        let sites: Vec<_> = sites
            .iter()
            .filter(|site| {
                searchable(site, &query)
                    && query
                        .site_ids
                        .as_ref()
                        .is_none_or(|ids| ids.contains(&site.id))
            })
            .map(|site| SiteStream {
                id: site.id.clone(),
                name: site.name.clone(),
                buffer: Vec::new(),
                page: 0,
                last_rank: f64::INFINITY,
                exhausted: false,
            })
            .collect();
        query.limit = match (query.sort, unread_only) {
            (Sort::New | Sort::Popular, true) => MAX_PROVIDER_PAGE,
            (Sort::New, false) => TARGET.div_ceil(sites.len().max(1)),
            _ => TARGET,
        };
        Self {
            feed: None,
            query,
            sites,
            unread_only,
            seen: HashSet::new(),
            copies: None,
            read_hidden: false,
            slow: SlowSites::default(),
        }
    }

    pub fn history(query: &Query, sites: &[Site]) -> Self {
        let mut stream = Self::new(query.clone(), &[], false);
        stream.feed = Some(Feed::History(gooncave_core::ExploreHistoryQuery {
            site_ids: Some(feed_sites(query, sites)),
            tags: query.tags.trim().to_lowercase(),
            period: query.window,
            ..Default::default()
        }));
        stream
    }

    pub fn subscriptions(query: &Query, sites: &[Site], unread: bool) -> Self {
        let mut stream = Self::new(query.clone(), &[], unread);
        stream.feed = Some(Feed::Subscriptions(
            gooncave_core::ExploreSubscriptionsQuery {
                site_ids: Some(feed_sites(query, sites)),
                unread,
                limit: TARGET,
                cursor: None,
            },
        ));
        stream
    }

    /// Lists the sites this search waits for in `slow`.
    pub fn with_slow_sites(mut self, slow: SlowSites) -> Self {
        self.slow = slow;
        self
    }

    pub fn with_stacking(mut self, enabled: bool) -> Self {
        self.copies = enabled.then(Default::default);
        self
    }

    /// Requests just the sites that can outrank the buffered posts. Dropping
    /// the future aborts its in-flight provider requests.
    pub async fn load(&mut self, db: &Database, offline: bool) -> Result<Load> {
        let mut page = self.load_page(db, offline).await?;
        if let Some(copies) = self.copies.as_mut().filter(|_| !offline) {
            copies.prepare(db, &mut page.posts).await;
        }
        Ok(page)
    }

    async fn load_page(&mut self, db: &Database, offline: bool) -> Result<Load> {
        let settings = db.call(|conn| read_settings(conn, "blacklist")).await?;
        let blacklist = hidden_tags(
            &settings,
            matches!(self.feed, Some(Feed::Subscriptions(_))),
            &self.query.tags,
        );
        if let Some(Feed::Subscriptions(query)) = &mut self.feed {
            const MAX_PAGES: usize = 3;
            let mut load = Load::default();
            let mut pages = 0;
            loop {
                let mut page = match gooncave_core::explore_subscriptions(db, query).await {
                    Ok(page) => page,
                    Err(error) if pages == 0 => return Err(error),
                    Err(error) => {
                        load.site_errors.push(SiteError {
                            site_id: "subscriptions".into(),
                            site_name: "Subscriptions".into(),
                            error: error.to_string(),
                            code: None,
                        });
                        break;
                    }
                };
                if pages == 0 {
                    load.newest_at = page.newest_at;
                    load.needs_setup = page.needs_setup;
                }
                pages += 1;
                load.site_errors.extend(page.site_errors);
                for post in page.posts {
                    let key = (post.site_id.clone(), post.remote_id.clone());
                    if !self.seen.insert(key.clone()) {
                        continue;
                    }
                    if query.unread && post.read {
                        load.read_hidden = true;
                        continue;
                    }
                    if blocked(&post, &blacklist) {
                        continue;
                    }
                    if let Some(reasons) = page.reasons.remove(&key) {
                        load.reasons.insert(key, reasons);
                    }
                    load.posts.push(post);
                }
                load.continue_subscriptions(&mut query.cursor, page.next_cursor, page.has_more);
                if !load.has_more
                    || load.more_manually
                    || load.posts.len() >= TARGET
                    || pages >= MAX_PAGES
                {
                    break;
                }
            }
            return Ok(load);
        }
        if let Some(Feed::History(query)) = &mut self.feed {
            let page = gooncave_core::explore_history(db, query).await?;
            query.cursor = page.next_cursor;
            let posts = page
                .entries
                .into_iter()
                .map(|entry| entry.post)
                .filter(|post| {
                    self.seen
                        .insert((post.site_id.clone(), post.remote_id.clone()))
                        && !blocked(post, &blacklist)
                })
                .collect();
            return Ok(Load {
                posts,
                site_errors: Vec::new(),
                has_more: query.cursor.is_some(),
                ..Default::default()
            });
        }
        self.filter_buffered(&blacklist);
        let mut posts = Vec::new();
        let mut site_errors = Vec::new();
        let hot = self.query.sort == Sort::Hot;
        let mut rounds = 0;
        // The first New/Popular pages establish the rank floor before the fill rounds.
        let mut initial = !hot && self.sites.iter().all(|s| s.page == 0 && !s.exhausted);
        loop {
            if !hot {
                posts.extend(self.release_ready(TARGET - posts.len()));
            }
            if posts.len() >= TARGET || !has_round_left(rounds, posts.len()) {
                break;
            }
            let floor = self.release_floor();
            let blocking: Vec<_> = self
                .sites
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.exhausted && (hot || s.last_rank == floor))
                .map(|(index, _)| index)
                .collect();
            if blocking.is_empty() {
                break;
            }
            let mut candidates = Vec::new();
            for (index, response) in self.fetch(db, blocking, offline).await {
                match response {
                    Ok(page) => candidates.push(self.ingest(index, page, &blacklist)),
                    Err(error) => {
                        self.sites[index].exhausted = true;
                        site_errors.push(error);
                    }
                }
            }
            if hot {
                posts.extend(rank_hot(
                    candidates,
                    chrono::Utc::now().timestamp_millis() as f64 / 1000.,
                ));
            }
            if initial {
                initial = false;
            } else {
                rounds += 1;
            }
        }
        let has_more = self
            .sites
            .iter()
            .any(|site| !site.exhausted || !site.buffer.is_empty());
        Ok(Load {
            posts,
            site_errors,
            has_more,
            read_hidden: self.read_hidden,
            ..Default::default()
        })
    }

    fn filter_buffered(&mut self, blacklist: &HashSet<String>) {
        if !blacklist.is_empty() {
            for site in &mut self.sites {
                site.buffer.retain(|(_, post)| !blocked(post, blacklist));
            }
        }
    }

    fn ingest(&mut self, index: usize, page: Page, blacklist: &HashSet<String>) -> Vec<Post> {
        let site = &mut self.sites[index];
        site.exhausted = !page.next_site_ids.contains(&site.id);
        site.page += 1;
        let start = if site.last_rank.is_finite() {
            1. - site.last_rank
        } else {
            0.
        };
        let mut candidates = Vec::new();
        for (offset, post) in page.posts.into_iter().enumerate() {
            let rank = if self.query.sort == Sort::New {
                -start - offset as f64
            } else {
                score(&post)
            };
            site.last_rank = rank;
            if !self
                .seen
                .insert((post.site_id.clone(), post.remote_id.clone()))
            {
                continue;
            }
            if self.unread_only && post.read {
                self.read_hidden = true;
                continue;
            }
            if blocked(&post, blacklist) {
                continue;
            }
            if self.query.sort == Sort::Hot {
                candidates.push(post);
            } else {
                site.buffer.push((rank, post));
            }
        }
        candidates
    }

    fn release_floor(&self) -> f64 {
        self.sites
            .iter()
            .filter(|s| !s.exhausted)
            .map(|s| s.last_rank)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    fn release_ready(&mut self, max: usize) -> Vec<Post> {
        let floor = self.release_floor();
        let mut ready = Vec::new();
        for (index, site) in self.sites.iter_mut().enumerate() {
            let (eligible, held): (Vec<_>, Vec<_>) = std::mem::take(&mut site.buffer)
                .into_iter()
                .partition(|(rank, _)| *rank >= floor);
            site.buffer = held;
            ready.extend(eligible.into_iter().map(|(rank, post)| (rank, index, post)));
        }
        ready.sort_by(|a, b| b.0.total_cmp(&a.0));
        let take = max.min(ready.len());
        for (rank, index, post) in ready.drain(take..) {
            self.sites[index].buffer.push((rank, post));
        }
        ready.into_iter().map(|(_, _, post)| post).collect()
    }

    async fn fetch(
        &self,
        db: &Database,
        blocking: Vec<usize>,
        offline: bool,
    ) -> Vec<(usize, std::result::Result<Page, SiteError>)> {
        let slots = Arc::new(Semaphore::new(4));
        let mut jobs = JoinSet::new();
        let mut pending = HashMap::new();
        for index in blocking {
            let site = &self.sites[index];
            let name = site.name.clone();
            let id = site.id.clone();
            let query = Query {
                site_ids: Some(vec![id.clone()]),
                page: site.page + 1,
                ..self.query.clone()
            };
            let (db, slots, slow) = (db.clone(), slots.clone(), self.slow.clone());
            let job = jobs.spawn(async move {
                let _slot = slots.acquire().await.expect("owned semaphore");
                let failure = |error| SiteError {
                    site_id: id.clone(),
                    site_name: name.clone(),
                    error,
                    code: None,
                };
                let read = async {
                    if offline {
                        gooncave_core::explore_search_saved(&db, &query).await
                    } else {
                        search(&db, &query).await
                    }
                };
                let read = tokio::time::timeout(SITE_TIMEOUT, read);
                let Some(answer) = slow.watch(&name, read).await else {
                    return (index, Err(failure("Skipped".into())));
                };
                let page = match answer {
                    Ok(Ok(mut page)) => match page.site_errors.pop() {
                        Some(e) => Err(e),
                        None => Ok(page),
                    },
                    Ok(Err(error)) => Err(failure(error.to_string())),
                    Err(_) => Err(failure("Site request timed out".into())),
                };
                (index, page)
            });
            pending.insert(job.id(), index);
        }
        let mut results = Vec::new();
        while let Some(outcome) = jobs.join_next_with_id().await {
            match outcome {
                Ok((id, row)) => {
                    pending.remove(&id);
                    results.push(row);
                }
                Err(error) => {
                    if let Some(index) = pending.remove(&error.id()) {
                        let site = &self.sites[index];
                        results.push((
                            index,
                            Err(SiteError {
                                site_id: site.id.clone(),
                                site_name: site.name.clone(),
                                error: "The search was interrupted. Try again.".into(),
                                code: None,
                            }),
                        ));
                    }
                }
            }
        }
        results.sort_by_key(|(index, _)| *index);
        results
    }
}

fn has_round_left(rounds: usize, released: usize) -> bool {
    released == 0 || rounds < MAX_ROUNDS || (released < MIN_POSTS && rounds < MAX_ROUNDS * 3)
}

fn score(post: &Post) -> f64 {
    post.score.unwrap_or_default()
}

fn rank_hot(candidates: Vec<Vec<Post>>, now: f64) -> Vec<Post> {
    let mut ranked = Vec::new();
    for posts in candidates {
        let mut scores: Vec<_> = posts.iter().map(score).collect();
        scores.sort_by(f64::total_cmp);
        scores.dedup();
        for post in posts {
            let score = score(&post);
            let relative = if scores.len() > 1 {
                scores.partition_point(|s| *s < score) as f64 / (scores.len() - 1) as f64
            } else if score > 0. {
                0.5
            } else {
                0.
            };
            let age = post
                .created_at
                .as_deref()
                .and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok())
                .map_or(HOT_FRESHNESS_DAYS, |date| {
                    (now - date.timestamp_millis() as f64 / 1000.).max(0.) / SECONDS_PER_DAY
                });
            let penalty = (age / HOT_FRESHNESS_DAYS).min(1.) * HOT_AGE_WEIGHT;
            ranked.push((relative - penalty, post));
        }
    }
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranked.into_iter().map(|(_, post)| post).collect()
}

#[cfg(test)]
mod stream_tests {
    use super::*;
    use serde_json::json;

    fn site(id: &str, engine: &str) -> Site {
        Site {
            id: id.into(),
            name: id.into(),
            can_favorite: false,
            supports_vote: false,
            account_revision: String::new(),
            base_url: String::new(),
            can_vote: false,
            engine: engine.into(),
            enabled: true,
        }
    }

    fn post(id: &str, site: &str, score: f64, age: Option<&str>, read: bool) -> Post {
        serde_json::from_value(json!({
            "remoteId": id, "siteId": site, "siteName": site, "engine": "e621",
            "sourceUrl": "https://example.invalid", "read": read, "favorited": false,
            "favoriteDeclined": false, "score": score, "createdAt": age,
            "tags": [{"tag": id, "category": "general"}],
        }))
        .unwrap()
    }

    fn page(id: &str, posts: Vec<Post>, more: bool) -> Page {
        Page {
            posts,
            site_errors: Vec::new(),
            sites: vec![id.into()],
            next_site_ids: if more { vec![id.into()] } else { Vec::new() },
        }
    }

    #[test]
    fn explicitly_requested_tags_override_only_the_matching_exclusions() {
        let settings = json!({"tags":["wolf","fox","other"],"applyToExplore":true,"applyToSubscriptions":false});
        let hidden = hidden_tags(&settings, false, "~FOX, wolf");
        assert!(!blocked(&post("fox", "a", 0., None, false), &hidden));
        assert!(blocked(&post("other", "a", 0., None, false), &hidden));
        assert!(hidden_tags(&settings, true, "").is_empty());
        assert!(blocked(
            &post("wolf", "a", 0., None, false),
            &hidden_tags(&settings, false, "")
        ));
    }

    #[test]
    fn subscription_continuations_keep_stalled_cursors_for_an_explicit_retry() {
        let mut load = Load::default();
        let mut cursor = Some("older".into());
        load.continue_subscriptions(&mut cursor, Some("older".into()), true);
        assert!(load.has_more && load.more_manually);
        assert_eq!(cursor.as_deref(), Some("older"));
        load.continue_subscriptions(&mut cursor, Some("found".into()), true);
        assert!(load.has_more && !load.more_manually);
        assert_eq!(cursor.as_deref(), Some("found"));
        load.continue_subscriptions(&mut cursor, None, false);
        assert!(!load.has_more && !load.more_manually);
    }

    #[test]
    fn a_new_exclusion_filters_posts_already_buffered_for_a_later_page() {
        let sites = [site("a", "e621")];
        let mut stream = Stream::new(Query::default(), &sites, false);
        let posts = vec![
            post("hidden", "a", 9., None, false),
            post("visible", "a", 0., None, false),
        ];
        stream.ingest(0, page("a", posts, false), &HashSet::new());
        stream.filter_buffered(&HashSet::from(["hidden".into()]));
        let shown = stream.release_ready(40);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].remote_id, "visible");
    }

    #[test]
    fn held_ranks_wait_for_other_sites_and_filtered_posts_still_advance_progress() {
        let sites = [site("a", "e621"), site("b", "e621")];
        let mut stream = Stream::new(
            Query {
                sort: Sort::Popular,
                ..Default::default()
            },
            &sites,
            true,
        );
        let blacklist = HashSet::from(["hidden".into()]);
        let a = vec![
            post("hi", "a", 9., None, false),
            post("lo", "a", 0., None, false),
        ];
        stream.ingest(0, page("a", a, true), &blacklist);
        assert!(stream.release_ready(40).is_empty());
        let b = vec![
            post("hidden", "b", 12., None, false),
            post("read", "b", 10., None, true),
            post("middle", "b", 5., None, false),
        ];
        stream.ingest(1, page("b", b, true), &blacklist);
        assert_eq!(stream.query.limit, 100);
        assert_eq!(stream.release_floor(), 5.);
        assert!(stream.read_hidden);
        assert_eq!(stream.release_ready(1)[0].remote_id, "hi");
        assert_eq!(stream.release_ready(1)[0].remote_id, "middle");
        assert!(stream.release_ready(40).is_empty());
        let next = vec![
            post("middle", "b", 5., None, false),
            post("next", "b", 2., None, false),
        ];
        stream.ingest(1, page("b", next, false), &blacklist);
        let ids: Vec<_> = stream
            .release_ready(40)
            .into_iter()
            .map(|p| p.remote_id)
            .collect();
        assert_eq!(ids, ["next", "lo"]);
    }

    #[test]
    fn new_interleaves_uneven_sites_and_hot_compares_relative_scores() {
        let sites = [site("a", "e621"), site("b", "furaffinity")];
        let mut stream = Stream::new(Query::default(), &sites, false);
        assert_eq!(stream.query.limit, 20);
        stream.ingest(
            0,
            page("a", vec![post("a1", "a", 8., None, false)], false),
            &HashSet::new(),
        );
        stream.ingest(
            1,
            page(
                "b",
                vec![
                    post("b1", "b", 1., None, false),
                    post("b2", "b", 2., None, false),
                ],
                true,
            ),
            &HashSet::new(),
        );
        assert_eq!(
            stream
                .release_ready(40)
                .into_iter()
                .map(|p| p.remote_id)
                .collect::<Vec<_>>(),
            ["a1", "b1", "b2"]
        );
        let fresh = "2026-12-27T00:00:00Z";
        let now = chrono::DateTime::parse_from_rfc3339(fresh)
            .unwrap()
            .timestamp() as f64;
        let posts = rank_hot(
            vec![
                vec![
                    post("old-large", "a", 100., None, false),
                    post("fresh-small", "a", 90., Some(fresh), false),
                ],
                vec![
                    post("fresh-best", "b", 2., Some(fresh), false),
                    post("fresh-low", "b", 1., Some(fresh), false),
                ],
            ],
            now,
        );
        assert_eq!(
            posts.into_iter().map(|p| p.remote_id).collect::<Vec<_>>(),
            ["fresh-best", "old-large", "fresh-small", "fresh-low"]
        );
    }
}

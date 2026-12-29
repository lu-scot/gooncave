use crate::appearance::{Page, Quick};
mod cards;
pub(super) mod collection;
pub(super) mod detail;
pub(super) mod favorite;
mod favorite_matches;
mod feed_grid;
mod footer;
mod history;
pub(super) mod history_selection;
mod inline_video;
mod keyboard;
pub(super) mod local_history;
pub(super) mod panel;
mod pool;
mod stacks;
mod updates;
pub(super) mod vote;
use super::*;
use crate::explore::{searchable, Query as Search, Site, Sort};
use crate::explore::{Post, Stream};
use feed_grid::FeedGrid;
use panel::Action;
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Feed {
    #[default]
    Search,
    Subscriptions,
    History,
}

enum LibraryEntry {
    Post(Post, Option<Texture>),
    Pool {
        site: String,
        id: String,
        name: String,
    },
}

#[derive(Default)]
pub(super) struct State {
    session_votes: std::collections::HashMap<favorite::Key, Option<i8>>,
    pub open: bool,
    feed: Feed,
    pub reasons: HashMap<(String, String), Vec<String>>,
    updates: updates::Updates,
    progress: footer::Progress,
    pub tracking_off: bool,
    passed: history::Passed,
    pub(super) selection: history_selection::HistorySelection,
    pub(super) local_history: local_history::State,
    pub query: Search,
    pub sites: Vec<Site>,
    pub panel: panel::Panel,
    pub detail: Option<detail::Detail>,
    detail_sequence: usize,
    library_anchor: Option<String>,
    library_pool: bool,
    library_origin: bool,
    library_entry: Option<LibraryEntry>,
    collection: Option<collection::Grid>,
    tiles: Vec<(Rect, usize)>,
    keyboard: keyboard::Keyboard,
    actions: Vec<(Rect, usize, cards::Action)>,
    inline_video: inline_video::State,
    pub recent: Vec<String>,
    pub draft: String,
    pub debounce: Option<Timer>,
    pub unread: bool,
    pub connect: Option<Rect>,
    pub editing: bool,
    pub sync: bool,
    generation: usize,
    pub(super) posts: Vec<Post>,
    totals: Option<HashMap<String, Option<u64>>>,
    pub(super) search_count: Option<(u64, bool)>,
    stacks: Option<stacks::Stacks>,
    favorite_matches: favorite_matches::Matches,
    resolved_tags: HashSet<usize>,
    next: Option<Box<Stream>>,
    more_manually: bool,
    more_button: Option<Rect>,
    slow_sites: crate::explore::SlowSites,
    skip_buttons: Vec<(Rect, String)>,
    pub(super) loading: bool,
    images: HashMap<usize, Option<Texture>>,
    pending: HashSet<usize>,
    status: String,
    no_accounts: bool,
    pub needs_setup: bool,
    scroll: f64,
    max_scroll: f64,
    drag: Option<f64>,
}

impl State {
    pub(super) fn motion_detail(&self) -> Option<(usize, usize)> {
        let index = self.detail.as_ref()?.index;
        let position = self.collection.as_ref().and_then(|grid| grid.detail_position()).unwrap_or(index);
        Some((index, position))
    }

    pub(super) fn hero_tile(&self, index: usize) -> Option<(Rect, Texture)> {
        if self.detail.is_some() || self.collection.is_some() {
            return None;
        }
        let post = self.posts.get(index)?;
        if !post.width.zip(post.height).is_some_and(|(w, h)| w > 0. && h > 0.)
            || !matches!(detail::media_request(post), Some((detail::MediaKind::Image, _)))
        {
            return None;
        }
        let (bounds, _) = self.tiles.iter().find(|(_, head)| self.active_copy(*head) == index)?;
        Some((*bounds, self.images.get(&index)?.as_ref()?.clone()))
    }

    pub(super) fn hero_target(&self, frame: Rect) -> Option<Rect> {
        self.detail.as_ref()?.hero_target(frame)
    }

    fn update_search_count(&mut self) {
        self.search_count = self.totals.as_ref().and_then(|totals| {
            search_result_count(
                totals,
                self.search_posts().iter().map(|post| post.site_id.as_str()),
                self.next.is_some() || self.loading,
            )
        });
    }

    pub(super) fn search_edit_generation(&self) -> Option<usize> {
        (self.open && self.editing && self.feed == Feed::Search).then_some(self.generation)
    }

    fn enter_pool(&mut self) {
        self.library_pool = self.returns_to_library();
    }

    fn returns_to_library(&self) -> bool {
        self.library_origin && self.collection.is_none()
    }

    fn enter_pool_page(&mut self) {
        self.library_anchor = None;
    }

    pub(super) fn more_history(&self) -> bool {
        self.history() && (self.next.is_some() || self.loading)
    }
    pub(super) fn history(&self) -> bool {
        self.feed == Feed::History
    }
    pub(super) fn subscriptions(&self) -> bool {
        self.feed == Feed::Subscriptions
    }
    /// The way back to the feed under a post or a pool.
    fn feed_back_label(&self) -> &'static str {
        if self.subscriptions() {
            "Back to subscriptions"
        } else if self.history() {
            "Back to history"
        } else {
            "Back to explore"
        }
    }

    fn pool_back_label(&self) -> &'static str {
        if self.library_pool {
            "Back to library"
        } else {
            self.feed_back_label()
        }
    }

    fn stream(&self) -> Stream {
        let stream = if self.history() {
            Stream::history(&self.query, &self.sites)
        } else if self.subscriptions() {
            Stream::subscriptions(&self.query, &self.sites, self.unread && !self.tracking_off)
        } else {
            Stream::new(
                self.query.clone(),
                &self.sites,
                self.unread && !self.tracking_off,
            )
        };
        stream
            .with_stacking(self.stacks.is_some())
            .with_slow_sites(self.slow_sites.clone())
    }

    fn active_copy(&self, index: usize) -> usize {
        self.stacks
            .as_ref()
            .map_or(index, |stacks| stacks.active(index))
    }

    fn select_tag(&mut self, tag: &str) -> bool {
        let from_feed = std::mem::take(&mut self.feed) != Feed::Search;
        if from_feed {
            self.query = Search {
                site_ids: self.query.site_ids.take(),
                ..Default::default()
            };
        }
        let current = if self.editing {
            &self.draft
        } else {
            &self.query.tags
        };
        let next = crate::query::append_tag_term(current, tag);
        let changed = from_feed || self.query.tags != next || self.query.sort != Sort::New;
        self.query.tags = next;
        self.query.sort = Sort::New;
        self.draft.clone_from(&self.query.tags);
        self.sync = true;
        self.editing = false;
        self.remove_extra_post();
        self.detail = None;
        changed
    }
}

fn search_result_count<'a>(
    totals: &HashMap<String, Option<u64>>,
    posts: impl ExactSizeIterator<Item = &'a str>,
    more: bool,
) -> Option<(u64, bool)> {
    let mut known = totals.values().flatten().copied().peekable();
    if known.peek().is_none() {
        return (posts.len() > 0).then(|| (posts.len() as u64, more));
    }
    let incomplete = totals.values().any(Option::is_none);
    let count = known.fold(0, u64::saturating_add);
    let unknown_posts = posts
        .filter(|site| totals.get(*site) == Some(&None))
        .count();
    Some((
        count.saturating_add(unknown_posts as u64),
        incomplete && more,
    ))
}

impl Gallery {
    pub(super) fn explore_connect_label(&self) -> &'static str {
        if self.explore.subscriptions() {
            "Configure subscriptions"
        } else if self.explore.history() {
            "Turn on History in Extra"
        } else {
            "Connect an account"
        }
    }

    pub(super) fn explore_reconnected(&mut self, cx: &mut Cx) {
        if !self.explore.open {
            return;
        }
        self.explore.images.retain(|_, image| image.is_some());
        if let Some(detail) = &mut self.explore.detail {
            detail.reconnect_thumbnails();
            if detail.media_failed() {
                self.request_explore_detail(cx);
            }
        }
        if self.explore.collection.is_some() {
            self.reconnect_pool(cx);
        } else if self.explore.detail.is_none()
            && self.explore.library_entry.is_none()
            && self.explore.posts.is_empty()
            && !self.explore.loading
            && !self.explore.history()
        {
            self.restart_explore(cx);
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn open_library_post(
        &mut self,
        cx: &mut Cx,
        anchor: String,
        post: Post,
        poster: Option<Texture>,
    ) {
        self.begin_library_entry(cx, Some(anchor), false, LibraryEntry::Post(post, poster));
    }

    pub(super) fn open_library_search_post(&mut self, cx: &mut Cx, post: Post) {
        self.begin_library_entry(cx, None, false, LibraryEntry::Post(post, None));
    }

    pub(super) fn open_search_post(&mut self, cx: &mut Cx, post: Post) {
        self.open_nearby(cx, post, None);
    }

    pub(in crate::app) fn open_library_pool(
        &mut self,
        cx: &mut Cx,
        site: String,
        id: String,
        name: String,
    ) {
        self.begin_library_entry(cx, None, true, LibraryEntry::Pool { site, id, name });
    }

    fn begin_library_entry(
        &mut self,
        cx: &mut Cx,
        anchor: Option<String>,
        pool: bool,
        entry: LibraryEntry,
    ) {
        let generation = self.explore.generation.wrapping_add(1);
        self.clear_explore_inline_video(cx);
        self.explore.updates.clear(cx);
        self.explore = State {
            open: true,
            generation,
            library_anchor: anchor,
            library_pool: pool,
            library_origin: true,
            library_entry: Some(entry),
            loading: true,
            ..Default::default()
        };
        self.request(cx, Request::ExploreSites(generation));
        self.area.redraw(cx);
    }

    fn finish_library_entry(
        &mut self,
        cx: &mut Cx,
        sites: Result<(Vec<Site>, gooncave_core::ExploreReadPreferences), String>,
    ) {
        let Some(entry) = self.explore.library_entry.take() else {
            return;
        };
        self.explore.loading = false;
        let site_id = match &entry {
            LibraryEntry::Post(post, _) => &post.site_id,
            LibraryEntry::Pool { site, .. } => site,
        };
        let sites = match sites {
            Ok((sites, _)) if sites.iter().any(|site| site.id == *site_id && site.enabled) => sites,
            Ok(_) => {
                self.close_explore(cx);
                self.notices.push_back(imports::Notice::Error(
                    "This site is no longer enabled.".into(),
                ));
                return;
            }
            Err(error) => {
                self.close_explore(cx);
                self.notices.push_back(imports::Notice::Error(error));
                return;
            }
        };
        self.explore.sites = sites;
        let generation = self.explore.generation;
        self.request(cx, Request::BeginPool(generation));
        match entry {
            LibraryEntry::Post(post, poster) => {
                self.explore.posts.push(post);
                if let Some(poster) = poster {
                    self.explore.images.insert(0, Some(poster));
                }
                self.open_explore_detail(cx, 0);
            }
            LibraryEntry::Pool { site, id, name } => {
                self.show_pool(cx, generation, site, id, name);
                self.explore.library_pool = true;
            }
        }
        self.area.redraw(cx);
    }

    pub(super) fn search_explore_tag(&mut self, cx: &mut Cx, tag: &str) {
        if let Some(timer) = self.explore.debounce.take() {
            cx.stop_timer(timer);
        }
        if self.explore.collection.take().is_some() {
            self.request(cx, Request::ClosePool);
        }
        if self.explore.select_tag(tag) {
            self.restart_explore(cx);
        } else {
            self.request(cx, Request::CloseExploreDetail);
        }
        self.area.redraw(cx);
    }

    pub(super) fn open_explore(&mut self, cx: &mut Cx, tag: Option<String>) {
        self.open_feed(cx, tag, Feed::Search);
    }

    pub(super) fn open_feed(&mut self, cx: &mut Cx, tag: Option<String>, feed: Feed) {
        if self.local_history_viewer() {
            self.close_viewer(cx, false);
        }
        if let Some(timer) = self.explore.debounce.take() {
            cx.stop_timer(timer);
        }
        self.flush_reads(cx);
        self.cancel_unsent_matched_favorites(cx);
        self.explore.selection.reset(cx);
        self.completion.dismiss(cx, true);
        self.chrome.close_overlay(false);
        let generation = self.explore.generation.wrapping_add(1);
        self.clear_explore_inline_video(cx);
        self.following.return_from_pool = false;
        self.explore.updates.clear(cx);
        self.explore = State {
            open: true,
            feed,
            generation,
            stacks: self.explore_stack_duplicates.then(Default::default),
            query: Search {
                tags: tag.unwrap_or_default(),
                window: if feed == Feed::History {
                    crate::explore::Window::All
                } else {
                    Default::default()
                },
                ..Default::default()
            },
            unread: self.explore.unread,
            loading: true,
            ..Default::default()
        };
        if feed == Feed::Search {
            self.request(cx, Request::Recent(None));
        }
        self.request(cx, Request::ExploreSites(generation));
        self.area.redraw(cx);
    }
    fn remember_search(&mut self, cx: &Cx, tags: String) {
        if self.explore.feed == Feed::Search && !tags.trim().is_empty() {
            self.request(cx, Request::Recent(Some(tags)));
        }
    }
    pub(super) fn confirm_search(&mut self, cx: &mut Cx) {
        self.remember_search(cx, self.explore.draft.clone());
        self.explore_submit(cx, true);
    }
    pub(super) fn explore_submit(&mut self, cx: &mut Cx, close: bool) {
        if close {
            self.completion.dismiss(cx, true);
        }
        if let Some(timer) = self.explore.debounce.take() {
            cx.stop_timer(timer);
        }
        let tags = self.explore.draft.trim().to_owned();
        if let Some(generation) = self.explore.search_edit_generation() {
            if self.start_post_link(cx, &tags, Some(generation), close) {
                return;
            }
        }
        self.apply_explore_search(cx, tags, close);
    }

    pub(super) fn apply_explore_search(&mut self, cx: &mut Cx, tags: String, close: bool) {
        if close {
            self.explore.editing = false;
        }
        if self.explore.query.tags != tags {
            self.explore.query.tags = tags;
            self.restart_explore(cx);
        }
        self.area.redraw(cx);
    }
    pub(super) fn explore_edit(&mut self) {
        self.explore.editing = true;
        self.explore.sync = true;
        self.explore.draft = self.explore.query.tags.clone();
    }
    pub(super) fn activate_explore_connect(&mut self, cx: &mut Cx) {
        if self.explore.subscriptions() {
            self.open_following(cx);
        } else if self.explore.history() {
            self.close_explore(cx);
            self.settings.open_extra = true;
            self.chrome.settings = true;
        } else {
            self.explore_panel_action(cx, Action::Configure);
        }
    }
    pub(super) fn invalidate_explore_sites(&mut self) {
        self.explore.sites.clear();
        self.explore.no_accounts = false;
    }
    pub(super) fn restart_explore(&mut self, cx: &mut Cx) {
        self.clear_explore_inline_video(cx);
        self.flush_reads(cx);
        self.cancel_unsent_matched_favorites(cx);
        let s = &mut self.explore;
        s.selection.reset(cx);
        let generation = s.generation.wrapping_add(1);
        s.generation = generation;
        s.scroll = 0.;
        s.max_scroll = 0.;
        s.posts.clear();
        s.totals = None;
        s.search_count = None;
        s.stacks = self.explore_stack_duplicates.then(Default::default);
        let favorite_matches = s.favorite_matches.enabled;
        s.favorite_matches = Default::default();
        s.favorite_matches.enabled = favorite_matches;
        s.reasons.clear();
        s.updates.clear(cx);
        s.needs_setup = false;
        s.passed = Default::default();
        s.resolved_tags.clear();
        s.images.clear();
        s.tiles.clear();
        s.actions.clear();
        s.pending.clear();
        s.next = None;
        s.more_manually = false;
        s.more_button = None;
        s.skip_buttons.clear();
        s.loading = false;
        s.status.clear();
        if s.sites.is_empty() {
            self.request(cx, Request::ExploreSites(generation));
        } else {
            let stream = s.stream();
            s.loading = true;
            self.request(cx, Request::ExploreSearch(generation, Box::new(stream)));
            self.watch_explore_progress(cx);
        }
        self.area.redraw(cx);
    }
    pub(super) fn explore_shortcut(&self) -> Option<Quick> {
        let s = &self.explore;
        match self.welcome.appearance.action(Page::Explore) {
            Quick::Unread if !s.history() && !s.tracking_off => Some(Quick::Unread),
            Quick::Subscribe
                if !s.history()
                    && !s.subscriptions()
                    && s.query
                        .tags
                        .split([',', ' ', '\t', '\n'])
                        .any(|t| !t.trim().is_empty()) =>
            {
                Some(Quick::Subscribe)
            }
            _ => None,
        }
    }

    pub(super) fn search_subscribed(&self, search: &str) -> bool {
        self.saved_searches.contains(
            &search
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase(),
        )
    }

    pub(super) fn set_unread(&mut self, cx: &Cx, enabled: bool) {
        if self.explore.history() || self.explore.tracking_off || enabled == self.explore.unread {
            return;
        }
        self.explore.unread = enabled;
        self.request(cx, Request::SaveUnread(enabled));
    }
    pub(super) fn explore_panel_action(&mut self, cx: &mut Cx, action: Action) {
        if action == Action::Reset {
            self.set_unread(cx, false);
        }
        if action == Action::Unread {
            self.set_unread(cx, !self.explore.unread);
        }
        let s = &mut self.explore;
        match action {
            Action::Unread => {}
            Action::Dismiss => {
                self.explore_submit(cx, true);
                return;
            }
            Action::Help => {
                s.panel.toggle_help();
                return;
            }
            Action::Configure => {
                self.open_accounts(cx);
                return;
            }
            Action::Subscribe => {
                let search = if s.editing { &s.draft } else { &s.query.tags }
                    .trim()
                    .to_owned();
                if !search.is_empty() && !self.search_subscribed(&search) {
                    self.request(cx, Request::SubscribeSearch(search));
                }
                return;
            }
            Action::Sort(sort) => s.query.sort = sort,
            Action::Window(window) => s.query.window = window,
            Action::Step(direction) => {
                let Some(date) =
                    panel::shift_date(s.query.window, s.query.date.as_deref(), direction)
                else {
                    return;
                };
                s.query.date = Some(date);
            }
            Action::Site(i) => {
                let Some(site) = s.sites.get(i).filter(|site| {
                    if s.history() {
                        site.enabled
                    } else {
                        searchable(site, &s.query)
                    }
                }) else {
                    return;
                };
                let ids = s.query.site_ids.get_or_insert_with(|| {
                    s.sites
                        .iter()
                        .filter(|site| site.enabled)
                        .map(|site| site.id.clone())
                        .collect()
                });
                if let Some(index) = ids.iter().position(|id| *id == site.id) {
                    ids.remove(index);
                } else {
                    ids.push(site.id.clone());
                }
                if s.sites
                    .iter()
                    .filter(|site| site.enabled)
                    .all(|site| ids.contains(&site.id))
                {
                    s.query.site_ids = None;
                }
            }
            Action::Reset | Action::Clear => {
                if action == Action::Reset {
                    s.query.sort = Sort::New;
                    if s.history() {
                        s.query.window = crate::explore::Window::All;
                    }
                    s.query.site_ids = None;
                }
                s.draft.clear();
                s.sync = true;
            }
        }
        if let Some(timer) = s.debounce.take() {
            cx.stop_timer(timer);
        }
        s.query.tags = s.draft.trim().to_owned();
        self.restart_explore(cx);
    }
    pub(super) fn close_explore(&mut self, cx: &mut Cx) {
        self.clear_explore_inline_video(cx);
        self.completion.dismiss(cx, true);
        self.flush_reads(cx);
        self.cancel_unsent_matched_favorites(cx);
        self.explore.selection.reset(cx);
        if let Some(timer) = self.explore.debounce.take() {
            cx.stop_timer(timer);
        }
        self.request(cx, Request::CloseExplore);
        self.following.return_from_pool = false;
        self.explore.updates.clear(cx);
        self.explore = State {
            generation: self.explore.generation,
            ..Default::default()
        };
        self.chrome.sync_tags = true;
        self.chrome.close_overlay(false);
        self.area.redraw(cx);
    }
    pub(super) fn explore_reply(&mut self, cx: &mut Cx, r: Reply) {
        let r = match r {
            Reply::ExploreSites(generation, result)
                if self.explore.open
                    && self.explore.generation == generation
                    && self.explore.library_entry.is_some() =>
            {
                self.finish_library_entry(cx, result);
                return;
            }
            Reply::Pool(g, token, result) if result.wrote_subscription() => {
                self.pool_reply(cx, g, token, result);
                return;
            }
            other => other,
        };
        if !self.explore.open && !self.local_history_viewer() {
            return;
        }
        let state = &mut self.explore;
        let id = state.generation;
        match r {
            Reply::SubscriptionCount(g, result) if g == id && state.subscriptions() => {
                state.updates.receive(result)
            }
            Reply::ExploreSites(g, res) if g == id => {
                state.loading = false;
                match res {
                    Ok((sites, _)) if sites.is_empty() && state.feed == Feed::Search => {
                        state.no_accounts = true
                    }
                    Ok((sites, prefs)) => {
                        state.tracking_off = !prefs.tracking;
                        state.unread = prefs.unread_only;
                        state.favorite_matches.enabled = prefs.favorite_matches;
                        state.sites = sites;
                        if state.history() && !prefs.tracking {
                            self.area.redraw(cx);
                            return;
                        }
                        let stream = state.stream();
                        state.loading = true;
                        self.request(cx, Request::ExploreSearch(id, Box::new(stream)));
                        self.watch_explore_progress(cx);
                    }
                    Err(e) => state.status = e,
                }
            }
            Reply::ExplorePage(g, stream, res) if g == id => {
                state.loading = false;
                match res {
                    Ok(load) => {
                        state.needs_setup = load.needs_setup;
                        state.reasons.extend(load.reasons);
                        state.updates.start(cx, load.newest_at);
                        state.status = if let Some(error) = load.site_errors.first() {
                            format!("{}: {}", error.site_name, error.error)
                        } else if load.read_hidden {
                            footer::read_status(load.has_more).into()
                        } else if state.history() {
                            "Posts you scroll past or open in Explore, and files you open in the Library, show up here, newest first.".into()
                        } else if state.subscriptions() {
                            "No new posts match your subscriptions.".into()
                        } else {
                            "No posts match this search.".into()
                        };
                        if !load.site_errors.is_empty()
                            && (!state.posts.is_empty() || !load.posts.is_empty())
                        {
                            self.notices
                                .push_back(imports::Notice::Error(state.status.clone()));
                        }
                        state.more_manually = load.more_manually;
                        if load.has_more {
                            state.next = Some(stream)
                        }
                        let extra = state.remove_extra_post();
                        let first = state.posts.len();
                        state.posts.extend(load.posts.into_iter().map(|mut post| {
                            self.post_favorites.reflect(&mut post, &state.sites);
                            if let Some(vote) = state.session_votes.get(&favorite::Key::from(&post))
                            {
                                post.voted = *vote;
                            }
                            self.post_votes.reflect(&mut post);
                            post
                        }));
                        if let Some(stacks) = &mut state.stacks {
                            stacks.append(&state.posts, first..state.posts.len());
                        } else if state.favorite_matches.enabled {
                            state
                                .favorite_matches
                                .groups
                                .append(&state.posts, first..state.posts.len());
                        }
                        if let Some(extra) = extra {
                            state.restore_extra_post(extra);
                        }
                    }
                    Err(e) => state.status = e,
                }
                state.update_search_count();
                self.explore_detail_page_ready(cx);
                self.continue_favorite_matches(cx);
            }
            Reply::SubscriptionProgress(g, value) if g == id => {
                self.receive_explore_progress(value);
            }
            Reply::ExploreTotals(g, totals) if g == id => {
                state.totals = Some(totals.unwrap_or_else(|error| {
                    eprintln!("[developer] Cannot count the Explore search: {error}");
                    HashMap::new()
                }));
                state.update_search_count();
            }
            Reply::ExploreGalleryFavorites(g, revision, result) if g == id => {
                self.gallery_match_reply(cx, revision, result);
            }
            Reply::Pool(g, token, result) if g == id => self.pool_reply(cx, g, token, result),
            Reply::ExploreRelations(g, token, result) if g == id => {
                if let Some(d) = state.detail.as_mut().filter(|d| d.post_token == token) {
                    d.receive_relations(result);
                }
            }
            Reply::RelatedThumb(g, token, index, result) if g == id => {
                if let Some(d) = state.detail.as_mut().filter(|d| d.post_token == token) {
                    d.receive_related_thumb(index, result.map(|data| data.into_new_texture(cx)));
                }
            }
            Reply::ExploreTags(g, token, result) if g == id => {
                if state.receive_tags(token, result) {
                    self.request_explore_detail(cx);
                }
            }
            Reply::ExploreText(g, token, result) if g == id => {
                state.receive_text(token, result);
            }
            Reply::ExploreComments(g, token, result) if g == id => {
                if let Some(detail) = state.detail.as_mut() {
                    detail.receive_comments(token, result);
                }
            }
            Reply::ExploreDetailMedia(g, token, result) => {
                self.explore_detail_media(cx, g, token, result)
            }
            Reply::ExploreTileVideo(g, token, result) if g == id => {
                self.explore_tile_video_reply(cx, token, result);
            }
            Reply::ExploreThumb(g, index, res) if g == id => {
                state.pending.remove(&index);
                let image = match res {
                    Ok(data) => Some(data.into_new_texture(cx)),
                    Err(_) => {
                        eprintln!("[developer] Could not load Explore preview");
                        None
                    }
                };
                state.images.insert(index, image);
            }
            _ => {}
        }
    }
    pub(super) fn explore_input(&mut self, cx: &mut Cx, event: &Event) {
        if self.explore.detail.is_some() {
            self.explore_detail_input(cx, event);
            return;
        }
        if self.explore.collection.is_some() {
            self.pool_input(cx, event);
            return;
        }
        if self.history_selection_input(cx, event) {
            return;
        }
        let frame = self.area.rect(cx);
        if dismiss_requested(event) {
            if self.explore.editing {
                self.explore_submit(cx, true);
            } else if self.chrome.drawer {
                self.chrome.close_overlay(false);
                self.explore.keyboard.dismiss_drawer();
            } else {
                self.close_explore(cx);
            }
        } else if let Event::Scroll(e) = event {
            if self.explore.editing {
                if self.explore.panel.bounds().contains(e.abs) {
                    self.explore.panel.scroll(e.scroll.y);
                }
            } else {
                self.explore.scroll =
                    (self.explore.scroll + e.scroll.y).clamp(0., self.explore.max_scroll);
            }
            e.handled_y.set(true);
        } else {
            let hit = event.hits(cx, self.area);
            if self.explore.editing && self.suggestion_gesture(cx, &hit) {
                return;
            }
            if matches!(hit, Hit::FingerDown(_)) {
                self.completion.dismiss(cx, false);
            }
            match hit {
                Hit::FingerDown(e) => {
                    self.chrome.pointer(e.device.is_touch());
                    self.explore.keyboard.clear();
                    self.history_press(cx, &e);
                    if !self.chrome.drawer
                        && self.explore_grid_active()
                        && self.explore.inline_video.player.seek(cx, e.abs, e.abs)
                    {
                        self.explore.drag = None;
                        return;
                    }
                    self.explore.drag = Some(e.abs.y);
                }
                Hit::FingerMove(e) => {
                    if self.explore_grid_active()
                        && self
                            .explore
                            .inline_video
                            .player
                            .seek(cx, e.abs_start, e.abs)
                    {
                        return;
                    }
                    self.history_drag(cx, &e);
                    if let Some(start) = self.explore.drag.replace(e.abs.y) {
                        if self.explore.editing {
                            self.explore.panel.scroll(start - e.abs.y);
                        } else if !self.chrome.drawer {
                            self.explore.scroll = (self.explore.scroll + start - e.abs.y)
                                .clamp(0., self.explore.max_scroll);
                        }
                    }
                }
                Hit::FingerUp(e) => {
                    self.explore.drag = None;
                    if e.cancelled {
                        self.history_tap(cx, &e);
                        return;
                    }
                    if (e.abs - e.abs_start).length() < AXIS_THRESHOLD && e.is_over {
                        if self.local_history_delete_undo_visible()
                            && self.viewer_action_tap(cx, frame, e.abs_start, e.abs)
                        {
                            return;
                        }
                    }
                    if self.history_tap(cx, &e) {
                        return;
                    }
                    if self.explore_grid_active()
                        && self
                            .explore
                            .inline_video
                            .player
                            .seek(cx, e.abs_start, e.abs)
                    {
                        return;
                    }
                    if (e.abs - e.abs_start).length() < AXIS_THRESHOLD && e.is_over {
                        let button = chrome::lens(frame);
                        let pos = e.abs;
                        if self.explore.editing {
                            if self.setup_tip_tap(cx, pos) {
                                return;
                            }
                            if let Some(action) = self.explore.panel.tap(pos) {
                                self.explore_panel_action(cx, action);
                            }
                        } else if self.chrome.notice.is_some_and(|(bounds, _)| {
                            bounds.contains(e.abs_start) && bounds.contains(pos)
                        }) || self.chrome.drawer
                            || (frame.size.x >= chrome::WIDE && pos.x - frame.pos.x < 248.)
                            || self.chrome.covers_header(pos)
                        {
                            self.chrome_tap(cx, frame, pos);
                        } else if self
                            .explore
                            .updates
                            .button
                            .is_some_and(|r| r.contains(pos) && r.contains(e.abs_start))
                        {
                            self.restart_explore(cx);
                        } else if self.explore_chip_tap(cx, pos) {
                            self.area.redraw(cx);
                            return;
                        } else if button.contains(pos)
                            && !self.explore.selection.active()
                            && !(self.explore.history() && self.explore.tracking_off)
                        {
                            self.explore_edit();
                        } else if self.explore_shortcut().is_some()
                            && !self.explore.selection.active()
                            && (pos - (button.pos + dvec2(-30., 31.))).length() <= 22.
                        {
                            if self.explore_shortcut() == Some(Quick::Subscribe) {
                                self.explore_panel_action(cx, Action::Subscribe);
                            } else {
                                self.set_unread(cx, !self.explore.unread);
                                self.restart_explore(cx);
                            }
                        } else if self
                            .explore
                            .more_button
                            .is_some_and(|r| r.contains(pos) && r.contains(e.abs_start))
                        {
                            self.activate_explore_footer(cx);
                        } else if let Some(name) = self
                            .explore
                            .skip_buttons
                            .iter()
                            .find(|(r, _)| r.contains(pos) && r.contains(e.abs_start))
                            .map(|(_, name)| name.clone())
                        {
                            self.explore.slow_sites.skip(&name);
                        } else if self
                            .offline_action
                            .is_some_and(|r| r.contains(pos) && r.contains(e.abs_start))
                        {
                            self.close_explore(cx);
                        } else if self.explore.connect.is_some_and(|r| r.contains(pos)) {
                            self.activate_explore_connect(cx);
                        } else if !e.device.is_touch()
                            && self.explore_grid_active()
                            && self.explore_inline_video_tap(cx, e.abs_start, pos)
                        {
                            return;
                        } else if let Some(&(_, index, action)) =
                            self.explore.actions.iter().find(|(bounds, _, _)| {
                                bounds.contains(pos) && bounds.contains(e.abs_start)
                            })
                        {
                            match action {
                                cards::Action::Favorite => self.toggle_post_favorite(cx, index),
                                cards::Action::Upvote => self.vote_post(cx, index, 1),
                                cards::Action::Cycle => {
                                    if let Some(stacks) = &mut self.explore.stacks {
                                        stacks.cycle(index);
                                    }
                                }
                            }
                        } else if let Some(&(_, index)) = self
                            .explore
                            .tiles
                            .iter()
                            .find(|(r, _)| r.contains(pos) && r.contains(e.abs_start))
                        {
                            self.open_explore_detail(cx, self.explore.active_copy(index));
                        }
                    }
                }
                _ => return,
            }
        }
        self.area.redraw(cx);
    }
    pub(super) fn draw_explore(&mut self, cx: &mut Cx2d, frame: Rect) {
        if self.explore.detail.is_some() {
            self.draw_explore_detail(cx, frame);
            return;
        }
        if self.explore.collection.is_some() {
            self.draw_pool(cx, frame);
            return;
        }
        self.explore.tiles.clear();
        self.explore.actions.clear();
        let mut rect = self.layout_filters(cx, frame);
        let heads = if let Some(stacks) = &self.explore.stacks {
            Some(stacks.heads().collect::<Vec<_>>())
        } else {
            self.explore.selection.has_removed().then(|| {
                self.explore
                    .selectable_history()
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>()
            })
        };
        let count = heads.as_ref().map_or(self.explore.posts.len(), Vec::len);
        let post_index = |i| heads.as_ref().map_or(i, |indices| indices[i]);
        let posts = (0..count).map(|i| {
            let post = &self.explore.posts[post_index(i)];
            (
                post.created_at.as_deref(),
                post.width
                    .zip(post.height)
                    .map(|(x, y)| (x as u32, y as u32)),
            )
        });
        let grid = FeedGrid::new(
            rect.size.x,
            8.,
            self.max_columns,
            self.explore.subscriptions(),
            posts,
        );
        if let Some(grid) = &grid {
            let notices = self.explore.slow_sites.names().len() as f64 * footer::SLOW_SITE_HEIGHT;
            self.explore.max_scroll =
                (grid.height() + rect.pos.y - frame.pos.y - frame.size.y + 96. + notices).max(0.);
            self.explore.scroll = self.explore.scroll.min(self.explore.max_scroll);
        }
        let scroll = self
            .chrome
            .scroll_page(frame, &mut rect, self.explore.scroll);
        self.viewport = rect;
        self.explore.connect = None;
        self.explore.more_button = None;
        self.explore.skip_buttons.clear();
        let old_text = self.empty_text.color;
        self.empty_text.color = Vec4f::from_u32(self.palette().muted_foreground);
        if self.offline && !self.explore.loading && !self.explore.history() && count == 0 {
            self.draw_offline_prompt(cx, rect, false);
        } else if self.explore.needs_setup
            || self.explore.no_accounts
            || (self.explore.history() && self.explore.tracking_off)
        {
            self.draw_collection_empty(cx, rect, frame);
        } else if count == 0 && (self.explore.loading || self.explore.status.is_empty()) {
            // The status is empty until the sites or the first page arrive.
            self.draw_explore_loading(cx, rect);
        } else if count == 0 {
            let text = &self.explore.status;
            self.empty_text.draw_walk_with_wrap(
                cx,
                Walk {
                    abs_pos: Some(rect.pos),
                    width: Size::Fixed(rect.size.x.max(1.)),
                    height: Size::fit(),
                    ..Default::default()
                },
                Align { x: 0.5, y: 0. },
                true,
                text,
            );
        }

        self.empty_text.color = old_text;
        if let Some(ref grid) = grid {
            let paint = self.scroll_clip(frame, rect, rect.pos.y <= frame.pos.y);
            let paint_scroll = scroll - (rect.pos.y - paint.pos.y);
            let bottom = paint_scroll + paint.size.y;
            self.observe_reads(cx, &grid, heads.as_deref(), scroll, scroll + rect.size.y);
            cx.begin_turtle(
                Walk {
                    abs_pos: Some(paint.pos),
                    width: Size::Fixed(paint.size.x.max(1.)),
                    height: Size::Fixed(paint.size.y.max(1.)),
                    ..Default::default()
                },
                Layout::default(),
            );
            let id = self.explore.generation;
            let tiles: Vec<_> = grid
                .visible(paint_scroll, bottom)
                .map(|tile| {
                    let bounds = Rect {
                        pos: rect.pos + dvec2(tile.x, tile.y - scroll),
                        size: dvec2(tile.width, tile.height),
                    };
                    (bounds, post_index(tile.index))
                })
                .collect();
            self.explore.tiles.clone_from(&tiles);
            grid.draw_headings(self, cx, paint, paint_scroll);
            self.draw_history_selection(cx);
            if self.explore_grid_active() {
                let motion_sources: Vec<_> = grid
                    .visible(
                        (scroll - super::grid_motion::MARGIN).max(0.),
                        bottom + super::grid_motion::MARGIN,
                    )
                    .filter_map(|tile| {
                        let index = self.explore.active_copy(post_index(tile.index));
                        if self
                            .explore
                            .inline_video
                            .player
                            .has_entry(&index.to_string())
                        {
                            return None;
                        }
                        super::grid_motion::explore_source(
                            &self.explore.posts[index],
                            !self.offline,
                        )
                    })
                    .collect();
                for source in motion_sources {
                    self.grid_motion.observe(source);
                }
            }
            if self.explore_grid_active() && !self.offline {
                let nearby = grid
                    .visible((scroll - rect.size.y).max(0.), bottom + rect.size.y)
                    .map(|tile| self.explore.active_copy(post_index(tile.index)).to_string())
                    .collect::<Vec<_>>();
                self.retain_explore_inline_video(cx, &nearby);
            } else {
                self.clear_explore_inline_video(cx);
            }
            let mut visible = HashSet::new();
            for (bounds, head) in tiles {
                let i = self.explore.active_copy(head);
                visible.insert(i);
                if let Some(Some(texture)) = self.explore.images.get(&i) {
                    self.picture.border_radius = 8.;
                    draw_thumbnail(cx, &mut self.picture, texture, bounds);
                } else {
                    self.surface.color = Vec4f::from_u32(0x1a1a1aff);
                    self.surface.draw_abs(cx, bounds);
                    if !self.explore.images.contains_key(&i)
                        && self.explore.pending.len() < worker::EXPLORE_THUMB_LIMIT
                        && self.explore.pending.insert(i)
                    {
                        let p = &self.explore.posts[i];
                        if let Some(url) = p.preview_url.as_ref().or(p.sample_url.as_ref()) {
                            self.request(
                                cx,
                                Request::ExploreThumb(id, i, url.clone(), p.site_id == "library"),
                            );
                        } else {
                            self.explore.pending.remove(&i);
                            self.explore.images.insert(i, None);
                        }
                    }
                }
                self.draw_explore_inline_video(cx, bounds, rect, i);
                if self.explore_grid_active()
                    && !self.explore.inline_video.player.has_entry(&i.to_string())
                {
                    if let Some(source) =
                        super::grid_motion::explore_source(&self.explore.posts[i], !self.offline)
                    {
                        self.grid_motion
                            .draw(cx, &source, bounds, &mut self.picture);
                    }
                }
                self.draw_card_actions(cx, bounds, head, i);
                self.draw_history_selection_check(cx, bounds, head);
            }
            cx.end_turtle();
            self.explore.actions.retain_mut(|(bounds, _, _)| {
                *bounds = bounds.clip((rect.pos, rect.pos + rect.size));
                bounds.size.x > 0. && bounds.size.y > 0.
            });
            self.explore.images.retain(|i, _| visible.contains(i));
            if count > 0
                || !(self.offline || self.explore.needs_setup || self.explore.no_accounts)
            {
                let y = rect.pos.y + grid.height() - scroll + if count == 0 { 48. } else { 12. };
                self.draw_explore_footer(cx, rect, frame, y);
            }
        }
        let heads = heads.unwrap_or_else(|| (0..count).collect());
        self.explore
            .keyboard
            .update(grid, heads, rect, frame, scroll, self.explore.generation);
        self.chrome_draw(cx, frame);
        self.draw_explore_grid_focus(cx);
        self.draw_subscription_updates(cx, rect, frame);
        if self.explore.editing {
            self.draw_explore_panel(cx, frame);
            if let Some(input) = self.explore.panel.editor(false) {
                self.draw_completions(cx, frame, input, false);
            }
        } else {
            self.draw_history_selection_bar(cx, frame);
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_searches_with_known_unknown_and_unavailable_site_totals() {
        let totals = HashMap::from([("known".into(), Some(1_001)), ("unknown".into(), None)]);
        let posts = ["known", "unknown", "unknown"];
        assert_eq!(
            search_result_count(&totals, posts.into_iter(), true),
            Some((1_003, true))
        );
        assert_eq!(
            search_result_count(&totals, posts.into_iter(), false),
            Some((1_003, false))
        );
        let known_only = HashMap::from([("known".into(), Some(0))]);
        assert_eq!(
            search_result_count(&known_only, [].into_iter(), true),
            Some((0, false))
        );
        assert_eq!(
            search_result_count(&HashMap::new(), posts.into_iter(), true),
            Some((3, true))
        );
        assert_eq!(
            search_result_count(&HashMap::new(), [].into_iter(), false),
            None
        );
    }

    #[test]
    fn pool_keeps_library_back_until_a_pool_page_opens_the_next_pool() {
        for library_anchor in [Some("file".into()), None] {
            let mut state = State {
                library_anchor,
                library_origin: true,
                ..Default::default()
            };
            assert!(state.returns_to_library());
            state.enter_pool();
            state.collection = Some(collection::Grid::new(
                1,
                "site".into(),
                "21".into(),
                "Pool".into(),
            ));
            assert!(state.library_pool);
            state.enter_pool_page();
            assert!(state.library_pool);
            assert!(state.library_anchor.is_none());
            assert!(!state.returns_to_library());
            state.enter_pool();
            assert!(!state.library_pool);
            assert!(state.library_origin);
        }
    }

    #[test]
    fn searching_from_a_feed_keeps_even_an_explicit_empty_site_selection() {
        for feed in [Feed::History, Feed::Subscriptions] {
            for sites in [Some(vec!["configured".into()]), Some(Vec::new()), None] {
                let mut state = State {
                    feed,
                    query: Search {
                        tags: "old feed query".into(),
                        site_ids: sites.clone(),
                        window: crate::explore::Window::Week,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                assert!(state.select_tag("new_tag"));
                assert!(state.feed == Feed::Search);
                assert_eq!(state.query.tags, "new_tag");
                assert_eq!(state.query.site_ids, sites);
                assert_eq!(state.query.window, Search::default().window);
            }
        }
    }

    #[test]
    fn tag_search_keeps_the_seed_and_selected_sites_and_resets_order() {
        let mut state = State {
            query: Search {
                tags: "tree -fox".into(),
                sort: Sort::Popular,
                site_ids: Some(vec!["s".into()]),
                ..Default::default()
            },
            unread: true,
            ..Default::default()
        };
        assert!(state.select_tag("fox"));
        assert_eq!(state.query.tags, "tree fox");
        assert_eq!(state.draft, state.query.tags);
        assert!(state.unread);
        assert_eq!(state.query.site_ids, Some(vec!["s".into()]));
        assert_eq!(state.query.sort, Sort::New);
        assert!(!state.select_tag("fox"));
        state.editing = true;
        state.draft.clear();
        assert!(state.select_tag("fox"));
        assert_eq!(state.query.tags, "fox");
    }
}

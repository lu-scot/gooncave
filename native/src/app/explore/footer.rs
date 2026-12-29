//! What stands under the loaded posts: the next page, its progress, or marking everything read.

use super::*;
use crate::library_sources::site_list;

const PROGRESS_SECONDS: f64 = 0.5;
/// A line, its button and the gaps around them.
pub(super) const SLOW_SITE_HEIGHT: f64 = 68.;
const ALL_READ: &str = "You have read everything this search has.";
const LOADED_READ: &str = "Everything loaded so far was already read.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Footer {
    Loading,
    LoadMore,
    MarkRead,
}

impl Footer {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Loading => "Loading more posts",
            Self::LoadMore => "Load more",
            Self::MarkRead => "Mark as read",
        }
    }
}

/// How far the Subscriptions sync got, asked for while its feed waits for posts.
#[derive(Default)]
pub(super) struct Progress {
    timer: Option<Timer>,
    value: gooncave_core::ExploreSubscriptionsProgress,
}

impl Progress {
    /// What the sync is doing, or None when none reports.
    fn label(&self) -> Option<String> {
        let (_, total) = self.value.read.zip(self.value.total)?;
        let sites = site_list(self.value.sites.as_deref().unwrap_or_default());
        Some(if total == 0 {
            format!("Looking for older {sites} posts…")
        } else if sites.is_empty() {
            "Reading your searches…".into()
        } else {
            format!("Loading {sites} posts…")
        })
    }

    /// One search goes from none read to done with nothing between, so it shows no count.
    fn count(&self) -> Option<String> {
        let (read, total) = self.value.read.zip(self.value.total)?;
        (total > 1).then(|| format!("{read} of {total}"))
    }

    fn slow(&self) -> Option<String> {
        self.value.read.zip(self.value.total)?;
        let slow = &self.value.slow_sites;
        if self.value.slow_connection {
            Some("Your connection is slower than usual.".into())
        } else if slow.is_empty() {
            None
        } else {
            let verb = if slow.len() > 1 { "are" } else { "is" };
            Some(format!(
                "{} {verb} answering slower than usual.",
                site_list(slow)
            ))
        }
    }

    /// The lines of a feed with no post yet.
    fn first_load(&self) -> Vec<String> {
        [
            Some(self.label().unwrap_or_else(|| "Loading posts…".into())),
            self.count(),
            self.slow(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The line under the progress of a further page.
    fn next_page(&self) -> Option<String> {
        let older = self.label().filter(|_| self.value.total == Some(0));
        let lines: Vec<_> = [older, self.slow()].into_iter().flatten().collect();
        (!lines.is_empty()).then(|| lines.join(" "))
    }
}

/// Why a feed that hid read posts shows none.
pub(super) fn read_status(has_more: bool) -> &'static str {
    if has_more {
        LOADED_READ
    } else {
        ALL_READ
    }
}

impl State {
    pub(super) fn footer(&self) -> Option<Footer> {
        if self.next.is_some() {
            Some(Footer::LoadMore)
        } else if self.posts.is_empty() {
            None
        } else if self.loading {
            Some(Footer::Loading)
        } else {
            (self.unread && !self.tracking_off && !self.history()).then_some(Footer::MarkRead)
        }
    }

    /// Queues every loaded post that scrolling did not mark yet.
    fn queue_loaded_reads(&mut self) {
        // Loading more of History must not move its posts back to the top.
        if self.tracking_off || self.history() {
            return;
        }
        for (index, post) in self.posts.iter().enumerate() {
            if post.site_id != "library" && self.passed.marked.insert(index) {
                self.passed.pending.push(post.clone());
            }
        }
    }

    fn clear_read_posts(&mut self) {
        self.posts.clear();
        self.stacks = self.stacks.is_some().then(Default::default);
        let favorite_matches = self.favorite_matches.enabled;
        self.favorite_matches = Default::default();
        self.favorite_matches.enabled = favorite_matches;
        self.passed = Default::default();
        self.images.clear();
        self.pending.clear();
        self.tiles.clear();
        self.actions.clear();
        self.scroll = 0.;
        self.status = ALL_READ.into();
    }
}

impl Gallery {
    pub(super) fn activate_explore_footer(&mut self, cx: &mut Cx) {
        match self.explore.footer() {
            Some(Footer::LoadMore) => {
                self.explore.queue_loaded_reads();
                self.flush_reads(cx);
                if let Some(stream) = self.explore.next.take() {
                    self.explore.loading = true;
                    self.request(cx, Request::ExploreSearch(self.explore.generation, stream));
                    self.watch_explore_progress(cx);
                }
            }
            Some(Footer::MarkRead) => {
                self.explore.queue_loaded_reads();
                self.flush_reads(cx);
                self.clear_explore_inline_video(cx);
                self.cancel_unsent_matched_favorites(cx);
                self.explore.clear_read_posts();
            }
            Some(Footer::Loading) | None => return,
        }
        self.area.redraw(cx);
    }

    /// Asks for the progress of the Subscriptions feed until its page arrives.
    pub(super) fn watch_explore_progress(&mut self, cx: &mut Cx) {
        self.explore.progress.value = Default::default();
        if self.explore.subscriptions() && self.explore.progress.timer.is_none() {
            self.explore.progress.timer = Some(cx.start_interval(PROGRESS_SECONDS));
        }
    }

    /// Returns whether `event` was the progress timer's.
    pub(super) fn explore_progress_event(&mut self, cx: &mut Cx, event: &Event) -> bool {
        let s = &mut self.explore;
        let Some(timer) = s.progress.timer.filter(|t| t.is_event(event).is_some()) else {
            return false;
        };
        if s.open && s.subscriptions() && s.loading {
            let generation = s.generation;
            self.request(cx, Request::SubscriptionProgress(generation));
        } else {
            cx.stop_timer(timer);
            s.progress = Default::default();
        }
        true
    }

    pub(super) fn receive_explore_progress(
        &mut self,
        value: gooncave_core::ExploreSubscriptionsProgress,
    ) {
        if self.explore.loading {
            self.explore.progress.value = value;
        }
    }

    /// The wave and its lines, while the feed has no post.
    pub(super) fn draw_explore_loading(&mut self, cx: &mut Cx2d, rect: Rect) {
        let lines = if self.explore.subscriptions() {
            self.explore.progress.first_load()
        } else {
            vec!["Loading images…".into()]
        };
        let center = rect.pos.x + rect.size.x / 2.;
        let mut y = rect.pos.y + 64.;
        self.draw_wave(cx, center, y, rect.size.x);
        y += 32.;
        for line in lines {
            y = self.draw_centered_line(cx, rect, y, &line) + 8.;
        }
        self.draw_slow_sites(cx, rect, y + 8.);
    }

    /// The sites that keep this page waiting, each with the button that goes on without it.
    fn draw_slow_sites(&mut self, cx: &mut Cx2d, rect: Rect, mut y: f64) {
        for name in self.explore.slow_sites.names() {
            let line = format!("{name} is taking a long time to answer.");
            y = self.draw_centered_line(cx, rect, y, &line) + 4.;
            let visible = y >= rect.pos.y && y + 32. <= rect.pos.y + rect.size.y;
            let button = self.draw_list_button(cx, rect, y, &format!("Skip {name}"), visible);
            self.explore.skip_buttons.push((button, name));
            y += 44.;
        }
    }

    pub(in crate::app) fn draw_centered_line(
        &mut self,
        cx: &mut Cx2d,
        rect: Rect,
        mut y: f64,
        text: &str,
    ) -> f64 {
        let lines = chrome::notice_lines(text, rect.size.x.max(1.), |line| {
            tags::measure(cx, &mut self.empty_label, line)
        });
        for line in lines {
            let width = tags::measure(cx, &mut self.empty_label, line);
            let x = rect.pos.x + (rect.size.x - width) / 2.;
            self.empty_label.draw_abs(cx, dvec2(x, y), line);
            y += 20.;
        }
        y
    }

    /// Draws the footer with its top at `y`. Its button keeps its place outside the viewport, so
    /// Tab can scroll to it.
    pub(super) fn draw_explore_footer(&mut self, cx: &mut Cx2d, rect: Rect, frame: Rect, y: f64) {
        let Some(footer) = self.explore.footer() else {
            return;
        };
        let visible = y >= rect.pos.y && y + 32. <= frame.pos.y + frame.size.y;
        if footer == Footer::Loading {
            if visible {
                self.draw_wave(cx, rect.pos.x + rect.size.x / 2., y, rect.size.x);
                let mut below = y + 24.;
                if let Some(line) = self.explore.progress.next_page() {
                    below = self.draw_centered_line(cx, rect, below, &line);
                }
                self.draw_slow_sites(cx, rect, below);
            }
            return;
        }
        let button = self.draw_list_button(cx, rect, y, footer.label(), visible);
        self.explore.more_button = Some(button);
    }

    /// A pill button centered under a list with its top at `y`. Drawn only when `visible`, but its
    /// bounds are returned either way so Tab can reach it.
    pub(in crate::app) fn draw_list_button(
        &mut self,
        cx: &mut Cx2d,
        rect: Rect,
        y: f64,
        label: &str,
        visible: bool,
    ) -> Rect {
        let width = self.pill_width(cx, label);
        let pos = dvec2(rect.pos.x + (rect.size.x - width) / 2., y);
        self.draw_pill(cx, pos, width, label, self.palette().button, visible)
    }

    /// The width of a pill button that holds `label`.
    pub(in crate::app) fn pill_width(&mut self, cx: &mut Cx2d, label: &str) -> f64 {
        tags::measure(cx, &mut self.empty_label, label) + 28.
    }

    /// A 32 px pill with `label` at `pos`, filled with `color`.
    pub(in crate::app) fn draw_pill(
        &mut self,
        cx: &mut Cx2d,
        pos: DVec2,
        width: f64,
        label: &str,
        color: u32,
        visible: bool,
    ) -> Rect {
        let button = Rect {
            pos,
            size: dvec2(width, 32.),
        };
        if visible {
            self.pill(cx, button, color);
            let old_color = self.empty_label.color;
            self.empty_label.color = Vec4f::from_u32(self.palette().foreground);
            self.empty_label
                .draw_abs(cx, button.pos + dvec2(14., 7.), label);
            self.empty_label.color = old_color;
        }
        button
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn post(site: &str, id: usize) -> Post {
        serde_json::from_value(json!({
            "remoteId": id.to_string(), "siteId": site, "siteName": site, "engine": "e621",
            "sourceUrl": "https://fixture.invalid/posts", "tags": [], "read": false, "favorited": false, "favoriteDeclined": false
        }))
        .unwrap()
    }

    fn state(unread: bool) -> State {
        State {
            posts: (0..3).map(|id| post("one", id)).collect(),
            unread,
            ..Default::default()
        }
    }

    #[test]
    fn a_further_page_waits_for_the_button_and_the_end_offers_to_mark_all_read() {
        let mut s = state(true);
        s.next = Some(Box::new(Stream::new(Search::default(), &[], true)));
        assert_eq!(s.footer(), Some(Footer::LoadMore));
        s.next = None;
        s.loading = true;
        assert_eq!(s.footer(), Some(Footer::Loading));
        s.loading = false;
        assert_eq!(s.footer(), Some(Footer::MarkRead));
        s.tracking_off = true;
        assert_eq!(s.footer(), None);
        assert_eq!(state(false).footer(), None);
        s = state(true);
        s.feed = Feed::History;
        assert_eq!(s.footer(), None);
    }

    #[test]
    fn loading_more_queues_each_loaded_post_once_and_never_in_history() {
        let mut s = state(false);
        s.posts.push(post("library", 9));
        s.passed.marked.insert(1);
        s.queue_loaded_reads();
        let queued = |s: &State| -> Vec<_> {
            s.passed
                .pending
                .iter()
                .map(|p| p.remote_id.clone())
                .collect()
        };
        assert_eq!(queued(&s), ["0", "2"]);
        s.queue_loaded_reads();
        assert_eq!(queued(&s), ["0", "2"]);
        for (feed, off) in [(Feed::History, false), (Feed::Search, true)] {
            let mut s = state(false);
            s.feed = feed;
            s.tracking_off = off;
            s.queue_loaded_reads();
            assert!(s.passed.pending.is_empty());
        }
    }

    #[test]
    fn marking_all_read_empties_the_feed_and_says_why() {
        let mut s = state(true);
        s.favorite_matches.enabled = true;
        s.scroll = 90.;
        s.clear_read_posts();
        assert!(s.posts.is_empty() && s.footer().is_none() && s.scroll == 0.);
        assert!(s.favorite_matches.enabled);
        assert_eq!(s.status, read_status(false));
        assert_ne!(read_status(true), read_status(false));
    }

    #[test]
    fn progress_names_the_sites_the_count_and_what_is_slow() {
        let progress = |read, total, sites: &[&str], slow: &[&str], connection| Progress {
            timer: None,
            value: gooncave_core::ExploreSubscriptionsProgress {
                read,
                total,
                sites: Some(sites.iter().map(|s| s.to_string()).collect()),
                slow_sites: slow.iter().map(|s| s.to_string()).collect(),
                slow_connection: connection,
            },
        };
        assert_eq!(Progress::default().first_load(), ["Loading posts…"]);
        assert_eq!(Progress::default().next_page(), None);
        assert_eq!(
            progress(Some(2), Some(5), &["A", "B", "C"], &["A", "B"], false).first_load(),
            [
                "Loading A, B, and C posts…",
                "2 of 5",
                "A and B are answering slower than usual."
            ]
        );
        assert_eq!(
            progress(Some(0), Some(1), &[], &[], false).first_load(),
            ["Reading your searches…"]
        );
        assert_eq!(
            progress(Some(0), Some(0), &["A"], &["A"], true)
                .next_page()
                .unwrap(),
            "Looking for older A posts… Your connection is slower than usual."
        );
    }
}

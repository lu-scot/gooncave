use super::*;
use gooncave_core as core;

const SETTLE: f64 = 0.15;
const RETRIES: [f64; 9] = [3., 6., 12., 25., 45., 60., 90., 120., 120.];

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Key {
    pub(super) site: String,
    pub(super) remote: String,
}
impl From<&Post> for Key {
    fn from(p: &Post) -> Self {
        Self {
            site: p.site_id.clone(),
            remote: p.remote_id.clone(),
        }
    }
}
impl Key {
    pub(super) fn matches(&self, p: &Post) -> bool {
        self.site == p.site_id && self.remote == p.remote_id
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    User,
    Copy,
    Automatic(usize),
}

pub(in crate::app) struct Write {
    key: Key,
    account_revision: String,
    origin: Origin,
    add: bool,
    vote: bool,
}
enum Saved {
    Added(core::ExploreFavorite),
    Removed(core::ExploreUnfavorite),
}
pub(in crate::app) struct ResultMessage {
    write: Write,
    result: Result<Saved, core::Error>,
}
impl Write {
    pub(in crate::app) async fn run(self, db: &core::db::Database) -> ResultMessage {
        let result = async {
            if self.origin != Origin::User && !core::keeps_every_favorite(db).await? {
                return Err(core::Error::Refused {
                    code: "MATCHED_FAVORITES_DISABLED",
                    message: "Keep every favorite is off.".into(),
                });
            }
            if self.add {
                core::favorite_explore_post(
                    db,
                    &self.key.site,
                    &self.key.remote,
                    &self.account_revision,
                    self.vote,
                )
                .await
                .map(Saved::Added)
            } else {
                core::unfavorite_explore_post(
                    db,
                    &self.key.site,
                    &self.key.remote,
                    &self.account_revision,
                )
                .await
                .map(Saved::Removed)
            }
        }
        .await;
        ResultMessage {
            write: self,
            result,
        }
    }
}

#[derive(Default)]
pub(in crate::app) struct State {
    pub(in crate::app) auto_vote: bool,
    changes: Vec<Change>,
}
struct Change {
    key: Key,
    account_revision: String,
    origin: Origin,
    name: String,
    confirmed: bool,
    desired: bool,
    vote: bool,
    timer: Option<Timer>,
    sending: bool,
    retries: usize,
}
impl Change {
    fn next(&self) -> Option<Write> {
        (self.desired != self.confirmed && !self.sending && self.timer.is_none()).then(|| Write {
            key: self.key.clone(),
            account_revision: self.account_revision.clone(),
            origin: self.origin,
            add: self.desired,
            vote: self.desired && self.vote,
        })
    }
}
impl State {
    pub(super) fn pending(&self, key: &Key) -> bool {
        self.changes.iter().any(|c| &c.key == key)
    }
    pub(super) fn automatic_in_progress(&self) -> bool {
        self.changes
            .iter()
            .any(|change| matches!(change.origin, Origin::Automatic(_)))
    }

    pub(super) fn reflect(&self, post: &mut Post, sites: &[Site]) {
        let Some(site) = sites.iter().find(|site| site.id == post.site_id) else {
            return;
        };
        if let Some(change) = self
            .changes
            .iter()
            .find(|c| c.account_revision == site.account_revision && c.key.matches(post))
        {
            post.favorited = change.desired;
        }
    }
    fn dispatch(&mut self) -> Vec<Write> {
        self.changes
            .retain(|c| c.sending || c.desired != c.confirmed);
        let mut sites = HashSet::new();
        let mut writes = Vec::new();
        for c in &mut self.changes {
            // One queue per site keeps later additions behind a rate-limited favorite.
            if c.desired && !sites.insert(&c.key.site) {
                continue;
            }
            if let Some(write) = c.next() {
                c.sending = true;
                writes.push(write);
            }
        }
        writes
    }
}
impl super::State {
    pub(super) fn can_favorite(&self, post: &Post) -> bool {
        self.sites
            .iter()
            .any(|s| s.id == post.site_id && s.enabled && s.can_favorite)
    }
}
impl Gallery {
    fn dispatch_post_favorites(&mut self, cx: &mut Cx) {
        for write in self.post_favorites.dispatch() {
            self.request(cx, Request::PostFavorite(write));
        }
    }
    pub(super) fn toggle_post_favorite(&mut self, cx: &mut Cx, index: usize) {
        if self
            .explore
            .posts
            .get(index)
            .is_some_and(|post| post.favorited && self.explore.can_favorite(post))
        {
            for copy in self.explore.favorited_copies(index) {
                self.queue_post_favorite(cx, copy, Origin::Copy);
            }
        }
        self.queue_post_favorite(cx, index, Origin::User);
        self.continue_favorite_matches(cx);
    }

    pub(super) fn queue_matched_favorite(&mut self, cx: &mut Cx, index: usize) {
        self.queue_post_favorite(cx, index, Origin::Automatic(self.explore.generation));
    }

    pub(super) fn cancel_unsent_matched_favorites(&mut self, cx: &mut Cx) {
        let mut abandoned = Vec::new();
        self.post_favorites.changes.retain_mut(|change| {
            if change.sending || !matches!(change.origin, Origin::Automatic(_)) {
                return true;
            }
            if let Some(timer) = change.timer.take() {
                cx.stop_timer(timer);
            }
            abandoned.push(change.key.clone());
            false
        });
        for key in abandoned {
            self.reconcile_vote(cx, &key);
        }
    }

    fn queue_post_favorite(&mut self, cx: &mut Cx, index: usize, origin: Origin) {
        let Some(post) = self.explore.posts.get(index) else {
            return;
        };
        let post = post.clone();
        self.queue_post_favorite_for(cx, &post, origin);
    }

    pub(super) fn favorite_batch_post(&mut self, cx: &mut Cx, post: &Post, site: &Site) {
        self.queue_post_favorite_at(cx, post, Origin::User, site);
        self.continue_favorite_matches(cx);
    }

    fn queue_post_favorite_for(&mut self, cx: &mut Cx, post: &Post, origin: Origin) {
        let Some(site) = self
            .explore
            .sites
            .iter()
            .find(|site| site.id == post.site_id && site.enabled && site.can_favorite)
            .cloned()
        else {
            return;
        };
        self.queue_post_favorite_at(cx, post, origin, &site);
    }

    fn queue_post_favorite_at(&mut self, cx: &mut Cx, post: &Post, origin: Origin, site: &Site) {
        let key = Key::from(post);
        self.explore.favorite_matches.remember(key.clone());
        let vote = self.post_favorites.auto_vote
            && post.voted != Some(1)
            && site.enabled
            && site.can_vote
            && !self.post_votes.busy(post);
        let desired = !post.favorited;
        let changes = &mut self.post_favorites.changes;
        if let Some(change) = changes
            .iter_mut()
            .find(|c| c.key.matches(post) && c.account_revision == site.account_revision)
        {
            change.desired = desired;
            if origin == Origin::User {
                change.origin = Origin::User;
            }
            if !change.sending && desired == change.confirmed {
                if let Some(t) = change.timer.take() {
                    cx.stop_timer(t);
                }
            }
        } else {
            if vote && desired {
                self.post_votes.automatic(key.clone(), post);
            }
            changes.push(Change {
                key: key.clone(),
                account_revision: site.account_revision.clone(),
                origin,
                name: post.site_name.clone(),
                confirmed: post.favorited,
                desired,
                vote,
                timer: Some(cx.start_timeout(SETTLE)),
                sending: false,
                retries: 0,
            });
        }
        for current in self.explore.posts.iter_mut().filter(|p| key.matches(p)) {
            current.favorited = desired;
        }
        self.dispatch_post_favorites(cx);
        self.reconcile_vote(cx, &key);
        self.area.redraw(cx);
    }
    pub(in crate::app) fn post_favorite_event(&mut self, cx: &mut Cx, event: &Event) {
        if !matches!(event, Event::Timer(_)) {
            return;
        }
        if let Some(c) = self
            .post_favorites
            .changes
            .iter_mut()
            .find(|c| c.timer.is_some_and(|t| t.is_event(event).is_some()))
        {
            c.timer = None;
            if matches!(c.origin, Origin::Automatic(generation) if
                self.explore.generation != generation || !self.explore.open)
            {
                c.desired = c.confirmed;
            }
            self.dispatch_post_favorites(cx);
            self.continue_favorite_matches(cx);
        }
    }
    pub(in crate::app) fn post_favorite_reply(&mut self, cx: &mut Cx, msg: ResultMessage) {
        let batched = msg.write.origin == Origin::User
            && self.is_explore_batch_target(
                &msg.write.key.site,
                &msg.write.key.remote,
                Some(msg.write.add),
            );
        let batch_reply = (msg.write.origin == Origin::User).then(|| {
            let result = match &msg.result {
                Err(error) => Err(error.to_string()),
                _ => Ok(()),
            };
            (msg.write.key.clone(), msg.write.add, result)
        });
        let Some(c) =
            self.post_favorites.changes.iter_mut().find(|c| {
                c.key == msg.write.key && c.account_revision == msg.write.account_revision
            })
        else {
            return;
        };
        c.sending = false;
        let current_account = self.explore.sites.iter().any(|site| {
            site.id == c.key.site && site.account_revision == msg.write.account_revision
        });
        let post_index = current_account
            .then(|| {
                self.explore
                    .posts
                    .iter()
                    .position(|post| c.key.matches(post))
            })
            .flatten();
        let current_search = !matches!(c.origin, Origin::Automatic(generation) if
            self.explore.generation != generation || !self.explore.open);
        let mut recheck_matches = false;
        let mut post = post_index.map(|index| &mut self.explore.posts[index]);
        let mut pool_update = None;
        match msg.result {
            Ok(saved) => {
                c.confirmed = msg.write.add;
                c.retries = 0;
                self.updated = true;
                if let Some(p) = post.as_mut() {
                    p.favorite_declined = !c.confirmed;
                }
                let mut file_change = None;
                match saved {
                    Saved::Added(core::ExploreFavorite::Imported {
                        file_id,
                        vote_error,
                    }) => {
                        if let Some(p) = post.as_mut() {
                            p.library_file_id = Some(file_id.clone());
                        }
                        file_change = Some(Some(file_id));
                        recheck_matches = current_account && msg.write.origin == Origin::User;
                        if msg.write.vote {
                            c.vote = false;
                            if vote_error.is_none() && current_account && self.explore.open {
                                self.explore.session_votes.insert(c.key.clone(), Some(1));
                            }
                            if self.post_votes.auto_reply(&c.key, vote_error.is_none()) {
                                if let Some(error) = vote_error {
                                    self.notices.push_back(imports::Notice::Error(format!(
                                        "Could not save your vote on {}: {error}",
                                        c.name
                                    )));
                                }
                            }
                        }
                    }
                    Saved::Added(core::ExploreFavorite::PendingImport { message }) => {
                        c.vote = false;
                        if msg.write.vote {
                            self.post_votes.auto_reply(&c.key, false);
                        }
                        if c.desired {
                            self.notices.push_back(imports::Notice::Error(message));
                        }
                    }
                    Saved::Removed(result) => {
                        if result.removed_local_file {
                            file_change = Some(None);
                            if let Some(p) = post.as_mut() {
                                p.library_file_id = None;
                            }
                        }
                    }
                }
                pool_update = Some((c.confirmed, file_change));
                if c.confirmed != c.desired {
                    c.timer = Some(cx.start_timeout(SETTLE));
                }
            }
            Err(core::Error::Refused {
                code: "BOORU_RATE_LIMITED",
                ..
            }) if current_search && msg.write.add && c.retries < RETRIES.len() => {
                if c.desired {
                    if c.retries == 0 && !batched {
                        self.notices.push_back(imports::Notice::Error(format!(
                            "{} is not taking favorites right now. Retrying automatically…",
                            c.name
                        )));
                    }
                    c.timer = Some(cx.start_timeout(RETRIES[c.retries]));
                    c.retries += 1;
                }
            }
            Err(error) => {
                c.desired = c.confirmed;
                if matches!(
                    error,
                    core::Error::Refused {
                        code: "MATCHED_FAVORITES_DISABLED",
                        ..
                    }
                ) {
                    self.explore.favorite_matches.enabled = false;
                } else if current_search && !batched {
                    self.notices.push_back(imports::Notice::Error(format!(
                        "Could not update the favorite on {}: {error}",
                        c.name
                    )));
                }
            }
        }
        if let Some(p) = post {
            p.favorited = c.desired;
        }
        if let Some((confirmed, file_change)) = pool_update {
            if let Some(grid) = self.explore.collection.as_mut().filter(|_| current_account) {
                grid.update_favorite(
                    &msg.write.key,
                    confirmed,
                    Some(!confirmed),
                    file_change.as_ref().map(Option::as_deref),
                );
            }
        }

        self.dispatch_post_favorites(cx);
        self.reconcile_vote(cx, &msg.write.key);
        if recheck_matches && self.explore.favorite_matches.enabled {
            self.explore.favorite_matches.recheck();
        }
        self.continue_favorite_matches(cx);
        if let Some((key, add, result)) = batch_reply {
            if !self.post_favorites.pending(&key) {
                self.explore_batch_reply(cx, &key.site, &key.remote, Some(add), result);
            }
        }
        self.area.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn change(site: &str, id: &str) -> Change {
        Change {
            key: Key {
                site: site.into(),
                remote: id.into(),
            },
            account_revision: "revision-a".into(),
            origin: Origin::User,
            name: site.into(),
            confirmed: false,
            desired: true,
            vote: true,
            timer: None,
            sending: false,
            retries: 0,
        }
    }
    #[test]
    fn cancelled_tap_sends_nothing_and_a_reversal_waits_for_the_first_response() {
        let mut state = State::default();
        let mut item = change("a", "1");
        item.desired = false;
        state.changes.push(item);
        assert!(state.dispatch().is_empty());
        assert!(state.changes.is_empty());
        state.changes.push(change("a", "1"));
        let first = state.dispatch().pop().unwrap();
        assert!(first.add && first.vote);
        state.changes[0].desired = false;
        assert!(state.dispatch().is_empty());
        state.changes[0].confirmed = true;
        state.changes[0].sending = false;
        let second = state.dispatch().pop().unwrap();
        assert!(!second.add && !second.vote);
        assert_eq!(second.account_revision, first.account_revision);
    }
    #[test]
    fn same_post_number_on_another_site_does_not_wait_behind_a_retry() {
        let mut state = State::default();
        let mut blocked = change("a", "7");
        blocked.timer = Some(Timer::default());
        state.changes = vec![blocked, change("a", "8"), change("b", "7")];
        let writes = state.dispatch();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].key.site, "b");
        state.changes[0].desired = false;
        let writes = state.dispatch();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].key.remote, "8");
    }
}

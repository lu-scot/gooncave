use super::*;
use favorite::Key;

pub(in crate::app) struct Write {
    key: Key,
    score: i8,
    revision: Option<String>,
}
pub(in crate::app) struct ResultMessage {
    key: Key,
    result: Result<(), gooncave_core::Error>,
}
impl Write {
    pub(in crate::app) async fn run(self, db: &gooncave_core::db::Database) -> ResultMessage {
        let result = match self.revision.as_deref() {
            Some(revision) => {
                gooncave_core::vote_explore_post_at(
                    db,
                    &self.key.site,
                    &self.key.remote,
                    self.score,
                    revision,
                )
                .await
            }
            None => {
                gooncave_core::vote_explore_post(db, &self.key.site, &self.key.remote, self.score)
                    .await
            }
        };
        ResultMessage {
            key: self.key,
            result,
        }
    }
}

#[derive(Default)]
pub(in crate::app) struct State(Vec<Change>);
struct Change {
    key: Key,
    name: String,
    confirmed: Option<i8>,
    desired: Option<i8>,
    manual: bool,
    sending: bool,
    revision: Option<String>,
}
impl Change {
    fn choose(&mut self, score: i8) {
        self.desired = (self.desired != Some(score)).then_some(score);
        self.manual = true;
    }
    fn settle(&mut self) -> Option<Write> {
        if self.sending || !self.manual || self.desired == self.confirmed {
            return None;
        }
        self.sending = true;
        Some(Write {
            key: self.key.clone(),
            score: self.desired.unwrap_or_default(),
            revision: self.revision.clone(),
        })
    }
}
pub(super) fn apply(post: &mut Post, vote: Option<i8>) {
    if let Some(score) = &mut post.score {
        *score += f64::from(vote.unwrap_or_default() - post.voted.unwrap_or_default());
    }
    post.voted = vote;
}
impl State {
    pub(super) fn busy(&self, p: &Post) -> bool {
        self.0.iter().any(|c| c.key.matches(p) && c.sending)
    }
    pub(super) fn reflect(&self, p: &mut Post) {
        if let Some(c) = self.0.iter().find(|c| c.key.matches(p)) {
            apply(p, c.desired);
        }
    }
    pub(super) fn automatic(&mut self, key: Key, post: &Post) {
        self.0.push(Change {
            key,
            name: post.site_name.clone(),
            confirmed: post.voted,
            desired: Some(1),
            manual: false,
            sending: false,
            revision: None,
        });
    }
    pub(super) fn auto_reply(&mut self, key: &Key, success: bool) -> bool {
        let Some(c) = self.0.iter_mut().find(|c| &c.key == key) else {
            return false;
        };
        if success {
            c.confirmed = Some(1);
        }
        if !c.manual {
            c.desired = c.confirmed;
        }
        !c.manual
    }
}
impl Gallery {
    pub(super) fn can_vote_on(&self, p: &Post) -> bool {
        !self.post_votes.busy(p)
            && self
                .explore
                .sites
                .iter()
                .any(|s| s.id == p.site_id && s.enabled && s.can_vote)
    }
    pub(super) fn vote_post(&mut self, cx: &mut Cx, index: usize, score: i8) {
        let Some(p) = self.explore.posts.get(index) else {
            return;
        };
        let p = p.clone();
        self.vote_batch_post(cx, &p, score, None);
    }

    pub(super) fn vote_batch_post(
        &mut self,
        cx: &mut Cx,
        p: &Post,
        score: i8,
        site: Option<&Site>,
    ) {
        if site.map_or_else(
            || !self.can_vote_on(p),
            |site| !site.enabled || !site.can_vote || self.post_votes.busy(p),
        ) {
            return;
        }
        let key = Key::from(p);
        if !self.post_votes.0.iter().any(|c| c.key == key) {
            self.post_votes.0.push(Change {
                key: key.clone(),
                name: p.site_name.clone(),
                confirmed: p.voted,
                desired: p.voted,
                manual: true,
                sending: false,
                revision: site.map(|site| site.account_revision.clone()),
            });
        }
        if let Some(c) = self.post_votes.0.iter_mut().find(|c| c.key == key) {
            if let Some(site) = site {
                c.revision = Some(site.account_revision.clone());
            }
            c.choose(score);
        }
        self.reconcile_vote(cx, &key);
    }
    pub(super) fn reconcile_vote(&mut self, cx: &mut Cx, key: &Key) {
        let Some(i) = self.post_votes.0.iter().position(|c| &c.key == key) else {
            return;
        };
        let c = &mut self.post_votes.0[i];
        let pending = self.post_favorites.pending(key);
        let write = if pending { None } else { c.settle() };
        let value = if pending || c.sending {
            c.desired
        } else {
            c.confirmed
        };
        if !pending && !c.sending {
            self.post_votes.0.swap_remove(i);
        }
        for (index, p) in self
            .explore
            .posts
            .iter_mut()
            .enumerate()
            .filter(|(_, p)| key.matches(p))
        {
            apply(p, value);
            if let Some(d) = self.explore.detail.as_mut().filter(|d| d.index == index) {
                d.refresh_info(p);
            }
        }
        if let Some(write) = write {
            self.request(cx, Request::PostVote(write));
        }
        self.area.redraw(cx);
    }
    pub(in crate::app) fn post_vote_reply(&mut self, cx: &mut Cx, msg: ResultMessage) {
        let batch_key = msg.key.clone();
        let batch_result = msg.result.as_ref().map(|_| ()).map_err(ToString::to_string);
        let batched = self.is_explore_batch_target(&batch_key.site, &batch_key.remote, None);
        let Some(c) = self.post_votes.0.iter_mut().find(|c| c.key == msg.key) else {
            return;
        };
        c.sending = false;
        if let Err(error) = msg.result {
            c.desired = c.confirmed;
            if !batched {
                self.notices.push_back(imports::Notice::Error(format!(
                    "Could not save your vote on {}: {error}",
                    c.name
                )));
            }
        } else {
            c.confirmed = c.desired;
            if self.explore.open {
                self.explore
                    .session_votes
                    .insert(msg.key.clone(), c.confirmed);
            }
        }
        self.reconcile_vote(cx, &msg.key);
        self.explore_batch_reply(cx, &batch_key.site, &batch_key.remote, None, batch_result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pending() -> State {
        State(vec![Change {
            key: Key {
                site: "s".into(),
                remote: "1".into(),
            },
            name: "test".into(),
            confirmed: None,
            desired: Some(1),
            manual: false,
            sending: false,
            revision: None,
        }])
    }
    #[test]
    fn undo_during_favorite_only_removes_a_successful_upvote() {
        for success in [true, false] {
            let mut s = pending();
            let key = s.0[0].key.clone();
            s.0[0].choose(1);
            assert!(!s.auto_reply(&key, success));
            assert_eq!(s.0[0].settle().map(|w| w.score), success.then_some(0));
        }
    }
    #[test]
    fn last_choice_supersedes_failed_upvote_once() {
        let mut s = pending();
        let key = s.0[0].key.clone();
        s.0[0].choose(1);
        s.0[0].choose(-1);
        assert!(!s.auto_reply(&key, false));
        assert_eq!(s.0[0].settle().unwrap().score, -1);
        assert!(s.0[0].settle().is_none());
    }
    #[test]
    fn cancelled_favorite_never_casts_a_vote() {
        assert!(pending().0[0].settle().is_none());
    }
}

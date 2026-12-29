use super::*;
use crate::app::bulk::{ExploreAction, ExploreBatch, ExploreTarget};
use crate::app::chrome::{
    bar::{Bar, Choice},
    prompt::PromptAction,
};
use crate::app::selection::{Selection, PRESS_SLOP};

#[derive(Default)]
pub(in crate::app) struct HistorySelection {
    pub(in crate::app) selection: Selection,
    removed: HashSet<String>,
    confirming: bool,
    unfavorite: bool,
    writing: bool,
}

fn entry_key(post: &Post) -> String {
    format!("{}:{}", post.site_id, post.remote_id)
}

fn removal_message(count: usize) -> String {
    let noun = if count == 1 { "post" } else { "posts" };
    format!("Remove {count} {noun} from History? They count as unread again.")
}

impl HistorySelection {
    pub(in crate::app) fn active(&self) -> bool {
        !self.selection.ids.is_empty()
    }

    pub(in crate::app) fn confirming(&self) -> bool {
        self.confirming
    }

    pub(super) fn has_removed(&self) -> bool {
        !self.removed.is_empty()
    }

    fn accepts(&self, key: &str) -> bool {
        !self.removed.contains(key)
    }

    pub(super) fn visible(&self, post: &Post) -> bool {
        !self.has_removed() || self.visible_key(post).is_some()
    }

    fn visible_key(&self, post: &Post) -> Option<String> {
        let key = entry_key(post);
        self.accepts(&key).then_some(key)
    }

    fn applied(&mut self, keys: Vec<String>) {
        for key in keys {
            self.selection.ids.remove(&key);
            self.selection.flows.remove(&key);
            self.removed.insert(key);
        }
    }

    pub(super) fn reset(&mut self, cx: &mut Cx) {
        self.selection.cancel(cx);
        *self = Self::default();
    }
}

impl State {
    fn selected_posts(&self) -> Vec<usize> {
        let mut seen = HashSet::new();
        self.posts
            .iter()
            .enumerate()
            .filter_map(|(index, post)| {
                let key = entry_key(post);
                (self.selection.selection.ids.contains(&key) && seen.insert(key)).then_some(index)
            })
            .collect()
    }

    pub(super) fn selectable_history(&self) -> impl Iterator<Item = (usize, String)> + '_ {
        self.posts
            .iter()
            .enumerate()
            .filter_map(|(i, post)| self.selection.visible_key(post).map(|key| (i, key)))
    }

    pub(in crate::app) fn history_count(&self) -> usize {
        if self.selection.has_removed() {
            self.selectable_history().count()
        } else {
            self.posts.len()
        }
    }
}

impl Gallery {
    fn start_selected_batch(&mut self, cx: &mut Cx, action: ExploreAction) {
        if self.bulk.running {
            return;
        }
        let targets = self
            .explore
            .selected_posts()
            .into_iter()
            .filter_map(|index| {
                let post = &self.explore.posts[index];
                let eligible = match action {
                    ExploreAction::Favorite(add) => {
                        post.favorited != add && self.explore.can_favorite(post)
                    }
                    ExploreAction::Vote(score) => {
                        post.voted != Some(score) && self.can_vote_on(post)
                    }
                };
                let site = self
                    .explore
                    .sites
                    .iter()
                    .find(|site| site.id == post.site_id)?;
                eligible.then(|| ExploreTarget {
                    post: post.clone(),
                    site: site.clone(),
                })
            })
            .collect();
        let batch = ExploreBatch::new(action, targets, Some(self.explore.generation));
        self.begin_explore_batch(cx, batch);
    }

    fn begin_explore_batch(&mut self, cx: &mut Cx, batch: ExploreBatch) {
        self.bulk.running = true;
        if self.explore.open && Some(self.explore.generation) == batch.generation {
            self.explore.selection.writing = true;
        }
        self.bulk.explore = Some(batch);
        self.advance_explore_batch(cx);
    }

    pub(in crate::app) fn retry_explore_batch(&mut self, cx: &mut Cx, batch: ExploreBatch) {
        let batch = ExploreBatch::new(batch.action, batch.failed, None);
        self.begin_explore_batch(cx, batch);
    }

    fn advance_explore_batch(&mut self, cx: &mut Cx) {
        let Some(mut batch) = self.bulk.explore.take() else {
            return;
        };
        while let Some(target) = batch.pending.pop_front() {
            let snapshot = &target.post;
            if self.explore.sites.iter().any(|site| {
                site.id == snapshot.site_id && site.account_revision != target.site.account_revision
            }) {
                batch.fail(
                    target,
                    "The site account changed. Select the posts again.".into(),
                );
                continue;
            }
            let index = self.explore.posts.iter().position(|post| {
                post.site_id == snapshot.site_id && post.remote_id == snapshot.remote_id
            });
            let post = index.map_or_else(
                || snapshot.clone(),
                |index| self.explore.posts[index].clone(),
            );
            let ready = match batch.action {
                ExploreAction::Favorite(add) => {
                    if post.favorited == add {
                        continue;
                    }
                    target.site.enabled
                        && target.site.can_favorite
                        && !self.post_favorites.pending(&favorite::Key::from(&post))
                }
                ExploreAction::Vote(score) => {
                    if post.voted == Some(score) {
                        continue;
                    }
                    target.site.enabled && target.site.can_vote
                }
            };
            if !ready {
                batch.fail(
                    target,
                    "The site action is unavailable or still pending".into(),
                );
                continue;
            }
            let site = target.site.clone();
            batch.active = Some(target);
            let action = batch.action;
            self.bulk.explore = Some(batch);
            match action {
                ExploreAction::Favorite(_) => match index {
                    Some(index) => self.toggle_post_favorite(cx, index),
                    None => self.favorite_batch_post(cx, &post, &site),
                },
                ExploreAction::Vote(score) => self.vote_batch_post(cx, &post, score, Some(&site)),
            }
            return;
        }
        self.bulk.running = false;
        if Some(self.explore.generation) == batch.generation {
            self.explore.selection.writing = false;
            self.explore.selection.selection.clear(cx);
        }
        let verb = batch.verb();
        let message = if let Some(reason) = batch.first_error.as_ref() {
            format!(
                "{verb} {} of {}. {} failed: {reason}",
                batch.total - batch.failed.len(),
                batch.total,
                batch.failed.len()
            )
        } else {
            format!(
                "{verb} {} {}",
                batch.total,
                if batch.total == 1 { "post" } else { "posts" }
            )
        };
        self.notices.push_back(if batch.failed.is_empty() {
            imports::Notice::Success(message)
        } else {
            imports::Notice::ExploreRetry(message, batch)
        });
        self.area.redraw(cx);
    }

    pub(super) fn is_explore_batch_target(
        &self,
        site: &str,
        remote: &str,
        favorite: Option<bool>,
    ) -> bool {
        let Some(batch) = self.bulk.explore.as_ref() else {
            return false;
        };
        let matches_action = match (batch.action, favorite) {
            (ExploreAction::Favorite(add), Some(actual)) => add == actual,
            (ExploreAction::Vote(_), None) => true,
            _ => false,
        };
        matches_action
            && batch.active.as_ref().is_some_and(|target| {
                target.post.site_id == site && target.post.remote_id == remote
            })
    }

    pub(in crate::app) fn explore_batch_reply(
        &mut self,
        cx: &mut Cx,
        site: &str,
        remote: &str,
        favorite: Option<bool>,
        result: Result<(), String>,
    ) {
        if !self.is_explore_batch_target(site, remote, favorite) {
            return;
        }
        let batch = self.bulk.explore.as_mut().unwrap();
        let key = batch.active.take().unwrap();
        if let Err(error) = result {
            batch.fail(key, error);
        }
        self.advance_explore_batch(cx);
    }

    fn explore_selection_choices(&self) -> Vec<Choice> {
        let mut choices = Vec::new();
        if self.explore.history() {
            choices.push(Choice::HistoryRemove);
        } else {
            let posts: Vec<_> = self
                .explore
                .selected_posts()
                .into_iter()
                .map(|index| &self.explore.posts[index])
                .collect();
            if posts
                .iter()
                .any(|post| !post.favorited && self.explore.can_favorite(post))
            {
                choices.push(Choice::Favorite);
            }
            if posts
                .iter()
                .any(|post| post.favorited && self.explore.can_favorite(post))
            {
                choices.push(Choice::Unfavorite);
            }
            for (choice, score) in [(Choice::VoteUp, 1), (Choice::VoteDown, -1)] {
                if posts
                    .iter()
                    .any(|post| post.voted != Some(score) && self.can_vote_on(post))
                {
                    choices.push(choice);
                }
            }
        }
        choices.extend([Choice::All, Choice::Cancel]);
        choices
    }

    pub(in crate::app) fn history_selection_event(&mut self, cx: &mut Cx, event: &Event) {
        if !self.explore.open || self.explore.detail.is_some() {
            return;
        }
        let state = &mut self.explore.selection.selection;
        if matches!(
            event,
            Event::Pause | Event::FingerCancel(_) | Event::Scroll(_)
        ) {
            state.cancel(cx);
        }
        if state.hold(event) {
            cx.set_key_focus(self.area);
            self.area.redraw(cx);
        }
        if state.frame.is_event(event).is_some() {
            self.area.redraw(cx);
        }
    }

    pub(super) fn history_selection_input(&mut self, cx: &mut Cx, event: &Event) -> bool {
        if self.explore.selection.writing {
            return true;
        }
        if self.explore.selection.confirming {
            let cancel = dismiss_requested(event)
                || matches!(event, Event::Actions(a) if PromptAction::Cancel.clicked(a));
            if cancel || matches!(event, Event::Actions(a) if PromptAction::Apply.clicked(a)) {
                let state = &mut self.explore.selection;
                state.confirming = false;
                self.dialog = None;
                if !cancel {
                    if state.unfavorite {
                        self.start_selected_batch(cx, ExploreAction::Favorite(false));
                        self.area.redraw(cx);
                        return true;
                    }
                    let mut keys: Vec<_> = state.selection.ids.iter().cloned().collect();
                    keys.sort_unstable();
                    state.writing = true;
                    self.flush_reads(cx);
                    self.request(cx, Request::RemoveHistory(self.explore.generation, keys));
                }
                self.area.redraw(cx);
            } else {
                self.confirm_input(cx, event);
            }
            return true;
        }
        if !self.explore.selection.active() || self.chrome.drawer {
            return false;
        }
        let exit = dismiss_requested(event);
        let state = &mut self.explore.selection;
        if exit {
            if state.selection.bar.open {
                state.selection.bar.open = false;
            } else {
                state.selection.clear(cx);
            }
        } else if let Event::Actions(actions) = event {
            if Choice::Cancel.clicked(actions) {
                state.selection.clear(cx);
            } else if Choice::HistoryRemove.clicked(actions) {
                state.selection.cancel(cx);
                state.unfavorite = false;
                state.confirming = true;
            } else if Choice::Unfavorite.clicked(actions) {
                state.selection.cancel(cx);
                state.unfavorite = true;
                state.confirming = true;
            } else if let Some(choice) = [Choice::Favorite, Choice::VoteUp, Choice::VoteDown]
                .into_iter()
                .find(|choice| choice.clicked(actions))
            {
                let action = match choice {
                    Choice::Favorite => ExploreAction::Favorite(true),
                    Choice::VoteUp => ExploreAction::Vote(1),
                    Choice::VoteDown => ExploreAction::Vote(-1),
                    _ => unreachable!(),
                };
                self.start_selected_batch(cx, action);
            } else if Choice::All.clicked(actions) {
                let keys: HashSet<_> = self
                    .explore
                    .selectable_history()
                    .filter(|&(index, _)| {
                        self.explore.stacks.as_ref().is_none_or(|groups| {
                            groups
                                .members(index)
                                .is_some_and(|members| members[0] == index)
                        })
                    })
                    .map(|(_, key)| key)
                    .collect();
                let selection = &mut self.explore.selection.selection;
                for id in keys {
                    if !selection.ids.contains(&id) {
                        selection.toggle(id);
                    }
                }
            } else {
                return false;
            }
        } else if !matches!(event, Event::KeyDown(e) if state.selection.bar.key(cx, e)) {
            return false;
        }
        self.area.redraw(cx);
        true
    }

    pub(super) fn history_press(&mut self, cx: &mut Cx, e: &FingerDownEvent) {
        let state = &mut self.explore.selection.selection;
        state.cancel(cx);
        state.consumed = false;
        if !e.device.is_primary_hit()
            || self.explore.editing
            || self.chrome.drawer
            || self.chrome.covers_header(e.abs)
            || !self.viewport.contains(e.abs)
            || state.bar.blocks(e.abs)
            || self
                .chrome
                .notice
                .is_some_and(|(bounds, _)| bounds.contains(e.abs))
        {
            return;
        }
        if let Some(&(_, i)) = self.explore.tiles.iter().find(|(r, _)| r.contains(e.abs)) {
            state.begin(cx, entry_key(&self.explore.posts[i]));
        }
    }

    pub(super) fn history_drag(&mut self, cx: &mut Cx, e: &FingerMoveEvent) {
        if e.move_distance() > PRESS_SLOP {
            let selection = &mut self.explore.selection.selection;
            selection.cancel(cx);
            selection.consumed = true;
        }
    }

    pub(super) fn history_tap(&mut self, cx: &mut Cx, e: &FingerUpEvent) -> bool {
        let state = &mut self.explore.selection;
        state.selection.cancel(cx);
        if std::mem::take(&mut state.selection.consumed)
            || !e.device.is_primary_hit()
            || e.cancelled
        {
            return true;
        }
        if !e.is_over || (e.abs - e.abs_start).length() > PRESS_SLOP {
            return false;
        }
        if self.explore.editing || self.chrome.drawer {
            return false;
        }
        if state.active() && state.selection.bar.blocks(e.abs_start) {
            state.selection.bar.tap(cx, e.abs);
            self.area.redraw(cx);
            return true;
        }
        if self.chrome.covers_header(e.abs) || !self.viewport.contains(e.abs) {
            return false;
        }
        let modified = e.modifiers.control || e.modifiers.logo || e.modifiers.shift;
        if state.active() || modified {
            if let Some(&(_, i)) = self
                .explore
                .tiles
                .iter()
                .find(|(r, _)| r.contains(e.abs) && r.contains(e.abs_start))
            {
                state.selection.toggle(entry_key(&self.explore.posts[i]));
                cx.set_key_focus(self.area);
                self.area.redraw(cx);
                return true;
            }
        }
        false
    }

    pub(super) fn draw_history_selection(&mut self, cx: &mut Cx2d) {
        let state = &self.explore.selection.selection;
        if state.ids.is_empty() && state.flows.is_empty() {
            return;
        }
        let tiles: Vec<_> = self
            .explore
            .tiles
            .iter()
            .map(|&(r, i)| (r, entry_key(&self.explore.posts[i])))
            .collect();
        let mut state = std::mem::take(&mut self.explore.selection.selection);
        self.draw_selected_tiles(cx, &tiles, &mut state);
        self.explore.selection.selection = state;
    }

    pub(super) fn draw_history_selection_check(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        index: usize,
    ) {
        let state = &self.explore.selection.selection;
        if state.ids.is_empty() {
            return;
        }
        let key = entry_key(&self.explore.posts[index]);
        if state.ids.contains(&key) {
            self.draw_selected_check(cx, bounds, state.check_scale(&key));
        }
    }

    pub(super) fn draw_history_selection_bar(&mut self, cx: &mut Cx2d, frame: Rect) {
        let choices = self.explore_selection_choices();
        let state = &mut self.explore.selection;
        if !state.active() || self.explore.editing || self.chrome.drawer {
            state.selection.bar = Bar::default();
            return;
        }
        let mut bar = std::mem::take(&mut state.selection.bar);
        let count = state.selection.ids.len();
        let confirming = state.confirming;
        let unfavorite = state.unfavorite;
        let writing = state.writing;
        if writing {
            bar.open = false;
        }
        self.draw_action_bar(
            cx,
            frame,
            &mut bar,
            count,
            if writing { &[] } else { &choices },
        );
        self.explore.selection.selection.bar = bar;
        if confirming {
            let message = if unfavorite {
                let count = self
                    .explore
                    .selected_posts()
                    .into_iter()
                    .filter(|&index| {
                        let post = &self.explore.posts[index];
                        post.favorited && self.explore.can_favorite(post)
                    })
                    .count();
                let noun = if count == 1 { "post" } else { "posts" };
                format!("Unfavorite {count} {noun}? Their saved copies leave the library.")
            } else {
                removal_message(count)
            };
            self.draw_confirm_message(
                cx,
                frame,
                "Are you sure?",
                &message,
                crate::app::chrome::prompt::ConfirmButton::Destructive(if unfavorite {
                    "Unfavorite"
                } else {
                    "Remove"
                }),
                None,
            );
        }
    }

    pub(in crate::app) fn history_removal_unavailable(&mut self) {
        self.explore.selection.writing = false;
        self.notices.push_back(imports::Notice::Error(
            "Could not remove the posts from History. Restart GoonCave.".into(),
        ));
    }

    pub(in crate::app) fn history_removed(
        &mut self,
        cx: &mut Cx,
        generation: usize,
        keys: Vec<String>,
        error: Option<String>,
    ) {
        let count = keys.len();
        if self.explore.history() && self.explore.generation == generation {
            let state = &mut self.explore.selection;
            state.writing = false;
            state.applied(keys);
            if self.explore.stacks.is_some() {
                let mut stacks = stacks::Stacks::default();
                stacks.append(
                    &self.explore.posts,
                    self.explore.selectable_history().map(|(index, _)| index),
                );
                self.explore.stacks = Some(stacks);
            }
            self.area.redraw(cx);
        }
        if count > 0 {
            self.notices.push_back(imports::Notice::Success(format!(
                "Removed {count} from History"
            )));
        }
        if let Some(error) = error {
            self.notices.push_back(imports::Notice::Error(format!(
                "Could not remove the posts from History: {error}"
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(site: &str, id: &str) -> Post {
        serde_json::from_value(serde_json::json!({
            "remoteId": id, "siteId": site, "siteName": "Fixture", "engine": "e621",
            "sourceUrl": "", "read": true, "favorited": false, "favoriteDeclined": false, "tags": []
        }))
        .unwrap()
    }

    #[test]
    fn selection_actions_visit_each_selected_site_post_once() {
        let mut state = State {
            posts: vec![
                post("one", "1"),
                post("one", "1"),
                post("two", "1"),
                post("one", "2"),
            ],
            ..Default::default()
        };
        state
            .selection
            .selection
            .ids
            .extend(["one:1".into(), "two:1".into()]);
        assert_eq!(state.selected_posts(), [0, 2]);
    }

    #[test]
    fn detail_neighbors_and_grid_skip_the_same_deleted_history_entry() {
        let mut state = State {
            posts: vec![post("site", "1"), post("site", "2"), post("site", "3")],
            ..Default::default()
        };
        state.selection.applied(vec!["site:2".into()]);
        let indices: Vec<_> = state.selectable_history().map(|(i, _)| i).collect();
        assert_eq!(indices, [0, 2]);
        assert_eq!(
            super::super::detail::adjacent_remote(&state.posts, 0, 1, &state.selection),
            Some(2)
        );
        assert_eq!(
            super::super::detail::adjacent_remote(&state.posts, 2, -1, &state.selection),
            Some(0)
        );
    }

    #[test]
    fn history_removal_hides_only_committed_entries_and_leaves_failed_selected() {
        let mut state = HistorySelection::default();
        for key in ["site:4", "library:4", "later:9"] {
            state.selection.ids.insert(key.into());
        }
        state.applied(vec!["site:4".into(), "later:9".into()]);
        assert_eq!(state.selection.ids, HashSet::from(["library:4".into()]));
        assert!(!state.accepts("site:4"));
        assert!(!state.accepts("later:9"));
        assert!(state.accepts("library:4"));
        state.applied(vec!["library:4".into()]);
        assert!(!state.active());
        assert!(!state.accepts("library:4"));
    }
}

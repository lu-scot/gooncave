use super::{favorite::Key, stacks::Stacks, *};

const MATCH_BATCH_SIZE: usize = 100;

#[derive(Default)]
pub(super) struct Matches {
    pub(super) enabled: bool,
    pub(super) groups: Stacks,
    attempted: HashSet<Key>,
    checked: HashSet<Key>,
    known: HashSet<Key>,
    checking: bool,
    revision: usize,
}

impl Matches {
    pub(super) fn remember(&mut self, key: Key) {
        self.attempted.insert(key);
    }

    pub(super) fn recheck(&mut self) {
        self.checked.clear();
        self.checking = false;
        self.revision = self.revision.wrapping_add(1);
    }
}

impl State {
    fn favorite_groups(&self) -> &Stacks {
        self.stacks
            .as_ref()
            .unwrap_or(&self.favorite_matches.groups)
    }

    fn eligible_copy(&self, index: usize) -> bool {
        let post = &self.posts[index];
        self.favorite_groups().members(index).is_some()
            && self.selection.visible(post)
            && !post.favorited
            && !post.favorite_declined
            && self.can_favorite(post)
    }

    pub(super) fn favorited_copies(&self, index: usize) -> Vec<usize> {
        if !self.favorite_matches.enabled {
            return Vec::new();
        }
        let Some(members) = self.favorite_groups().members(index) else {
            return Vec::new();
        };
        members
            .iter()
            .copied()
            .filter(|&copy| {
                let post = &self.posts[copy];
                copy != index
                    && self.selection.visible(post)
                    && post.favorited
                    && self.can_favorite(post)
            })
            .collect()
    }

    fn automatic_target(&self) -> Option<usize> {
        if !self.favorite_matches.enabled {
            return None;
        }
        let wanted = |index| {
            self.eligible_copy(index)
                && !self
                    .favorite_matches
                    .attempted
                    .contains(&Key::from(&self.posts[index]))
        };
        if let Some(index) = self.posts.iter().enumerate().find_map(|(index, post)| {
            (wanted(index) && self.favorite_matches.known.contains(&Key::from(post)))
                .then_some(index)
        }) {
            return Some(index);
        }
        let groups = self.favorite_groups();
        groups.heads().find_map(|head| {
            let members = groups.members(head)?;
            members
                .iter()
                .any(|&index| {
                    self.posts[index].favorited && self.selection.visible(&self.posts[index])
                })
                .then(|| members.iter().copied().find(|&index| wanted(index)))
                .flatten()
        })
    }

    fn next_gallery_match(&mut self) -> Option<Vec<Post>> {
        if !self.favorite_matches.enabled || self.favorite_matches.checking {
            return None;
        }
        let posts: Vec<_> = self
            .posts
            .iter()
            .enumerate()
            .filter(|&(index, post)| {
                if !post.has_matching_preview() || !self.eligible_copy(index) {
                    return false;
                }
                let key = Key::from(post);
                !self.favorite_matches.known.contains(&key)
                    && !self.favorite_matches.checked.contains(&key)
            })
            .take(MATCH_BATCH_SIZE)
            .map(|(_, post)| post.clone())
            .collect();
        if posts.is_empty() {
            return None;
        }
        self.favorite_matches
            .checked
            .extend(posts.iter().map(Key::from));
        self.favorite_matches.checking = true;
        Some(posts)
    }
}

impl Gallery {
    pub(super) fn continue_favorite_matches(&mut self, cx: &mut Cx) {
        if !self.explore.open || self.explore.collection.is_some() {
            return;
        }
        if let Some(posts) = self.explore.next_gallery_match() {
            self.request(
                cx,
                Request::ExploreGalleryFavorites(
                    self.explore.generation,
                    self.explore.favorite_matches.revision,
                    posts,
                ),
            );
        }
        if !self.post_favorites.automatic_in_progress() {
            if let Some(index) = self.explore.automatic_target() {
                self.queue_matched_favorite(cx, index);
            }
        }
    }

    pub(super) fn gallery_match_reply(
        &mut self,
        cx: &mut Cx,
        revision: usize,
        result: Result<Vec<String>, String>,
    ) {
        let matches = &mut self.explore.favorite_matches;
        if revision != matches.revision || !matches.enabled {
            return;
        }
        matches.checking = false;
        match result {
            Ok(keys) => matches.known.extend(keys.into_iter().filter_map(|key| {
                let (site, remote) = key.split_once(':')?;
                Some(Key {
                    site: site.into(),
                    remote: remote.into(),
                })
            })),
            Err(error) => {
                self.notices.push_back(imports::Notice::Error(format!(
                    "Could not check the Library for matching favorites. {error}"
                )));
            }
        }
        self.continue_favorite_matches(cx);
        self.area.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn post(id: &str, hash: &str, favorite: bool, declined: bool) -> Post {
        serde_json::from_value(json!({
            "remoteId": id, "siteId": id, "siteName": id, "engine": "e621",
            "sourceUrl": "https://fixture.invalid/posts", "md5": hash, "tags": [],
            "matchPreviewUrl": "/explore/media/file.jpg",
            "read": false, "favorited": favorite, "favoriteDeclined": declined
        }))
        .unwrap()
    }

    #[test]
    fn favorites_match_only_under_the_enabled_policy_and_respect_prior_choices() {
        let posts = vec![
            post("favorite", "same", true, false),
            post("declined", "same", false, true),
            post("unsupported", "same", false, false),
            post("copy", "same", false, false),
            post("library-match", "other", false, false),
        ];
        let sites = posts
            .iter()
            .map(|post| Site {
                id: post.site_id.clone(),
                account_revision: String::new(),
                name: post.site_name.clone(),
                engine: "e621".into(),
                base_url: String::new(),
                enabled: true,
                can_vote: false,
                supports_vote: true,
                can_favorite: post.remote_id != "unsupported",
            })
            .collect();
        let mut state = State {
            posts,
            sites,
            ..Default::default()
        };
        state
            .favorite_matches
            .groups
            .append(&state.posts, 0..state.posts.len());
        assert_eq!(state.automatic_target(), None);
        state.favorite_matches.enabled = true;
        assert_eq!(state.automatic_target(), Some(3));
        state
            .favorite_matches
            .known
            .insert(Key::from(&state.posts[4]));
        assert_eq!(state.automatic_target(), Some(4));
        state.favorite_matches.remember(Key::from(&state.posts[4]));
        state.favorite_matches.remember(Key::from(&state.posts[3]));
        assert_eq!(state.automatic_target(), None);
        state.posts[3].favorited = true;
        assert_eq!(state.favorited_copies(0), [3]);
        assert!(state.favorited_copies(4).is_empty());
    }
}

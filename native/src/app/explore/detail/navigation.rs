use super::*;
use gooncave_core::ExploreRelatedPost;

impl Detail {
    pub(in crate::app::explore) fn receive_relations(
        &mut self,
        result: Result<Vec<ExploreRelatedPost>, String>,
    ) {
        self.related.pending = false;
        match result {
            Ok(posts) => self.related.posts = posts,
            Err(_) => eprintln!("[developer] Could not load related Explore posts"),
        }
    }

    pub(in crate::app::explore) fn receive_related_thumb(
        &mut self,
        index: usize,
        result: Result<Texture, String>,
    ) {
        self.related_pending.remove(&index);
        let image = match result {
            Ok(image) => Some(image),
            Err(_) => {
                eprintln!("[developer] Could not load a related Explore preview");
                None
            }
        };
        self.related.images.insert(index, image);
    }

    pub(super) fn load_related_thumbs(&mut self, g: &mut Gallery, cx: &Cx) {
        let visible = self.related.visible_indices();
        self.related.images.retain(|i, _| visible.contains(i));
        for index in visible {
            if self.related_pending.len() >= worker::EXPLORE_THUMB_LIMIT {
                break;
            }
            if self.related.images.contains_key(&index) || self.related_pending.contains(&index) {
                continue;
            }
            let post = &self.related.posts[index].post;
            let key = favorite::Key::from(post);
            if let Some(texture) = g.explore.images.iter().find_map(|(i, image)| {
                g.explore
                    .posts
                    .get(*i)
                    .filter(|p| key.matches(p))
                    .and(image.as_ref())
            }) {
                self.related.images.insert(index, Some(texture.clone()));
            } else if let Some(url) = post.preview_url.as_ref().or(post.sample_url.as_ref()) {
                self.related_pending.insert(index);
                g.request(
                    cx,
                    Request::RelatedThumb(
                        g.explore.generation,
                        self.post_token,
                        index,
                        url.clone(),
                    ),
                );
            } else {
                self.related.images.insert(index, None);
            }
        }
    }
}

impl State {
    pub(in crate::app::explore) fn search_posts(&self) -> &[Post] {
        let extra = self.detail.as_ref().is_some_and(|detail| detail.extra_post);
        &self.posts[..self.posts.len().saturating_sub(usize::from(extra))]
    }

    // An out-of-feed post borrows the last slot only while the detail is open.
    pub(in crate::app::explore) fn remove_extra_post(&mut self) -> Option<(Post, bool)> {
        let d = self.detail.as_mut()?;
        if !std::mem::take(&mut d.extra_post) {
            return None;
        }
        let known = self.resolved_tags.remove(&d.index);
        self.posts.pop().map(|post| (post, known))
    }

    pub(in crate::app::explore) fn restore_extra_post(&mut self, (post, known): (Post, bool)) {
        let key = favorite::Key::from(&post);
        let d = self.detail.as_mut().unwrap();
        if let Some(index) = self.posts.iter().position(|p| key.matches(p)) {
            d.index = index;
            self.posts[index] = post;
        } else {
            d.index = self.posts.len();
            d.extra_post = true;
            self.posts.push(post);
        }
        if known {
            self.resolved_tags.insert(d.index);
        }
    }
}

impl Gallery {
    pub(super) fn open_related(&mut self, cx: &mut Cx, index: usize) {
        let Some(detail) = &self.explore.detail else {
            return;
        };
        let Some(entry) = detail.related.posts.get(index).filter(|p| !p.is_current) else {
            return;
        };
        let post = entry.post.clone();
        let poster = detail.related.images.get(&index).cloned().flatten();
        self.open_nearby(cx, post, poster);
    }

    pub(in crate::app::explore) fn open_nearby(
        &mut self,
        cx: &mut Cx,
        mut post: Post,
        poster: Option<Texture>,
    ) {
        let anchor = self.explore.detail.as_ref().map(|d| d.anchor);
        let key = favorite::Key::from(&post);
        self.explore.remove_extra_post();
        let index = self
            .explore
            .posts
            .iter()
            .position(|p| key.matches(p))
            .unwrap_or(self.explore.posts.len());
        let extra = index == self.explore.posts.len();
        if extra {
            self.post_favorites.reflect(&mut post, &self.explore.sites);
            if let Some(vote) = self.explore.session_votes.get(&key) {
                post.voted = *vote;
            }
            self.post_votes.reflect(&mut post);
            self.explore.posts.push(post);
        }
        self.open_explore_detail(cx, index);
        let d = self.explore.detail.as_mut().unwrap();
        d.extra_post = extra;
        d.anchor = anchor.unwrap_or((!extra).then_some(index));
        if d.poster.is_none() {
            d.poster = poster;
        }
    }
}

use super::*;
use gooncave_core::{ExplorePostTags, ExplorePostText};

pub(super) fn missing_full(post: &Post) -> bool {
    post.engine == "furaffinity" && post.file_url.is_none()
}

impl Gallery {
    pub(super) fn request_metadata(&mut self, cx: &Cx, retry: Option<Action>) {
        let state = &mut self.explore;
        let Some(detail) = &mut state.detail else {
            return;
        };
        let post = &state.posts[detail.index];
        let tags = retry != Some(Action::RetryText)
            && (missing_full(post)
                || (post.needs_detail_tags() && !state.resolved_tags.contains(&detail.index)));
        let text = retry != Some(Action::RetryFull) && post.needs_detail_text();
        if !tags && !text {
            return;
        }
        if tags {
            detail.full_error = None;
        }
        if text {
            detail.description.retrying = detail.description.failed;
        }
        let request = Request::ExploreMetadata(
            state.generation,
            detail.post_token,
            post.site_id.clone(),
            post.remote_id.clone(),
            tags,
            text,
        );
        self.request(cx, request);
    }
}

impl State {
    pub(in crate::app::explore) fn receive_tags(
        &mut self,
        token: usize,
        result: Result<ExplorePostTags, String>,
    ) -> bool {
        let Some(detail) = self.detail.as_mut().filter(|d| d.post_token == token) else {
            return false;
        };
        let post = &mut self.posts[detail.index];
        let needs_full = missing_full(post);
        let data = match result {
            Ok(data) => data,
            Err(error) => {
                if needs_full {
                    detail.full_error = Some(format!("Full-resolution image failed: {error}"));
                } else {
                    eprintln!("[developer] Could not load Explore tag categories");
                }
                return false;
            }
        };
        self.resolved_tags.insert(detail.index);
        if !data.tags.is_empty() {
            post.tags = data.tags;
            detail.tag_targets.clear();
            detail.groups = group_tags(post);
            detail.refresh_info(post);
        }
        let mut reload = false;
        if let Some(url) = data.file_url.filter(|url| !url.is_empty()) {
            reload = media_request(post).is_none_or(|(_, old)| old != url);
            post.file_url = Some(url);
            post.sample_url = None;
        } else if needs_full {
            detail.full_error = Some(
                "Full-resolution image failed: FurAffinity did not return a full-resolution file."
                    .into(),
            );
        }
        if let Some(text) = data.text.filter(|_| post.needs_detail_text()) {
            self.receive_text(token, Ok(text));
        }
        reload
    }

    pub(in crate::app::explore) fn receive_text(
        &mut self,
        token: usize,
        result: Result<ExplorePostText, String>,
    ) {
        let Some(detail) = self.detail.as_mut().filter(|d| d.post_token == token) else {
            return;
        };
        detail.description.retrying = false;
        detail.description.failed = result.is_err();
        if let Ok(data) = result {
            let post = &mut self.posts[detail.index];
            if data.title.is_some() {
                post.title = data.title;
            }
            post.description = Some(data.description.unwrap_or_default());
        }
    }
}

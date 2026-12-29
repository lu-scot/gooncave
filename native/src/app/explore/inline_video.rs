use super::{detail, Gallery, Post, Request};
use crate::app::library_video::{LibraryVideo, VideoTap};
use makepad_widgets::*;
use std::collections::HashMap;
use tempfile::TempPath;

#[derive(Default)]
pub(super) struct State {
    pub(super) player: LibraryVideo,
    paths: HashMap<u64, TempPath>,
}

fn video_url(post: &Post) -> Option<&str> {
    if post.site_id == "library"
        || post
            .preview_url
            .as_ref()
            .or(post.sample_url.as_ref())
            .is_none()
    {
        return None;
    }
    match detail::media_request(post) {
        Some((detail::MediaKind::Video, url)) => Some(url),
        _ => None,
    }
}

impl Gallery {
    pub(in crate::app) fn begin_explore_inline_video_frame(&mut self) {
        self.explore.inline_video.player.begin_frame();
    }

    pub(in crate::app) fn finish_explore_inline_video_frame(&mut self, cx: &mut Cx) {
        if self.offline {
            self.clear_explore_inline_video(cx);
        } else {
            self.explore.inline_video.player.finish_frame(cx);
        }
    }

    pub(in crate::app) fn clear_explore_inline_video(&mut self, cx: &mut Cx) {
        for (_, token) in self.explore.inline_video.player.clear(cx) {
            self.release_explore_inline_video(cx, token);
        }
    }

    fn release_explore_inline_video(&mut self, cx: &mut Cx, token: u64) {
        if self.explore.inline_video.paths.remove(&token).is_none() {
            self.request(
                cx,
                Request::CancelExploreTileVideo(self.explore.generation, token),
            );
        }
    }

    pub(super) fn retain_explore_inline_video(&mut self, cx: &mut Cx, nearby: &[String]) {
        for (_, token) in self
            .explore
            .inline_video
            .player
            .retain(cx, nearby.iter().map(String::as_str))
        {
            self.release_explore_inline_video(cx, token);
        }
    }

    pub(in crate::app) fn explore_inline_video_event(&mut self, cx: &mut Cx, event: &Event) {
        if self.explore.inline_video.player.handle_event(cx, event) {
            self.area.redraw(cx);
        }
        let failures = self.explore.inline_video.player.take_failures();
        if !failures.is_empty() {
            for (_, token) in failures {
                self.release_explore_inline_video(cx, token);
            }
            self.explore_inline_video_error(cx);
        }
    }

    pub(super) fn draw_explore_inline_video(
        &mut self,
        cx: &mut Cx2d,
        tile: Rect,
        viewport: Rect,
        index: usize,
    ) {
        if self.offline
            || !self.explore_grid_active()
            || video_url(&self.explore.posts[index]).is_none()
        {
            return;
        }
        let id = index.to_string();
        let trailing_width = self.explore_card_action_width(cx, index);
        if self.explore.inline_video.player.has_entry(&id) {
            self.surface.color = Vec4f::from_u32(self.palette().page);
            self.surface.draw_abs(cx, tile);
        }
        if let Some(controls) =
            self.explore
                .inline_video
                .player
                .draw(cx, tile, viewport, &id, trailing_width)
        {
            self.draw_grid_video_controls(cx, controls);
        }
    }

    pub(super) fn explore_inline_video_tap(
        &mut self,
        cx: &mut Cx,
        start: DVec2,
        end: DVec2,
    ) -> bool {
        if self.offline {
            return false;
        }
        match self.explore.inline_video.player.tap(cx, start, end) {
            VideoTap::Miss => false,
            VideoTap::Handled => {
                self.area.redraw(cx);
                true
            }
            VideoTap::Resolve { id, token } => {
                if let Some(url) = id
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| self.explore.posts.get(index))
                    .and_then(video_url)
                {
                    self.request(
                        cx,
                        Request::ExploreTileVideo(self.explore.generation, token, url.to_owned()),
                    );
                }
                self.area.redraw(cx);
                true
            }
        }
    }

    pub(super) fn explore_tile_video_reply(
        &mut self,
        cx: &mut Cx,
        token: u64,
        result: Result<TempPath, String>,
    ) {
        let Some(id) = self
            .explore
            .inline_video
            .player
            .id_for_token(token)
            .map(str::to_owned)
        else {
            return;
        };
        let path = result
            .as_ref()
            .map(|path| path.to_path_buf())
            .map_err(String::clone);
        self.explore.inline_video.player.reply(cx, &id, token, path);
        match result {
            Ok(path) => {
                self.explore.inline_video.paths.insert(token, path);
                self.area.redraw(cx);
            }
            Err(error) => {
                eprintln!("[developer] Could not load Explore tile video: {error}");
                self.explore_inline_video_error(cx);
            }
        }
    }

    fn explore_inline_video_error(&mut self, cx: &mut Cx) {
        self.notices.push_back(crate::app::imports::Notice::Error(
            "Could not play this video. Try Play again.".into(),
        ));
        self.area.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_inline_playback_for_remote_video_with_a_poster() {
        let mut post: Post = serde_json::from_value(serde_json::json!({
            "remoteId":"12", "siteId":"example", "siteName":"Art", "engine":"danbooru",
            "sourceUrl":"https://example.invalid/posts/12", "previewUrl":"/explore/media/thumb.jpg",
            "fileUrl":"/explore/media/movie.WebM?key=x",
            "read":false, "favorited":false, "favoriteDeclined":false, "tags":[]
        }))
        .unwrap();
        assert_eq!(video_url(&post), post.file_url.as_deref());
        post.site_id = "library".into();
        assert_eq!(video_url(&post), None);
        post.site_id = "example".into();
        post.preview_url = None;
        assert_eq!(video_url(&post), None);
        post.sample_url = Some("/explore/media/sample.jpg".into());
        post.file_url = Some("/explore/media/image.jpg".into());
        assert_eq!(video_url(&post), None);
    }
}

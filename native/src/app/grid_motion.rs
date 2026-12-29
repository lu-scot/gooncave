use super::{
    animation::Frame,
    library_video::{grid_owns_input, grid_player},
    play,
    worker::{GridMotionMedia, GridMotionSource},
    Gallery, Request,
};
use makepad_widgets::*;
use std::collections::{HashMap, HashSet};
use tempfile::TempPath;

const MAX_PLAYING: usize = 6;
pub(super) const MARGIN: f64 = 64.;

pub(super) fn library_source(file: &crate::library::File) -> Option<GridMotionSource> {
    thumbnail_source(
        file.thumb_path.as_deref()?,
        file.provider_gif || file.path.to_ascii_lowercase().ends_with(".gif"),
    )
}

fn thumbnail_source(path: &str, gif: bool) -> Option<GridMotionSource> {
    let name = std::path::Path::new(path).file_name()?.to_str()?;
    let lower = name.to_ascii_lowercase();
    (lower.ends_with("-motion.jpg") || (gif && lower.ends_with(".jpg")))
        .then(|| GridMotionSource::Library(name.to_owned()))
}

pub(super) fn explore_source(
    post: &crate::explore::Post,
    online: bool,
) -> Option<GridMotionSource> {
    if post.site_id == super::explore::local_history::LIBRARY_SITE {
        return thumbnail_source(
            post.preview_url.as_deref()?.strip_prefix("/thumbnails/")?,
            post.file_ext
                .as_deref()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gif")),
        );
    }
    if !online {
        return None;
    }
    let url = post
        .motion_thumbnail_url
        .as_ref()
        .filter(|url| url.starts_with("/explore/media/"))
        .cloned()
        .or_else(|| {
            let url = post.file_url.as_ref()?;
            let path = url.split(['?', '#']).next()?;
            let gif = path.to_ascii_lowercase().ends_with(".gif")
                || post
                    .file_ext
                    .as_deref()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"));
            (gif && url.starts_with("/explore/media/")).then(|| format!("{url}&motion=1"))
        })?;
    Some(GridMotionSource::Explore(url))
}

#[derive(Default)]
struct Slots {
    nearby: Vec<GridMotionSource>,
    active: HashSet<GridMotionSource>,
    failed: HashSet<GridMotionSource>,
}

impl Slots {
    fn observe(&mut self, source: GridMotionSource) {
        if !self.nearby.contains(&source) {
            self.nearby.push(source);
        }
    }

    fn reconcile(&mut self, enabled: bool) -> (Vec<GridMotionSource>, Vec<GridMotionSource>) {
        if !enabled {
            self.nearby.clear();
        }
        let nearby: HashSet<_> = self.nearby.iter().cloned().collect();
        self.failed.retain(|source| nearby.contains(source));
        let removed = self
            .active
            .iter()
            .filter(|s| !nearby.contains(*s))
            .cloned()
            .collect();
        self.active.retain(|source| nearby.contains(source));
        let mut added = Vec::new();
        for source in self.nearby.drain(..) {
            if self.active.len() == MAX_PLAYING {
                break;
            }
            if !self.failed.contains(&source) && self.active.insert(source.clone()) {
                added.push(source);
            }
        }
        (removed, added)
    }

    fn fail(&mut self, source: GridMotionSource) {
        self.active.remove(&source);
        self.failed.insert(source);
    }
}

#[derive(Default)]
pub(super) struct Motion {
    slots: Slots,
    entries: HashMap<GridMotionSource, Entry>,
    next_token: u64,
    paused: bool,
}

struct Entry {
    token: u64,
    media: Media,
}

enum Media {
    Loading,
    Gif {
        texture: Texture,
        next: std::sync::mpsc::Sender<()>,
        timer: Option<Timer>,
    },
    Video {
        player: WidgetRef,
        ready: bool,
        _temporary: Option<TempPath>,
    },
}

fn stop(cx: &mut Cx, entry: Entry) {
    match entry.media {
        Media::Gif {
            timer: Some(timer), ..
        } => cx.stop_timer(timer),
        Media::Video { player, .. } => player.as_video_player().stop(cx),
        _ => {}
    }
}

impl Motion {
    pub(super) fn observe(&mut self, source: GridMotionSource) {
        self.slots.observe(source);
    }

    fn take(&mut self, source: &GridMotionSource, cx: &mut Cx) -> Option<u64> {
        let entry = self.entries.remove(source)?;
        let token = entry.token;
        stop(cx, entry);
        Some(token)
    }

    fn source_for(&self, token: u64) -> Option<GridMotionSource> {
        self.entries
            .iter()
            .find_map(|(source, entry)| (entry.token == token).then(|| source.clone()))
    }

    fn fail(&mut self, cx: &mut Cx, source: GridMotionSource) {
        self.take(&source, cx);
        self.slots.fail(source);
    }

    pub(super) fn draw(
        &self,
        cx: &mut Cx2d,
        source: &GridMotionSource,
        tile: Rect,
        picture: &mut makepad_widgets::image::DrawImage,
    ) {
        let Some(entry) = self.entries.get(source) else {
            return;
        };
        match &entry.media {
            Media::Gif { texture, .. } => super::draw_thumbnail(cx, picture, texture, tile),
            Media::Video {
                player,
                ready: true,
                ..
            } => {
                cx.begin_turtle(
                    Walk {
                        abs_pos: Some(tile.pos),
                        width: Size::Fixed(tile.size.x),
                        height: Size::Fixed(tile.size.y),
                        ..Default::default()
                    },
                    Layout::default(),
                );
                let _ = player.draw_walk(
                    cx,
                    &mut Scope::empty(),
                    Walk {
                        abs_pos: Some(tile.pos),
                        width: Size::Fixed(tile.size.x),
                        height: Size::Fixed(tile.size.y),
                        ..Default::default()
                    },
                );
                cx.end_turtle();
            }
            _ => {}
        }
    }
}

impl Gallery {
    pub(super) fn finish_grid_motion(&mut self, cx: &mut Cx, enabled: bool) {
        let (removed, added) = self
            .grid_motion
            .slots
            .reconcile(enabled && !self.grid_motion.paused);
        for source in removed {
            if let Some(token) = self.grid_motion.take(&source, cx) {
                self.request(cx, Request::CancelGridMotion(token));
            }
        }
        for source in added {
            self.grid_motion.next_token = self
                .grid_motion
                .next_token
                .checked_add(1)
                .expect("Grid motion token overflow");
            let token = self.grid_motion.next_token;
            self.grid_motion.entries.insert(
                source.clone(),
                Entry {
                    token,
                    media: Media::Loading,
                },
            );
            self.request(cx, Request::GridMotion(token, source));
        }
    }

    pub(super) fn grid_motion_event(&mut self, cx: &mut Cx, event: &Event) {
        if matches!(
            event,
            Event::Pause | Event::QuitRequested(_) | Event::Shutdown
        ) {
            self.grid_motion.paused = true;
            self.finish_grid_motion(cx, false);
            return;
        }
        if matches!(event, Event::Resume) {
            self.grid_motion.paused = false;
            self.area.redraw(cx);
        }
        let mut failed = Vec::new();
        for (source, entry) in &mut self.grid_motion.entries {
            match &mut entry.media {
                Media::Gif { next, timer, .. }
                    if timer.is_some_and(|t| t.is_event(event).is_some()) =>
                {
                    *timer = None;
                    if next.send(()).is_err() {
                        failed.push(source.clone());
                    }
                }
                Media::Video { player, ready, .. } if !grid_owns_input(event) => {
                    player.handle_event(cx, event, &mut Scope::empty());
                    let video = player.as_video_player().video(cx);
                    if let Event::Actions(actions) = event {
                        if !*ready
                            && actions
                                .filter_widget_actions_cast::<VideoAction>(video.widget_uid())
                                .any(|action| matches!(action, VideoAction::TextureUpdated))
                        {
                            *ready = true;
                            video.should_dispatch_texture_updates(false);
                            self.area.redraw(cx);
                        }
                    }
                    if video.last_error().is_some() {
                        failed.push(source.clone());
                    }
                }
                _ => {}
            }
        }
        for source in failed {
            self.grid_motion.fail(cx, source);
        }
        if matches!(
            event,
            Event::VideoTextureUpdated(_) | Event::VideoPlaybackPrepared(_)
        ) {
            self.area.redraw(cx);
        }
    }

    pub(super) fn grid_motion_reply(
        &mut self,
        cx: &mut Cx,
        token: u64,
        result: Result<Option<GridMotionMedia>, String>,
    ) {
        let Some(source) = self.grid_motion.source_for(token) else {
            return;
        };
        let media = match result {
            Ok(Some(GridMotionMedia::Gif { first, next })) => {
                let timer = Some(cx.start_timeout(first.delay.as_secs_f64()));
                Media::Gif {
                    texture: first.pixels.into_new_texture(cx),
                    next,
                    timer,
                }
            }
            Ok(Some(video)) => {
                let (path, temporary) = match video {
                    GridMotionMedia::CachedVideo(path) => (path, None),
                    GridMotionMedia::TemporaryVideo(path) => (path.to_path_buf(), Some(path)),
                    GridMotionMedia::Gif { .. } => unreachable!(),
                };
                let player = grid_player(cx, true);
                let video = player.as_video_player();
                video.set_muted(cx, true);
                video.set_controls_enabled(cx, false);
                video.video(cx).should_dispatch_texture_updates(true);
                #[cfg(target_os = "linux")]
                if path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"))
                {
                    use makepad_mp4_session::{Mp4Session, Mp4SessionOptions};
                    let session = Mp4Session::open(
                        &path,
                        Mp4SessionOptions {
                            looping: true,
                            ..Default::default()
                        },
                        &cx.thread_spawner(),
                    );
                    let id = makepad_platform::register_media_playback_session(Box::new(session));
                    video.play_playback_session(cx, id);
                } else {
                    play(cx, video, &path);
                }
                #[cfg(not(target_os = "linux"))]
                play(cx, video, &path);
                Media::Video {
                    player,
                    ready: false,
                    _temporary: temporary,
                }
            }
            result => {
                if let Err(error) = result {
                    eprintln!("[developer] Cannot play thumbnail motion: {error}");
                }
                self.grid_motion.fail(cx, source);
                self.area.redraw(cx);
                return;
            }
        };
        if let Some(entry) = self.grid_motion.entries.get_mut(&source) {
            entry.media = media;
        }
        self.area.redraw(cx);
    }

    pub(super) fn grid_motion_frame(
        &mut self,
        cx: &mut Cx,
        token: u64,
        result: Result<Option<Frame>, String>,
    ) {
        let Some(source) = self.grid_motion.source_for(token) else {
            return;
        };
        let Some(entry) = self.grid_motion.entries.get_mut(&source) else {
            return;
        };
        let Media::Gif { texture, timer, .. } = &mut entry.media else {
            return;
        };
        match result {
            Ok(Some(frame)) => {
                *texture = frame.pixels.into_new_texture(cx);
                *timer = Some(cx.start_timeout(frame.delay.as_secs_f64()));
            }
            result => {
                if let Err(error) = result {
                    eprintln!("[developer] Cannot advance thumbnail motion: {error}");
                }
                self.grid_motion.fail(cx, source);
            }
        }
        self.area.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(n: usize) -> GridMotionSource {
        GridMotionSource::Library(n.to_string())
    }

    #[test]
    fn library_thumbnails_use_local_motion_even_offline() {
        let post: crate::explore::Post = serde_json::from_value(serde_json::json!({
            "remoteId": "file", "siteId": "library", "siteName": "Gallery",
            "engine": "library", "sourceUrl": "", "previewUrl": "/thumbnails/file-motion.jpg",
            "tags": [], "read": true, "favorited": false, "favoriteDeclined": false
        }))
        .unwrap();
        for online in [false, true] {
            assert_eq!(
                explore_source(&post, online),
                Some(GridMotionSource::Library("file-motion.jpg".into()))
            );
        }
        assert!(thumbnail_source("/thumbnails/still.jpg", false).is_none());
        assert_eq!(
            thumbnail_source("/thumbnails/gif.jpg", true),
            Some(GridMotionSource::Library("gif.jpg".into()))
        );
        let mut remote = post;
        remote.site_id = "remote".into();
        remote.motion_thumbnail_url = Some("/explore/media/signed".into());
        assert!(explore_source(&remote, false).is_none());
        assert_eq!(
            explore_source(&remote, true),
            Some(GridMotionSource::Explore("/explore/media/signed".into()))
        );
    }

    #[test]
    fn slots_keep_nearby_players_and_release_on_exit_or_disable() {
        let mut slots = Slots::default();
        for n in 0..8 {
            slots.observe(source(n));
        }
        assert_eq!(
            slots.reconcile(true).1,
            (0..6).map(source).collect::<Vec<_>>()
        );
        for n in 2..8 {
            slots.observe(source(n));
        }
        let (removed, added) = slots.reconcile(true);
        assert_eq!(removed.len(), 2);
        assert_eq!(added, [source(6), source(7)]);
        assert_eq!(slots.reconcile(false).0.len(), 6);
        assert!(slots.active.is_empty());
    }

    #[test]
    fn failures_are_retried_only_after_leaving_the_viewport() {
        let mut slots = Slots::default();
        slots.observe(source(0));
        slots.reconcile(true);
        slots.fail(source(0));
        slots.observe(source(0));
        assert!(slots.reconcile(true).1.is_empty());
        slots.reconcile(true);
        slots.observe(source(0));
        assert_eq!(slots.reconcile(true).1, [source(0)]);
    }
}

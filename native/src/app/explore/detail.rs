#[cfg(target_os = "android")]
pub(in crate::app) mod android;
mod comments;
mod description;
mod menu;
mod metadata;
mod navigation;
mod pills;
pub(super) mod pools;
mod related;
pub(in crate::app) mod scrollbar;

use super::*;
use crate::viewer::FullscreenPull;
use makepad_widgets::makepad_platform::OpenUrlInPlace;

pub(in crate::app) enum MarkdownTarget {
    Open { url: String, id: (usize, usize) },
    Reveal((usize, usize)),
}

pub(in crate::app) struct MarkdownFlow {
    flow: comments::Flow,
    top: f64,
}

impl MarkdownFlow {
    pub(in crate::app) fn new(
        g: &mut Gallery,
        cx: &mut Cx2d,
        pos: Vec2d,
        width: f64,
        text: &str,
        index: usize,
        shown: &HashSet<(usize, usize)>,
    ) -> Self {
        let mut flow = comments::Flow::new(pos.x, pos.y, width, f64::INFINITY);
        flow.markdown(g, cx, text, index, shown);
        flow.foreground(g.palette().foreground);
        Self { flow, top: pos.y }
    }

    pub(in crate::app) fn height(&self) -> f64 {
        self.flow.end_y() - self.top
    }

    pub(in crate::app) fn draw(
        mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        offset: Vec2d,
    ) -> Vec<(Rect, MarkdownTarget)> {
        let mut targets = Vec::new();
        self.flow.translate(offset);
        self.flow.draw(g, cx, f64::INFINITY, false, &mut targets);
        targets
            .into_iter()
            .filter_map(|(rect, target)| match target {
                comments::Target::Open { url, id } => {
                    Some((rect, MarkdownTarget::Open { url, id }))
                }
                comments::Target::Reveal(id) => Some((rect, MarkdownTarget::Reveal(id))),
                _ => None,
            })
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app) enum MediaKind {
    Image,
    Video,
}

pub(in crate::app) enum Media {
    Image(makepad_widgets::image_cache::ImageBuffer),
    Video(tempfile::TempPath),
}

#[derive(Default)]
struct Gestures {
    points: Vec<(DigitId, Vec2d)>,
    pinching: bool,
    scrolled: bool,
    thumb_offset: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Close,
    Step(isize),
    Retry,
    Pool(pools::PoolAction),
    Related(usize),
    RetryText,
    RetryFull,
    OpenPost,
    CopyLink,
    ShareLink,
    Favorite,
    Vote(i8),
}

pub(in crate::app) struct Detail {
    pub(in crate::app) index: usize,
    token: usize,
    pub(super) post_token: usize,
    anchor: Option<usize>,
    extra_post: bool,
    pub(super) pools: pools::Pools,
    pub(super) preloading: Option<usize>,
    pub(super) await_preload: bool,
    related: related::Related,
    related_pending: HashSet<usize>,
    description: description::Description,
    full_error: Option<String>,
    full_retry: Option<Rect>,
    comments: comments::Comments,
    comments_pending: bool,
    loading: bool,
    media_offline: bool,
    error: Option<String>,
    image: Option<(Texture, Vec2d)>,
    poster: Option<Texture>,
    video: Option<tempfile::TempPath>,
    aspect: Vec2d,
    pub(in crate::app) fullscreen: bool,
    zoom: Zoom,
    pull: FullscreenPull,
    scroll: f64,
    overflow: f64,
    gestures: Gestures,
    hover: Option<Vec2d>,
    /// Which arrows lead to a post, as last drawn.
    sides: nav_arrows::Sides,
    pub(in crate::app) tag_menu: Option<tag_menu::Menu>,
    tags_expanded: bool,
    tag_toggle: Option<Rect>,
    tag_targets: Vec<(Rect, usize, usize)>,
    menu_open: bool,
    menu_focus: Option<Action>,
    more_focused: bool,
    shortcut: Quick,
    menu_layout: Option<menu::Layout>,
    copy: Option<Rect>,
    link: Option<Rect>,
    retry: Option<Rect>,
    copied: bool,
    waiting_next: bool,
    groups: Vec<(String, Vec<String>)>,
    rows: Vec<(&'static str, String)>,
}

pub(in crate::app) use comments::Comments;
pub(in crate::app) use description::draw_missing_description;
pub(in crate::app) use pools::{PoolAction, Pools};
pub(in crate::app) use related::Related;

pub(in crate::app) fn comments_near_screen(marker: f64, frame: Rect) -> bool {
    const NEAR_SCREEN: f64 = 600.;
    (frame.pos.y - NEAR_SCREEN..=frame.pos.y + frame.size.y + NEAR_SCREEN).contains(&marker)
}

impl Detail {
    pub(super) fn hero_target(&self, frame: Rect) -> Option<Rect> {
        self.fitted_picture(self.media_layout(frame).media)
    }

    pub(super) fn media_failed(&self) -> bool {
        self.error.is_some() && !self.loading
    }

    pub(super) fn reconnect_thumbnails(&mut self) {
        self.related.images.retain(|_, image| image.is_some());
    }

    fn request_comments(
        &mut self,
        post: &Post,
        marker: f64,
        frame: Rect,
        generation: usize,
    ) -> Option<Request> {
        if self.comments_pending
            || self.comments.result.is_some()
            || post.comment_count == Some(0.)
            || !comments_near_screen(marker, frame)
        {
            return None;
        }
        self.comments_pending = true;
        Some(Request::ExploreComments(
            generation,
            self.post_token,
            post.site_id.clone(),
            post.remote_id.clone(),
        ))
    }
    pub(super) fn receive_comments(
        &mut self,
        token: usize,
        result: Result<Vec<gooncave_core::ExploreComment>, String>,
    ) {
        if token == self.post_token && self.comments_pending {
            self.comments_pending = false;
            self.comments.result = Some(result);
        }
    }

    pub(super) fn refresh_info(&mut self, post: &Post) {
        self.rows = info_rows(post);
    }
    fn new(
        index: usize,
        token: usize,
        post: &Post,
        poster: Option<Texture>,
        fullscreen: bool,
    ) -> Self {
        Self {
            index,
            token,
            post_token: token,
            anchor: Some(index),
            extra_post: false,
            pools: Default::default(),
            preloading: None,
            await_preload: false,
            related: Default::default(),
            related_pending: Default::default(),
            description: Default::default(),
            full_error: None,
            full_retry: None,
            comments: Default::default(),
            comments_pending: false,
            loading: false,
            media_offline: false,
            error: None,
            image: None,
            poster,
            video: None,
            aspect: dvec2(
                post.width.unwrap_or_default(),
                post.height.unwrap_or_default(),
            ),
            fullscreen,
            zoom: Zoom::default(),
            pull: FullscreenPull::default(),
            scroll: 0.,
            overflow: 0.,
            gestures: Gestures::default(),
            hover: None,
            sides: [false; 2],
            tag_menu: None,
            tags_expanded: false,
            tag_toggle: None,
            tag_targets: Vec::new(),
            menu_open: false,
            menu_focus: None,
            more_focused: false,
            shortcut: Quick::Favorite,
            menu_layout: None,
            copy: None,
            link: None,
            retry: None,
            copied: false,
            waiting_next: false,
            groups: group_tags(post),
            rows: info_rows(post),
        }
    }

    pub(in crate::app) fn token(&self) -> usize {
        self.token
    }

    pub(in crate::app) fn video(&self) -> Option<&std::path::Path> {
        self.video.as_deref()
    }

    fn media_layout(&self, frame: Rect) -> MediaLayout {
        let aspect = self.image.as_ref().map_or(self.aspect, |(_, size)| *size);
        let mut layout =
            MediaLayout::with_gutter(frame, aspect, self.fullscreen, self.gutter(frame));
        if !self.fullscreen {
            let scroll = self.scroll.min(self.overflow);
            layout.media.pos.y -= scroll;
            layout.toggle.pos.y -= scroll;
            if let Some(back) = &mut layout.back {
                back.pos.y -= scroll;
            }
        }
        layout
    }

    fn fitted_picture(&self, media: Rect) -> Option<Rect> {
        let size = self.image.as_ref().map(|(_, size)| *size).or_else(|| {
            self.poster.as_ref().map(|_| {
                if self.aspect.x > 0. && self.aspect.y > 0. {
                    self.aspect
                } else {
                    media.size
                }
            })
        })?;
        (size.x > 0. && size.y > 0.).then(|| self.zoom.fit(media, size))
    }

    fn finish_pull(
        &mut self,
        frame: Rect,
        media: Rect,
        seconds: f64,
        cancelled: bool,
    ) -> Option<bool> {
        let picture = self.fitted_picture(media);
        self.pull
            .finish(self.fullscreen, seconds, frame.size.y, picture, cancelled)
    }

    fn visible_more_bounds(&self, frame: Rect, fullscreen_actions: bool) -> Option<Rect> {
        if self.fullscreen {
            fullscreen_actions
                .then(|| viewer_actions::fullscreen_more_bounds(self.media_layout(frame).toggle))
        } else {
            Some(self.more_bounds(frame))
        }
    }

    fn shortcut_bounds(&self, frame: Rect) -> Option<Rect> {
        if self.fullscreen || self.shortcut == Quick::None {
            return None;
        }
        let more = self.more_bounds(frame);
        let size = 48.;
        let width = if self.shortcut == Quick::Vote {
            size * 2.
        } else {
            size
        };
        Some(within(
            more.pos + dvec2(-8. - width, (more.size.y - size) / 2.),
            width,
            size,
        ))
    }

    fn shortcut_tap(&self, frame: Rect, start: Vec2d, end: Vec2d) -> Option<Action> {
        let r = self.shortcut_bounds(frame)?;
        if !r.contains(start) || !r.contains(end) {
            return None;
        }
        match self.shortcut {
            Quick::Favorite => Some(Action::Favorite),
            Quick::Share => Some(Action::ShareLink),
            Quick::Vote => {
                let middle = r.pos.x + r.size.x / 2.;
                ((start.x < middle) == (end.x < middle))
                    .then_some(Action::Vote(if end.x < middle { 1 } else { -1 }))
            }
            _ => None,
        }
    }

    fn tap_menu(&mut self, start: Vec2d, end: Vec2d) -> Option<Action> {
        if let Some(menu) = self.menu_layout.as_ref().filter(|menu| menu.contains(end)) {
            let action = menu.action_at(|r| r.contains(start) && r.contains(end));
            if matches!(action, Some(Action::ShareLink | Action::Favorite)) {
                self.menu_open = false;
            }
            return action;
        }
        self.menu_open = false;
        None
    }

    fn open_menu(&mut self) {
        self.menu_open = true;
        self.menu_focus = None;
        self.menu_layout = None;
    }

    fn toggle_fullscreen(&mut self) {
        self.fullscreen = !self.fullscreen;
        self.zoom = Zoom::default();
        self.menu_open = false;
        self.more_focused = false;
    }

    fn keyboard(
        &mut self,
        e: &KeyEvent,
        fullscreen_actions: bool,
        shortcut: Option<crate::app::settings::shortcuts::ShortcutAction>,
    ) -> Option<Action> {
        if e.modifiers.control || e.modifiers.logo || e.modifiers.alt {
            return None;
        }
        if self.menu_open {
            match e.key_code {
                KeyCode::Tab => {
                    self.menu_focus = self.menu_layout.as_ref().and_then(|menu| {
                        menu.move_focus(self.menu_focus, if e.modifiers.shift { -1 } else { 1 })
                    });
                    return None;
                }
                KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space => {
                    let action = (!e.is_repeat).then_some(self.menu_focus).flatten();
                    if matches!(action, Some(Action::ShareLink | Action::Favorite)) {
                        self.menu_open = false;
                    }
                    return action;
                }
                _ => {}
            }
        }
        if self.fullscreen && fullscreen_actions && !self.menu_open {
            match e.key_code {
                KeyCode::Tab => {
                    self.more_focused = true;
                    return None;
                }
                KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
                    if self.more_focused && !e.is_repeat =>
                {
                    self.open_menu();
                    return None;
                }
                _ => {}
            }
        }
        use crate::app::settings::shortcuts::ShortcutAction;
        match shortcut {
            Some(ShortcutAction::Prev) => Some(Action::Step(-1)),
            Some(ShortcutAction::Next) => Some(Action::Step(1)),
            Some(ShortcutAction::Favorite) if !e.is_repeat => Some(Action::Favorite),
            Some(ShortcutAction::VoteUp) if !e.is_repeat => Some(Action::Vote(1)),
            Some(ShortcutAction::VoteDown) if !e.is_repeat => Some(Action::Vote(-1)),
            Some(ShortcutAction::Fullscreen) if !e.is_repeat => {
                self.toggle_fullscreen();
                None
            }
            _ => None,
        }
    }

    fn pointer(
        &mut self,
        cx: &mut Cx,
        event: &Event,
        area: Area,
        frame: Rect,
        edge: Rect,
        double_tap: crate::viewer::DoubleTap,
        fullscreen_actions: bool,
        pull_fullscreen: bool,
    ) -> Option<Action> {
        if let Event::MouseMove(e) = event {
            self.hover = Some(e.abs);
            if self.gestures.points.is_empty() {
                return None;
            }
        }
        let layout = self.media_layout(frame);
        let media = if self.fullscreen { edge } else { layout.media };
        let center = media.pos + media.size * 0.5;
        if let Event::Scroll(e) = event {
            if self.menu_open {
                e.handled_y.set(true);
                return None;
            }
            let dx = if e.modifiers.shift {
                e.scroll.y
            } else {
                e.scroll.x
            };
            if !self.fullscreen && self.related.scroll(e.abs, dx) {
                e.handled_x.set(true);
                e.handled_y.set(true);
                return None;
            }
            if media.contains(e.abs)
                && (e.modifiers.control || self.fullscreen || self.zoom.scale > 1.)
                && self.video.is_none()
            {
                self.zoom = self.zoom.wheel(e.scroll.y, e.abs - center, media.size);
            } else if !self.fullscreen {
                self.scroll = (self.scroll + e.scroll.y).clamp(0., self.overflow);
            }
            e.handled_y.set(true);
            return None;
        }
        if matches!(event, Event::FingerCancel(_) | Event::Pause) {
            self.finish_pull(frame, media, 0., true);
            self.gestures = Gestures::default();
            self.hover = None;
            return None;
        }
        match event.hits(cx, area) {
            Hit::FingerDown(e) if e.device.is_primary_hit() => {
                if e.device.is_touch() {
                    self.hover = None;
                }
                cx.set_key_focus(area);
                self.more_focused = false;
                if self.gestures.points.is_empty() {
                    self.gestures.pinching = false;
                    self.gestures.scrolled = false;
                    let eligible = pull_fullscreen
                        && e.device.is_touch()
                        && self.video.is_none()
                        && self.fitted_picture(media).is_some()
                        && self.zoom.scale == 1.
                        && (self.fullscreen || self.scroll <= 0.)
                        && !self.menu_open
                        && media.contains(e.abs)
                        && !layout.toggle.contains(e.abs)
                        && !layout.back.is_some_and(|back| back.contains(e.abs))
                        && !self
                            .visible_more_bounds(frame, fullscreen_actions)
                            .is_some_and(|r| r.contains(e.abs))
                        && !self
                            .shortcut_bounds(frame)
                            .is_some_and(|r| r.contains(e.abs));
                    self.pull.begin(eligible);
                } else {
                    self.finish_pull(frame, media, 0., true);
                    self.gestures.pinching = true;
                }
                if !self.menu_open && self.gestures.points.is_empty() && !e.device.is_touch() {
                    self.start_scrollbar(frame, e.abs);
                }
                self.gestures.points.push((e.digit_id, e.abs));
            }
            Hit::FingerMove(e) => {
                let i = self
                    .gestures
                    .points
                    .iter()
                    .position(|(id, _)| *id == e.digit_id)?;
                let position = &mut self.gestures.points[i].1;
                let old = std::mem::replace(position, e.abs);
                let delta = e.abs - old;
                let count = self.gestures.points.len();
                if let Some(offset) = self.gestures.thumb_offset {
                    self.drag_scrollbar(frame, e.abs.y - offset);
                } else if count == 2 && self.video.is_none() && !self.menu_open {
                    let other = self.gestures.points[1 - i].1;
                    let previous = old.distance(&other);
                    if previous >= 1. {
                        self.zoom = self.zoom.transform(
                            (old + other) * 0.5 - center,
                            (e.abs + other) * 0.5 - center,
                            e.abs.distance(&other) / previous,
                            media.size,
                        );
                    }
                } else if count == 1 && !self.gestures.pinching && !self.menu_open {
                    let moved = e.abs - e.abs_start;
                    if !self.fullscreen
                        && moved.x.abs() >= AXIS_THRESHOLD
                        && moved.x.abs() > moved.y.abs()
                        && self.related.contains(e.abs_start)
                    {
                        self.related.scroll(e.abs_start, -delta.x);
                        self.gestures.scrolled = true;
                    } else if self.zoom.scale > 1. && media.contains(e.abs_start) {
                        self.zoom =
                            self.zoom
                                .transform(old - center, e.abs - center, 1., media.size);
                    } else if !self.pull.follow(self.fullscreen, moved)
                        && !self.fullscreen
                        && e.device.is_touch()
                        && moved.y.abs() >= AXIS_THRESHOLD
                        && moved.y.abs() > moved.x.abs()
                    {
                        self.gestures.scrolled = true;
                        self.scroll = (self.scroll - delta.y).clamp(0., self.overflow);
                    }
                }
            }
            Hit::FingerUp(e) => {
                let i = self
                    .gestures
                    .points
                    .iter()
                    .position(|(id, _)| *id == e.digit_id)?;
                self.gestures.points.remove(i);
                if self.gestures.points.is_empty() {
                    self.gestures.thumb_offset = None;
                }
                if self.gestures.pinching || self.gestures.scrolled {
                    return None;
                }
                if let Some(toggle) =
                    self.finish_pull(frame, media, e.time - e.capture_time, e.cancelled)
                {
                    if toggle {
                        self.toggle_fullscreen();
                    }
                    return None;
                }
                if e.cancelled || !e.is_over {
                    return None;
                }
                let delta = e.abs - e.abs_start;
                let hit = |r: Rect| r.contains(e.abs) && r.contains(e.abs_start);
                if self.menu_open {
                    return (delta.length() < AXIS_THRESHOLD)
                        .then(|| self.tap_menu(e.abs_start, e.abs))
                        .flatten();
                }
                if delta.length() >= AXIS_THRESHOLD {
                    if self.zoom.scale == 1. {
                        let step = swipe(delta, e.time - e.capture_time, frame.size.x);
                        if step != 0 {
                            return Some(Action::Step(step));
                        }
                    }
                    return None;
                }
                if self
                    .visible_more_bounds(frame, fullscreen_actions)
                    .is_some_and(hit)
                {
                    self.open_menu();
                    return None;
                }
                if self.shortcut_bounds(frame).is_some_and(hit) {
                    return self.shortcut_tap(frame, e.abs_start, e.abs);
                }
                if !self.fullscreen {
                    if let Some(action) = self.pools.tap(e.abs_start, e.abs) {
                        return Some(Action::Pool(action));
                    }
                    if let Some(index) = self.related.tap(e.abs_start, e.abs) {
                        return Some(Action::Related(index));
                    }
                }
                if layout.back.is_some_and(hit) {
                    return Some(Action::Close);
                }
                if hit(layout.toggle) {
                    self.toggle_fullscreen();
                } else if self.copy.is_some_and(hit) {
                    return Some(Action::CopyLink);
                } else if self.link.is_some_and(hit) {
                    return Some(Action::OpenPost);
                } else if self.full_retry.is_some_and(hit) {
                    return Some(Action::RetryFull);
                } else if self.retry.is_some_and(hit) {
                    return Some(Action::Retry);
                } else if !self.fullscreen && self.tag_toggle.is_some_and(hit) {
                    self.tags_expanded = !self.tags_expanded;
                } else if let Some((_, group, index)) = self
                    .tag_targets
                    .iter()
                    .find(|(rect, _, _)| !self.fullscreen && hit(*rect))
                {
                    let (category, names) = &self.groups[*group];
                    self.tag_menu = Some(tag_menu::Menu::explore(
                        names[*index].clone(),
                        category == "artist",
                    ));
                } else if !self.fullscreen
                    && self.description.hit_at(e.abs_start)
                    && self.description.hit_at(e.abs)
                {
                    if self.description.tap(cx, e.abs) {
                        return Some(Action::RetryText);
                    }
                } else if !self.fullscreen
                    && self.comments.hit_at(e.abs_start)
                    && self.comments.hit_at(e.abs)
                {
                    if self.comments.tap(cx, e.abs) {
                        self.comments = Default::default();
                    }
                } else if let Some(direction) = (!e.device.is_touch() && !self.fullscreen)
                    .then(|| nav_arrows::at(media, e.abs, self.sides))
                    .flatten()
                {
                    return Some(Action::Step(direction));
                } else if media.contains(e.abs) && e.tap_count == 2 && self.video.is_none() {
                    self.zoom = self.zoom.double_tap(
                        &mut self.fullscreen,
                        double_tap,
                        e.abs - center,
                        media.size,
                    );
                }
            }
            _ => {}
        }
        None
    }
}

fn adjacent_stacked(
    posts: &[Post],
    stacks: Option<&stacks::Stacks>,
    anchor: usize,
    direction: isize,
    history: &history_selection::HistorySelection,
) -> Option<usize> {
    match stacks {
        Some(stacks) => stacks.adjacent(posts, anchor, direction),
        None => adjacent_remote(posts, anchor, direction, history),
    }
}

pub(super) fn adjacent_remote(
    posts: &[Post],
    mut index: usize,
    direction: isize,
    history: &history_selection::HistorySelection,
) -> Option<usize> {
    if direction == 0 {
        return None;
    }
    loop {
        index = index.checked_add_signed(direction)?;
        let post = posts.get(index)?;
        if post.site_id != super::local_history::LIBRARY_SITE && history.visible(post) {
            return Some(index);
        }
    }
}

pub(super) fn video_ext(ext: &str) -> bool {
    ["mp4", "webm", "m4v", "mov"]
        .iter()
        .any(|known| known.eq_ignore_ascii_case(ext))
}

pub(super) fn media_request(post: &Post) -> Option<(MediaKind, &str)> {
    if let Some(file) = post.file_url.as_deref() {
        let path = file.split(['?', '#']).next().unwrap_or(file);
        let ext = path.rsplit_once('.').map(|(_, ext)| ext);
        if post.file_ext.as_deref().is_some_and(video_ext) || ext.is_some_and(video_ext) {
            return Some((MediaKind::Video, file));
        }
        let gif = post
            .file_ext
            .as_deref()
            .or(ext)
            .is_some_and(|s| s.eq_ignore_ascii_case("gif"));
        let direct = post
            .source_url
            .split("://")
            .nth(1)
            .and_then(|s| s.split(['/', ':']).next())
            .is_some_and(|host| host.eq_ignore_ascii_case("rule34.xxx"));
        if gif || direct {
            return Some((MediaKind::Image, file));
        }
    }
    post.sample_url
        .as_deref()
        .or(post.file_url.as_deref())
        .or(post.preview_url.as_deref())
        .map(|url| (MediaKind::Image, url))
}

impl Gallery {
    fn can_step_explore_detail(&self, detail: &Detail, direction: isize) -> bool {
        if !matches!(direction, -1 | 1) {
            return false;
        }
        if let Some(grid) = &self.explore.collection {
            return !detail.pools.busy && grid.neighbor(direction).is_some();
        }
        if let Some(anchor) = &self.explore.library_anchor {
            return self.can_step_from_library_anchor(anchor, direction);
        }
        let Some(anchor) = detail.anchor else {
            return false;
        };
        adjacent_stacked(
            self.explore.search_posts(),
            self.explore.stacks.as_ref(),
            anchor,
            direction,
            &self.explore.selection,
        )
        .is_some()
            || (direction > 0 && (self.explore.next.is_some() || self.explore.loading))
    }

    pub(in crate::app) fn open_explore_detail(&mut self, cx: &mut Cx, index: usize) {
        self.prepare_explore_hero(index);
        let Some(post) = self.explore.posts.get(index) else {
            return;
        };
        if self.explore.history() && post.site_id == super::local_history::LIBRARY_SITE {
            if super::local_history::unavailable(post, self.offline) {
                self.notices
                    .push_back(imports::Notice::Error(worker::OFFLINE_ORIGINAL.to_owned()));
                self.area.redraw(cx);
                return;
            }
            if !self.local_history_file_hidden(post) {
                let id = post
                    .library_file_id
                    .clone()
                    .unwrap_or_else(|| post.remote_id.clone());
                self.open_local_history_file(cx, id);
            }
            return;
        }
        if self.explore.detail.is_none() && self.explore.collection.is_none() {
            self.remember_search(cx, self.explore.query.tags.clone());
        }
        self.record_open_post(cx, index);
        let post = &self.explore.posts[index];
        let fullscreen = self.explore.detail.as_ref().is_some_and(|d| d.fullscreen);
        let token = self.explore.detail_sequence.wrapping_add(1);
        let poster = self
            .explore
            .images
            .get(&index)
            .and_then(Option::as_ref)
            .cloned();
        self.explore.detail_sequence = token;
        self.explore.detail = Some(Detail::new(index, token, post, poster, fullscreen));
        self.explore.editing = false;
        self.explore.drag = None;
        self.request(cx, Request::CloseExploreDetail);
        self.request_explore_detail(cx);
        self.request_metadata(cx, None);
        self.preload_pool_neighbor(cx);
        let post = &self.explore.posts[index];
        if self.welcome.appearance.shows(Section::Pools) && post.needs_detail_pools() {
            let req = Request::Pool(
                self.explore.generation,
                token,
                collection::Read::Navigators(Box::new(post.clone())),
            );
            self.request(cx, req);
        }
        if self.welcome.appearance.shows(Section::Related)
            && self.explore.posts[index].needs_detail_relations()
        {
            self.explore.detail.as_mut().unwrap().related.pending = true;
            self.request(
                cx,
                Request::ExploreRelations(
                    self.explore.generation,
                    token,
                    Box::new(self.explore.posts[index].clone()),
                ),
            );
        }
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    pub(super) fn request_explore_detail(&mut self, cx: &mut Cx) {
        let Some(d) = &mut self.explore.detail else {
            return;
        };
        let post = &self.explore.posts[d.index];
        if let Some((kind, url)) = media_request(post) {
            self.explore.detail_sequence = self.explore.detail_sequence.wrapping_add(1);
            d.token = self.explore.detail_sequence;
            d.loading = true;
            d.media_offline = self.offline;
            d.error = None;
            let req =
                Request::ExploreDetailMedia(self.explore.generation, d.token, url.to_owned(), kind);
            self.request(cx, req);
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn explore_detail_media(
        &mut self,
        cx: &mut Cx,
        generation: usize,
        token: usize,
        result: Result<Media, String>,
    ) {
        if generation != self.explore.generation || !self.explore.open {
            return;
        }
        let Some(d) = self.explore.detail.as_mut().filter(|d| d.token == token) else {
            return;
        };
        d.loading = false;
        let retry = result.is_err() && d.media_offline && !self.offline;
        match result {
            Ok(Media::Image(buffer)) => {
                let size = dvec2(buffer.width as f64, buffer.height as f64);
                d.image = Some((buffer.into_new_texture(cx), size));
            }
            Ok(Media::Video(file)) => d.video = Some(file),
            Err(error) => {
                eprintln!("[developer] Could not load the Explore post media");
                d.error = Some(error);
            }
        }
        if retry {
            self.request_explore_detail(cx);
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn explore_detail_page_ready(&mut self, cx: &mut Cx) {
        let Some(d) = &mut self.explore.detail else {
            return;
        };
        if !std::mem::take(&mut d.waiting_next) {
            return;
        }
        self.step_explore(
            cx,
            1,
            !self.explore.more_manually && self.explore.stacks.is_none(),
        );
    }

    pub(in crate::app) fn explore_video_layout(&self, frame: Rect) -> Option<MediaLayout> {
        let detail = self.explore.detail.as_ref()?;
        detail.video()?;
        Some(detail.media_layout(frame))
    }

    pub(in crate::app) fn explore_video_toggle(&mut self) {
        if let Some(detail) = &mut self.explore.detail {
            detail.toggle_fullscreen();
        }
    }

    pub(in crate::app) fn explore_video_tap(
        &mut self,
        cx: &mut Cx,
        target: crate::app::video_overlay::Target,
        start: Vec2d,
        end: Vec2d,
    ) {
        use crate::app::video_overlay::Target;
        let Some(detail) = &mut self.explore.detail else {
            return;
        };
        let action = match target {
            Target::Back => Some(Action::Close),
            Target::Menu => detail.tap_menu(start, end),
            Target::More => {
                detail.open_menu();
                None
            }
            Target::Shortcut => detail.shortcut_tap(self.area.rect(cx), start, end),
            Target::Arrow(direction) => Some(Action::Step(direction)),
            Target::Toggle | Target::Center => unreachable!(),
        };
        self.apply_explore_detail_action(cx, action);
    }

    fn explore_detail_step(&mut self, cx: &mut Cx, step: isize) {
        self.step_explore(cx, step, true);
    }

    fn step_explore(&mut self, cx: &mut Cx, step: isize, load_more: bool) {
        if self.explore.collection.is_none() {
            if let Some(anchor) = self.explore.library_anchor.clone() {
                self.step_from_library_anchor(cx, &anchor, step);
                return;
            }
        }
        let Some(d) = &mut self.explore.detail else {
            return;
        };
        if self.explore.collection.is_some() {
            self.step_pool(cx, step);
            return;
        }
        let Some(anchor) = d.anchor else { return };
        let listed = self.explore.posts.len() - usize::from(d.extra_post);
        if let Some(index) = adjacent_stacked(
            &self.explore.posts[..listed],
            self.explore.stacks.as_ref(),
            anchor,
            step,
            &self.explore.selection,
        ) {
            self.explore.remove_extra_post();
            self.open_explore_detail(cx, index);
        } else if step > 0 && load_more {
            if let Some(stream) = self.explore.next.take() {
                d.waiting_next = true;
                self.explore.loading = true;
                self.request(cx, Request::ExploreSearch(self.explore.generation, stream));
            } else if self.explore.loading {
                d.waiting_next = true;
            }
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn explore_detail_input(&mut self, cx: &mut Cx, event: &Event) {
        use crate::app::settings::shortcuts::{Context, ShortcutAction};
        let shortcut = if let Event::KeyDown(e) = event {
            self.shortcut_action(e, Context::Detail)
        } else {
            None
        };
        let frame = self.area.rect(cx);
        let edge = self.edge_frame(frame);
        let Some(d) = &mut self.explore.detail else {
            return;
        };
        if d.pull.redraws(event) {
            self.area.redraw(cx);
            return;
        }
        if matches!(event, Event::Resume) && matches!(d.comments.result, Some(Err(_))) {
            d.comments = Default::default();
            self.area.redraw(cx);
        }
        let action = if event.back_pressed()
            || shortcut == Some(ShortcutAction::Close)
            || (d.menu_open && dismiss_requested(event))
        {
            if d.menu_open {
                d.menu_open = false;
                None
            } else if d.fullscreen {
                d.toggle_fullscreen();
                None
            } else {
                Some(Action::Close)
            }
        } else if let Event::KeyDown(e) = event {
            d.keyboard(e, self.settings.fullscreen_actions, shortcut)
        } else {
            d.pointer(
                cx,
                event,
                self.area,
                frame,
                edge,
                self.settings.double_tap,
                self.settings.fullscreen_actions,
                self.settings.pull_fullscreen
                    && self.explore.posts[d.index]
                        .file_ext
                        .as_deref()
                        .is_none_or(|ext| !video_ext(ext)),
            )
        };
        self.apply_explore_detail_action(cx, action);
        if matches!(
            event,
            Event::MouseMove(_)
                | Event::MouseDown(_)
                | Event::MouseUp(_)
                | Event::TouchUpdate(_)
                | Event::FingerCancel(_)
                | Event::Pause
                | Event::Scroll(_)
                | Event::KeyDown(_)
                | Event::BackPressed { .. }
        ) || action.is_some()
        {
            self.area.redraw(cx);
        }
    }
    fn apply_explore_detail_action(&mut self, cx: &mut Cx, action: Option<Action>) {
        let returns_to_library = self.explore.returns_to_library();
        let Some(d) = &mut self.explore.detail else {
            return;
        };
        match action {
            Some(Action::Pool(action)) => self.pool_action(cx, action),
            Some(Action::Related(index)) => self.open_related(cx, index),
            Some(Action::Close) if returns_to_library => self.close_explore(cx),
            Some(Action::Close) => self.close_explore_detail(cx),
            Some(Action::Step(step)) => self.explore_detail_step(cx, step),
            Some(retry @ (Action::RetryText | Action::RetryFull)) => {
                self.request_metadata(cx, Some(retry))
            }
            Some(Action::Retry) => self.request_explore_detail(cx),
            Some(Action::Favorite) => {
                let index = d.index;
                self.toggle_post_favorite(cx, index);
            }
            Some(Action::Vote(score)) => {
                let index = d.index;
                if self.can_vote_on(&self.explore.posts[index]) {
                    self.explore.detail.as_mut().unwrap().menu_open = false;
                    self.vote_post(cx, index, score);
                }
            }
            Some(action @ (Action::OpenPost | Action::CopyLink | Action::ShareLink)) => {
                let url = &self.explore.posts[d.index].source_url;
                if !valid_link(url) {
                    self.notices.push_back(imports::Notice::Error(
                        "This post link is unavailable.".into(),
                    ));
                } else if action == Action::OpenPost {
                    cx.open_url(url, OpenUrlInPlace::No);
                } else {
                    #[cfg(target_os = "ios")]
                    if action == Action::ShareLink {
                        let url = url.clone();
                        self.share_web_link(cx, url);
                        return;
                    }
                    #[cfg(target_os = "android")]
                    if action == Action::ShareLink {
                        match android::share_link(url) {
                            Ok(()) => {
                                self.area.redraw(cx);
                                return;
                            }
                            Err(_) => {
                                eprintln!(
                                    "[developer] Android share sheet unavailable, copying the post link"
                                );
                            }
                        }
                    }
                    cx.copy_to_clipboard(url);
                    d.copied = true;
                    self.notices
                        .push_back(imports::Notice::Success("Post link copied".into()));
                }
            }
            None => {}
        }
    }
}

pub(in crate::app) fn valid_link(url: &str) -> bool {
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !matches!(scheme, "http" | "https") {
        return false;
    }
    rest.split(['/', '?', '#'])
        .next()
        .is_some_and(|host| !host.is_empty() && !host.contains('@'))
}

fn group_tags(post: &Post) -> Vec<(String, Vec<String>)> {
    let mut groups = std::collections::BTreeMap::<String, Vec<String>>::new();
    let mut seen = HashSet::new();
    for tag in &post.tags {
        if seen.insert(tag.tag.as_str()) {
            groups
                .entry(tag.category.clone())
                .or_default()
                .push(tag.tag.clone());
        }
    }
    tags::ordered_groups(groups)
}

fn info_rows(post: &Post) -> Vec<(&'static str, String)> {
    let mut rows = vec![
        ("Site:", post.site_name.clone()),
        ("Post:", format!("#{}", post.remote_id)),
    ];
    fn optional_text(
        rows: &mut Vec<(&'static str, String)>,
        label: &'static str,
        value: &Option<String>,
    ) {
        if let Some(value) = value.as_ref().filter(|s| !s.is_empty()) {
            rows.push((label, value.clone()));
        }
    }
    optional_text(&mut rows, "Uploader:", &post.uploader);
    if let Some(date) = &post.created_at {
        rows.push(("Posted:", info::local_date_time(date)));
    }
    if let Some(rating) = &post.rating {
        let display = info::rating_label(rating, &post.engine);
        if !display.is_empty() {
            rows.push(("Rating:", display));
        }
    }
    for (label, value) in [("Score:", post.score), ("Favorites:", post.fav_count)] {
        if let Some(n) = value.filter(|n| n.is_finite()) {
            rows.push((label, n.to_string()));
        }
    }
    if let (Some(w), Some(h)) = (post.width, post.height) {
        if w > 0. && h > 0. {
            rows.push(("Size:", format!("{w}×{h}")));
        }
    }
    let ty = post.file_ext.as_deref().map(str::to_uppercase);
    let bytes = post.file_size.filter(|bytes| *bytes > 0.).map(|bytes| {
        let mb = bytes / 1024. / 1024.;
        if mb >= 1. {
            format!("{mb:.1} MB")
        } else {
            format!("{:.0} KB", (bytes / 1024.).round())
        }
    });
    let display = ty
        .into_iter()
        .chain(bytes)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if !display.is_empty() {
        rows.push(("Type:", display));
    }
    rows.push(("Tags:", post.tags.len().to_string()));
    rows
}

const FOLD_SLACK: f64 = 6. * 16.;
fn fold_bounds(
    left: f64,
    top: f64,
    bottom: f64,
    height: f64,
    expanded: bool,
) -> (f64, Option<Rect>) {
    if bottom <= top + height + FOLD_SLACK {
        return (bottom, None);
    }
    let cut = if expanded { bottom } else { top + height };
    (cut, Some(within(dvec2(left, cut + 4.), 94., 32.)))
}
fn fold_opacity(distance: f64) -> f32 {
    (0.35 + 0.65 * distance / (3. * 16.)).min(1.) as f32
}
fn draw_fold_toggle(
    g: &mut Gallery,
    cx: &mut Cx2d,
    toggle: Option<Rect>,
    cut: f64,
    expanded: bool,
) -> f64 {
    if let Some(bounds) = toggle {
        let text = if expanded { "Show less" } else { "Show more" };
        g.empty_label.color = Vec4f::from_u32(g.palette().primary);
        g.empty_label.draw_abs(cx, bounds.pos + dvec2(0., 8.), text);
        g.empty_label.color = Vec4f::from_u32(g.palette().foreground);
        bounds.pos.y + bounds.size.y + 16.
    } else {
        cut + 16.
    }
}
#[test]
fn short_overflow_stays_visible_and_expansion_moves_the_toggle_below_all_content() {
    assert!(fold_bounds(16., 30., 1150., 1024., false).1.is_none());
    let (cut, button) = fold_bounds(16., 30., 1200., 1024., false);
    assert_eq!(cut, 1054.);
    assert!(button.unwrap().pos.y > cut);
    let (cut, button) = fold_bounds(16., 30., 1200., 1024., true);
    assert_eq!(cut, 1200.);
    assert!(button.unwrap().pos.y > cut);
    assert!(fold_opacity(1.) < fold_opacity(48.));
}

fn within(pos: Vec2d, w: f64, h: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(w, h),
    }
}

impl Gallery {
    pub(in crate::app) fn draw_explore_detail(&mut self, cx: &mut Cx2d, frame: Rect) {
        let Some(detail) = self.explore.detail.as_ref() else {
            return;
        };
        let colors = self.palette();
        let post = &self.explore.posts[detail.index];
        let offline_image =
            self.offline && matches!(media_request(post), Some((MediaKind::Image, _)));
        let mut detail = self.explore.detail.take().unwrap();
        detail.shortcut = match self.welcome.appearance.action(Page::Post) {
            Quick::Vote
                if !self
                    .explore
                    .sites
                    .iter()
                    .any(|site| site.id == post.site_id && site.supports_vote) =>
            {
                Quick::None
            }
            choice => choice,
        };
        let layout = detail.media_layout(frame);
        let media = self.media_frame(layout);
        detail.tag_targets.clear();
        detail.copy = None;
        detail.link = None;
        detail.retry = None;
        detail.full_retry = None;
        let y_offset = detail.scroll.min(detail.overflow);
        let gutter = detail.gutter(frame);
        layout.draw_background(
            cx,
            if detail.fullscreen { media } else { frame },
            colors,
            &mut self.surface,
            &mut self.account_card_surface,
        );
        if detail.video.is_some() {
            let (bounds, _) = detail.pull.picture(cx, media, detail.fullscreen, frame.size.y);
            self.video_bounds = Some(bounds);
            self.surface.color = Vec4f::from_u32(0x000000ff);
            self.surface.draw_abs(cx, bounds);
        }
        if detail.video.is_none() {
            if let Some(texture) = detail
                .image
                .as_ref()
                .map(|(texture, _)| texture)
                .or(detail.poster.as_ref())
            {
                if let Some(fitted) = detail.fitted_picture(media) {
                    self.picture.draw_vars.set_texture(0, texture);
                    self.picture.border_radius =
                        if !detail.fullscreen && (fitted.size.x - media.size.x).abs() < 0.5 {
                            8.
                        } else {
                            0.
                        };
                    let (picture, moving) =
                        detail
                            .pull
                            .picture(cx, fitted, detail.fullscreen, frame.size.y);
                    let clip = if moving { frame } else { media };
                    cx.begin_turtle(
                        Walk {
                            abs_pos: Some(clip.pos),
                            width: Size::Fixed(clip.size.x.max(0.)),
                            height: Size::Fixed(clip.size.y.max(0.)),
                            ..Default::default()
                        },
                        Layout::default(),
                    );
                    if !self.page_motion.hero_active() {
                        self.picture.draw_abs(cx, picture);
                    }
                    cx.end_turtle();
                }
            } else {
                let text = if detail.loading {
                    "Loading…"
                } else if detail.error.is_some() && offline_image {
                    "This picture is not saved on this device. It loads when you reconnect."
                } else if detail.error.is_some() {
                    "This post's media could not be loaded."
                } else {
                    "This post has no viewable media."
                };
                self.info_value.draw_walk_with_wrap(
                    cx,
                    Walk {
                        abs_pos: Some(media.pos + dvec2(12., 68.)),
                        width: Size::Fixed((media.size.x - 24.).max(1.)),
                        height: Size::fit(),
                        ..Default::default()
                    },
                    Align { x: 0.5, y: 0. },
                    true,
                    text,
                );
            }
        }
        let mut y = media.pos.y + media.size.y + 16.;
        let left = media.pos.x;
        let width = media.size.x;
        if !detail.fullscreen {
            let media_error = detail.error.as_ref().filter(|_| !offline_image);
            if offline_image && detail.error.is_some() && detail.poster.is_some() {
                self.info_value.draw_abs(
                    cx,
                    dvec2(left, y + 3.),
                    "This picture is not saved on this device. It loads when you reconnect.",
                );
                y += 28.;
            }
            if let Some(error) = detail.full_error.as_ref().or(media_error) {
                self.info_value.color = Vec4f::from_u32(colors.destructive);
                for line in chrome::notice_lines(error, width, |line| {
                    tags::measure(cx, &mut self.info_value, line)
                }) {
                    self.info_value.draw_abs(cx, dvec2(left, y + 3.), line);
                    y += 20.;
                }
                self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
                let r = within(dvec2(left, y + 8.), 64., 32.);
                self.capsule.color = Vec4f::from_u32(colors.muted);
                self.capsule.draw_abs(cx, r);
                self.info_label
                    .draw_abs(cx, r.pos + dvec2(13., 6.), "Retry");
                if detail.full_error.is_some() {
                    detail.full_retry = Some(r);
                } else {
                    detail.retry = Some(r);
                }
                y += 56.;
            }
            if detail.waiting_next {
                self.info_value
                    .draw_abs(cx, dvec2(left, y + 3.), "Loading next post…");
                y += 28.;
            }
            if metadata::missing_full(post) && detail.full_error.is_none() {
                self.info_value
                    .draw_abs(cx, dvec2(left, y + 3.), "Loading full-resolution image…");
                y += 36.;
            }
            let appearance = self.welcome.appearance;
            if appearance.shows(Section::Pools) {
                y = detail.pools.draw(self, cx, left, y, width);
            }
            if appearance.shows(Section::Related) {
                y = detail.related.draw(self, cx, left, y, width);
                detail.load_related_thumbs(self, cx);
            }
            if appearance.shows(Section::Description) {
                y = detail
                    .description
                    .draw(self, cx, left, y, width, detail.index);
            }
            if appearance.shows(Section::Tags) {
                self.info_title.draw_abs(cx, dvec2(left, y + 1.), "TAGS");
                y += 34.4;
                y = detail.draw_tags(self, cx, left, y, width);
            }
            if appearance.shows(Section::Comments) {
                let post = &self.explore.posts[detail.index];
                if let Some(request) =
                    detail.request_comments(post, y, frame, self.explore.generation)
                {
                    self.request(cx, request);
                }
                y = detail.comments.draw(self, cx, left, y, width);
            }
            if appearance.shows(Section::Info) {
                let post = &self.explore.posts[detail.index];
                self.surface.color = Vec4f::from_u32(colors.outline);
                self.surface.draw_abs(cx, within(dvec2(left, y), width, 1.));
                y += 18.;
                self.info_title.draw_abs(cx, dvec2(left, y), "FILE INFO");
                y += 32.;
                for (label, value) in &detail.rows {
                    self.info_label.draw_abs(cx, dvec2(left, y), label);
                    let x = left + tags::measure(cx, &mut self.info_label, label) + 4.;
                    if *label == "Post:" && valid_link(&post.source_url) {
                        self.info_value.color = Vec4f::from_u32(colors.primary);
                        self.info_value.draw_abs(cx, dvec2(x, y), value);
                        let text_width = tags::measure(cx, &mut self.info_value, value);
                        detail.link = Some(within(dvec2(x, y - 2.), text_width, 22.));
                        let copy = within(dvec2(x + text_width + 5., y - 2.), 26., 22.);
                        let icon = if detail.copied {
                            &mut self.success_icon
                        } else {
                            &mut self.copy_icon
                        };
                        chrome::glyph(cx, icon, copy.pos + dvec2(6., 4.), 14., colors.primary);
                        detail.copy = Some(copy);
                        self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
                        y += 20.;
                    } else {
                        let lines = chrome::notice_lines(value, left + width - x, |line| {
                            tags::measure(cx, &mut self.info_value, line)
                        });
                        if lines.is_empty() {
                            y += 20.;
                        }
                        for line in lines {
                            self.info_value.draw_abs(cx, dvec2(x, y), line);
                            y += 20.;
                        }
                    }
                }
            }
            // A narrower media box must not remove the very scrollbar that narrowed it.
            let shrink = if gutter > 0. {
                let aspect = detail
                    .image
                    .as_ref()
                    .map_or(detail.aspect, |(_, size)| *size);
                MediaLayout::new(frame, aspect, false).media.size.y - media.size.y
            } else {
                0.
            };
            let shell_padding = if frame.size.x < 768. {
                frame.pos.y + frame.size.y - menu::more_bounds(frame).pos.y + 8.
            } else {
                16.
            };
            let body_padding = 32.;
            let section_margin = 16.;
            detail.overflow =
                (y + shell_padding + body_padding + section_margin + shrink + y_offset
                    - frame.pos.y
                    - frame.size.y)
                    .max(0.);
            detail.scroll = detail.scroll.min(detail.overflow);
            if gutter != detail.gutter(frame) || y_offset != detail.scroll {
                self.area.redraw(cx);
            }
            detail.draw_scrollbar(self, cx, frame);
        }
        detail.sides = [-1, 1]
            .map(|side| !detail.fullscreen && self.can_step_explore_detail(&detail, side));
        let overlay = detail.video.is_some().then(|| self.begin_video_overlay(cx));
        if !detail.fullscreen {
            self.draw_nav_arrows(cx, media, detail.sides, detail.video.is_some(), None);
        }
        self.draw_media_buttons(cx, layout);
        self.draw_post_shortcut(cx, frame, &detail);
        let actions = crate::app::video_overlay::Actions {
            menu: detail.menu_open,
            more: detail.visible_more_bounds(frame, self.settings.fullscreen_actions),
            shortcut: detail.shortcut_bounds(frame),
        };
        self.explore.detail = Some(detail);
        self.draw_explore_post_menu(cx, frame);
        if self.tag_menu_open() {
            self.draw_tag_menu(cx, frame);
        }
        if let Some(overlay) = overlay {
            self.end_video_overlay(cx, overlay, frame, layout, actions);
        }
        self.draw_notice(cx, frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnect_retries_only_failed_media_without_an_active_request() {
        let mut detail = Detail::new(0, 0, &fixture(), None, false);
        assert!(!detail.media_failed());
        detail.error = Some("offline".into());
        assert!(detail.media_failed());
        detail.loading = true;
        assert!(!detail.media_failed());
    }
    use serde_json::json;

    fn fixture() -> Post {
        serde_json::from_value(json!({
            "remoteId":"12", "siteId":"test", "siteName":"Art", "engine":"danbooru",
            "sourceUrl":"https://example.invalid/posts/12", "previewUrl":"/explore/media/thumb.jpg",
            "sampleUrl":"/explore/media/sample.jpg", "fileUrl":"/explore/media/movie.WebM?key=x",
            "score":0,"rating":"s","width":900,"height":1200,"fileSize":524288,"fileExt":"webm",
            "read":false,"favorited":false,"favoriteDeclined":false,"tags":[
                {"tag":"double","category":"general"}, {"tag":"amy","category":"artist"},
                {"tag":"double","category":"species"}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn only_the_current_post_can_replace_categories_text_and_preview() {
        use gooncave_core::{ExplorePostTags, ExplorePostText};
        let mut post = fixture();
        post.engine = "furaffinity".into();
        post.file_url = None;
        post.file_ext = None;
        let mut state = State::default();
        state.detail = Some(Detail::new(0, 5, &post, None, false));
        let tags = post.tags.split_off(1);
        state.posts.push(post);
        let response = ExplorePostTags {
            tags,
            file_url: Some("/explore/media/full.jpg".into()),
            text: Some(ExplorePostText {
                title: Some("Title".into()),
                description: None,
            }),
        };
        assert!(!state.receive_tags(4, Ok(response.clone())));
        assert!(state.posts[0].file_url.is_none());
        assert!(state.posts[0].title.is_none());
        assert!(state.resolved_tags.is_empty());
        state.receive_text(4, Err("offline".into()));
        assert!(!state.detail.as_ref().unwrap().description.failed);
        assert!(!state.receive_tags(5, Err("offline".into())));
        assert!(state.detail.as_ref().unwrap().full_error.is_some());
        assert!(state.receive_tags(5, Ok(response)));
        assert_eq!(
            media_request(&state.posts[0]),
            Some((MediaKind::Image, "/explore/media/full.jpg"))
        );
        assert_eq!(state.posts[0].title.as_deref(), Some("Title"));
        assert!(!state.posts[0].needs_detail_text());
        assert!(state.resolved_tags.contains(&0));
        assert_eq!(state.detail.as_ref().unwrap().groups[0].0, "artist");
    }

    #[test]
    fn an_empty_tag_response_keeps_the_listing_and_text_can_recover() {
        use gooncave_core::{ExplorePostTags, ExplorePostText};
        let post = fixture();
        let mut state = State::default();
        state.detail = Some(Detail::new(0, 3, &post, None, false));
        state.posts.push(post);
        assert!(!state.receive_tags(
            3,
            Ok(ExplorePostTags {
                tags: vec![],
                file_url: None,
                text: None
            })
        ));
        assert_eq!(state.posts[0].tags.len(), 3);
        state.receive_text(3, Err("offline".into()));
        assert!(state.detail.as_ref().unwrap().description.failed);
        assert!(state.posts[0].needs_detail_text());
        state.receive_text(
            3,
            Ok(ExplorePostText {
                title: None,
                description: Some("Details".into()),
            }),
        );
        assert!(!state.detail.as_ref().unwrap().description.failed);
        assert_eq!(state.posts[0].description.as_deref(), Some("Details"));
    }

    #[test]
    fn new_results_keep_an_out_of_feed_post_open_without_duplicating_it() {
        let mut state = State::default();
        let mut extra = fixture();
        extra.remote_id = "70".into();
        state.posts.push(fixture());
        let mut detail = Detail::new(1, 7, &extra, None, false);
        detail.anchor = Some(0);
        detail.extra_post = true;
        state.posts.push(extra.clone());
        state.detail = Some(detail);
        state.resolved_tags.insert(1);
        let saved = state.remove_extra_post().unwrap();
        let mut other = extra.clone();
        other.site_id = "other".into();
        state.posts.push(other);
        state.restore_extra_post(saved);
        assert_eq!(state.detail.as_ref().unwrap().index, 2);
        assert!(!state.resolved_tags.contains(&1));
        assert!(state.resolved_tags.contains(&2));
        let saved = state.remove_extra_post().unwrap();
        state.posts.push(extra);
        state.restore_extra_post(saved);
        assert_eq!(state.detail.as_ref().unwrap().anchor, Some(0));
        assert!(state.remove_extra_post().is_none());
        assert_eq!(state.posts.len(), 3);
    }

    #[test]
    fn original_media_and_post_fields_keep_provider_meaning() {
        let mut post = fixture();
        assert_eq!(
            media_request(&post),
            Some((MediaKind::Video, "/explore/media/movie.WebM?key=x"))
        );
        assert_eq!(
            info_rows(&post),
            vec![
                ("Site:", "Art".into()),
                ("Post:", "#12".into()),
                ("Rating:", "Sensitive".into()),
                ("Score:", "0".into()),
                ("Size:", "900×1200".into()),
                ("Type:", "WEBM · 512 KB".into()),
                ("Tags:", "3".into()),
            ]
        );
        assert_eq!(
            group_tags(&post),
            vec![
                ("artist".into(), vec!["amy".into()]),
                ("general".into(), vec!["double".into()])
            ]
        );
        post.file_url = Some("/explore/media/loop.gif".into());
        post.file_ext = None;
        assert_eq!(
            media_request(&post),
            Some((MediaKind::Image, "/explore/media/loop.gif"))
        );
        post.file_url = Some("/explore/media/large.jpg".into());
        assert_eq!(
            media_request(&post),
            Some((MediaKind::Image, "/explore/media/sample.jpg"))
        );
        post.source_url = "https://rule34.xxx/index.php?page=post".into();
        assert_eq!(
            media_request(&post),
            Some((MediaKind::Image, "/explore/media/large.jpg"))
        );
    }

    #[test]
    fn comments_wait_for_proximity_and_ignore_other_posts_and_media_retries() {
        let mut post = fixture();
        let frame = within(dvec2(0., 24.), 390., 800.);
        let mut d = Detail::new(0, 7, &post, None, false);
        post.comment_count = Some(0.);
        assert!(d.request_comments(&post, 100., frame, 1).is_none());
        post.comment_count = None;
        assert!(d.request_comments(&post, 1425., frame, 1).is_none());
        assert!(matches!(
            d.request_comments(&post, 1424., frame, 1),
            Some(Request::ExploreComments(1, 7, _, _))
        ));
        assert!(d.request_comments(&post, 200., frame, 1).is_none());
        d.receive_comments(6, Err("stale".into()));
        assert!(d.comments.result.is_none());
        d.token = 8;
        d.receive_comments(7, Ok(vec![]));
        assert!(matches!(d.comments.result, Some(Ok(_))));
        assert!(d.request_comments(&post, 200., frame, 1).is_none());
    }

    #[test]
    fn dragging_the_scrollbar_reaches_both_ends_and_fullscreen_frees_its_width() {
        let mut detail = Detail::new(0, 0, &fixture(), None, false);
        let frame = within(dvec2(0., 24.), 1024., 744.);
        assert_eq!(detail.gutter(frame), 0.);
        detail.overflow = 2000.;
        let media = detail.media_layout(frame).media;
        assert_eq!(media.size.x, 953.);
        detail.start_scrollbar(frame, dvec2(1017., 84.));
        assert!(detail.gestures.thumb_offset.is_some());
        detail.drag_scrollbar(frame, 820.);
        assert_eq!(detail.scroll, 2000.);
        detail.drag_scrollbar(frame, 0.);
        assert_eq!(detail.scroll, 0.);
        detail.fullscreen = true;
        assert_eq!(detail.media_layout(frame).media.size.x, 1024.);
        assert_eq!(detail.gutter(frame), 0.);
    }

    #[test]
    fn corner_vote_requires_press_and_release_on_the_same_side() {
        let mut detail = Detail::new(0, 0, &fixture(), None, false);
        for w in [390., 1024.] {
            let frame = within(dvec2(0., 0.), w, 768.);
            detail.shortcut = Quick::Vote;
            let row = detail.shortcut_bounds(frame).unwrap();
            let up = row.pos + dvec2(24., 24.);
            let down = up + dvec2(48., 0.);
            assert_eq!(detail.shortcut_tap(frame, up, up), Some(Action::Vote(1)));
            assert_eq!(
                detail.shortcut_tap(frame, down, down),
                Some(Action::Vote(-1))
            );
            assert_eq!(detail.shortcut_tap(frame, up, down), None);
            detail.shortcut = Quick::Share;
            assert_eq!(
                detail.shortcut_tap(frame, down, down),
                Some(Action::ShareLink)
            );
            assert_eq!(detail.shortcut_tap(frame, up, up), None);
            detail.shortcut = Quick::None;
            assert_eq!(detail.shortcut_tap(frame, down, down), None);
        }
    }

    #[test]
    fn favorite_uses_the_corner_row_and_stays_fixed_when_the_media_scrolls() {
        let post = fixture();
        let mut detail = Detail::new(0, 0, &post, None, false);
        detail.overflow = 200.;
        for (frame, origin) in [
            (within(dvec2(0., 0.), 390., 844.), dvec2(252., 769.)),
            (within(dvec2(0., 24.), 1024., 744.), dvec2(867., 689.)),
        ] {
            detail.scroll = 0.;
            let bounds = detail.shortcut_bounds(frame).unwrap();
            assert_eq!(bounds.pos, origin);
            assert_eq!(bounds.size, dvec2(48., 48.));
            detail.scroll = 200.;
            assert_eq!(detail.shortcut_bounds(frame), Some(bounds));
        }
        detail.fullscreen = true;
        assert!(detail
            .shortcut_bounds(within(dvec2(0., 0.), 390., 844.))
            .is_none());
    }

    #[test]
    fn vote_shortcuts_accept_plus_and_minus_without_repeating_or_zooming() {
        let post = fixture();
        let mut detail = Detail::new(0, 0, &post, None, false);
        for (code, shift, control, repeat, action) in [
            (KeyCode::Equals, true, false, false, Some(Action::Vote(1))),
            (KeyCode::Equals, false, false, false, None),
            (
                KeyCode::NumpadAdd,
                false,
                false,
                false,
                Some(Action::Vote(1)),
            ),
            (
                KeyCode::NumpadSubtract,
                false,
                false,
                false,
                Some(Action::Vote(-1)),
            ),
            (KeyCode::Minus, false, false, false, Some(Action::Vote(-1))),
            (KeyCode::Minus, true, false, false, None),
            (KeyCode::Minus, false, true, false, None),
            (KeyCode::NumpadAdd, false, false, true, None),
        ] {
            assert_eq!(
                detail.keyboard(
                    &KeyEvent {
                        key_code: code,
                        is_repeat: repeat,
                        modifiers: KeyModifiers {
                            shift,
                            control,
                            ..Default::default()
                        },
                        time: 0.,
                    },
                    true,
                    crate::app::settings::shortcuts::Bindings::default().event_action(
                        &KeyEvent {
                            key_code: code,
                            is_repeat: repeat,
                            modifiers: KeyModifiers {
                                shift,
                                control,
                                ..Default::default()
                            },
                            time: 0.,
                        },
                        crate::app::settings::shortcuts::Context::Detail
                    )
                ),
                action
            );
        }
    }

    #[test]
    fn vote_updates_the_detail_score_by_the_vote_delta_and_preserves_missing_scores() {
        use crate::app::explore::vote::apply;

        let mut post = fixture();
        for (vote, score) in [(Some(1), 1.), (Some(-1), -1.), (Some(-1), -1.), (None, 0.)] {
            apply(&mut post, vote);
            assert_eq!(post.voted, vote);
            assert_eq!(post.score, Some(score));
            assert!(info_rows(&post).contains(&("Score:", score.to_string())));
        }

        post.score = None;
        apply(&mut post, Some(1));
        assert_eq!(post.voted, Some(1));
        assert_eq!(post.score, None);
        assert!(info_rows(&post).iter().all(|(label, _)| *label != "Score:"));
    }

    #[test]
    fn history_arrows_skip_library_entries_even_across_a_page_of_only_local_files() {
        let remote = fixture();
        let mut local = fixture();
        local.site_id = super::super::local_history::LIBRARY_SITE.to_owned();
        let posts = [local.clone(), remote.clone(), local.clone(), local, remote];
        let history = history_selection::HistorySelection::default();
        assert_eq!(adjacent_remote(&posts, 1, -1, &history), None);
        assert_eq!(adjacent_remote(&posts[..4], 1, 1, &history), None);
        assert_eq!(adjacent_remote(&posts, 1, 1, &history), Some(4));
        assert_eq!(adjacent_remote(&posts, 4, -1, &history), Some(1));
        assert_eq!(adjacent_remote(&posts, 4, 1, &history), None);
        assert_eq!(adjacent_remote(&posts, 1, 0, &history), None);
    }

    #[test]
    fn only_web_links_open() {
        assert!(valid_link("https://example.invalid/post#12"));
        assert!(!valid_link("javascript://example.invalid/post"));
        assert!(!valid_link("https://user@example.invalid"));
        assert!(!valid_link("https://example.invalid/\n"));
    }
}

use super::*;
use detail::scrollbar::{gutter, Track};
use gooncave_core::{ExplorePoolPage, ExplorePoolPost};
use makepad_platform::{
    a11y,
    a11y_tree::{Actions, Node, Role, States, Toggle},
};
use makepad_widgets::image_cache::ImageBuffer;
use std::{ops::Range, time::Instant};

const GAP: f64 = 8.;
const TILE_HEIGHT: f64 = 220.;
// Makepad rounds a corner by twice the radius it is given: this shows 12 px.
const TILE_RADIUS: f32 = 6.;
const MIN_TILE_WIDTH: f64 = 160.;
const HEADER_HEIGHT: f64 = 68.8;
const BUTTON: f64 = 40.;
const BAR_HEIGHT: f64 = 44.;
const BAR_GAP: f64 = 20.;
// The window's own buttons, plus the space the page keeps from them.
const BAR_END: f64 = 124. + 28.;
const INK: u32 = 0xffffffff;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app) enum Action {
    Back,
    Sidebar(usize),
    Open(usize),
    LoadMore(usize),
    ToggleSubscription,
    ShowDownloaded,
}

impl Action {
    fn semantic_id(self) -> Option<u64> {
        let (index, kind) = match self {
            Self::Back => (0, 0),
            Self::ToggleSubscription => (0, 1),
            Self::Open(index) => (index, 2),
            Self::LoadMore(page) => (page, 3),
            Self::Sidebar(_) | Self::ShowDownloaded => return None,
        };
        Some(
            live_id!(explore_pool_target)
                .0
                .wrapping_add((index as u64).wrapping_mul(4) + kind),
        )
    }
}

#[derive(Default)]
pub(in crate::app) struct State {
    pub(in crate::app) site_id: String,
    pub(in crate::app) pool_id: String,
    pub(in crate::app) posts: Vec<ExplorePoolPost>,
    pub(in crate::app) post_ids: Vec<String>,
    name: String,
    site_name: String,
    count: usize,
    page: usize,
    page_size: usize,
    pending_page: Option<usize>,
    error: Option<String>,
    scroll: f64,
    overflow: f64,
    drag: Option<f64>,
    thumb_offset: Option<f64>,
    marquee_start: Option<Instant>,
    marquee_frame: NextFrame,
    targets: Vec<(Rect, Action)>,
    images: HashMap<usize, Texture>,
    failed: HashSet<usize>,
    pending_images: HashSet<usize>,
}

impl State {
    pub(super) fn semantic_controls(
        &self,
        frame: Rect,
        back_label: &str,
        subscribed: Option<bool>,
    ) -> Vec<(u64, Node, Action)> {
        let mut controls: Vec<_> = self
            .targets
            .iter()
            .filter_map(|&(bounds, action)| {
                let id = action.semantic_id()?;
                let bounds = bounds.clip((frame.pos, frame.pos + frame.size));
                if bounds.size.x <= 0. || bounds.size.y <= 0. {
                    return None;
                }
                let (name, toggle) = match action {
                    Action::Back => (back_label.to_owned(), Toggle::None),
                    Action::ToggleSubscription => (
                        if subscribed == Some(true) {
                            "Subscribed"
                        } else {
                            "Subscribe"
                        }
                        .to_owned(),
                        if subscribed == Some(true) {
                            Toggle::On
                        } else {
                            Toggle::Off
                        },
                    ),
                    Action::Open(index) => {
                        let post = &self.posts.get(index)?.post;
                        (
                            format!("Open post {} from {}", post.remote_id, post.site_name),
                            Toggle::None,
                        )
                    }
                    Action::LoadMore(_) => (
                        if self.error.is_some() {
                            "Retry"
                        } else {
                            "Load more"
                        }
                        .to_owned(),
                        Toggle::None,
                    ),
                    Action::Sidebar(_) | Action::ShowDownloaded => return None,
                };
                Some((
                    id,
                    Node {
                        role: Role::Button,
                        name,
                        bounds: a11y::semantic_rect(bounds),
                        states: States::FOCUSABLE,
                        actions: Actions::PRESS,
                        toggle,
                        ..Default::default()
                    },
                    action,
                ))
            })
            .collect();
        controls.sort_by_key(|(_, _, action)| match action {
            Action::Back | Action::ToggleSubscription => 0,
            Action::Open(_) => 1,
            _ => 2,
        });
        controls
    }

    pub(in crate::app) fn reconnect_thumbnails(&mut self) {
        self.failed.clear();
    }

    pub(in crate::app) fn retry_empty_page(&mut self) -> Option<usize> {
        self.posts.is_empty().then(|| self.begin_page()).flatten()
    }

    pub(in crate::app) fn new(site_id: String, pool_id: String) -> Self {
        Self {
            site_id,
            pool_id,
            ..Default::default()
        }
    }

    fn next_page(&self) -> Option<usize> {
        (self.page == 0 || self.page.saturating_mul(self.page_size) < self.count)
            .then_some(self.page + 1)
    }

    pub(in crate::app) fn begin_page(&mut self) -> Option<usize> {
        if self.pending_page.is_some() {
            return None;
        }
        let page = self.next_page()?;
        self.pending_page = Some(page);
        self.error = None;
        Some(page)
    }

    pub(in crate::app) fn receive_page(
        &mut self,
        requested: usize,
        result: Result<ExplorePoolPage, String>,
    ) {
        if self.pending_page != Some(requested) {
            return;
        }
        self.pending_page = None;
        let page = match result {
            Ok(page)
                if page.page == requested
                    && page.site_id == self.site_id
                    && page.pool_id == self.pool_id
                    && page.page_size != 0 =>
            {
                page
            }
            Ok(_) => {
                self.error = Some("The site returned a different pool page. Try again.".into());
                return;
            }
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        if self.page == 0 {
            self.name = page.name;
            self.site_name = page.site_name;
            self.post_ids = page.post_ids;
            self.count = page.post_count;
            self.page_size = page.page_size;
        }
        let previous: HashSet<_> = self
            .posts
            .iter()
            .map(|post| post.post.remote_id.as_str())
            .collect();
        let mut added_ids = HashSet::new();
        let added = page
            .posts
            .into_iter()
            .filter(|post| {
                !previous.contains(post.post.remote_id.as_str())
                    && added_ids.insert(post.post.remote_id.clone())
            })
            .collect::<Vec<_>>();
        self.posts.extend(added);
        self.page = page.page;
    }

    pub(in crate::app) fn receive_thumb(
        &mut self,
        cx: &mut Cx,
        index: usize,
        result: Result<ImageBuffer, String>,
    ) {
        if !self.pending_images.remove(&index) {
            return;
        }
        match result {
            Ok(buffer) => {
                if self
                    .targets
                    .iter()
                    .any(|(_, action)| *action == Action::Open(index))
                {
                    self.images.insert(index, buffer.into_new_texture(cx));
                }
            }
            Err(_) => {
                eprintln!("[developer] Could not load the pool page preview");
                self.failed.insert(index);
            }
        }
    }

    pub(in crate::app) fn input(
        &mut self,
        cx: &mut Cx,
        event: &Event,
        area: Area,
    ) -> Option<Action> {
        if dismiss_requested(event) {
            return Some(Action::Back);
        }
        if self.marquee_frame.is_event(event).is_some() {
            area.redraw(cx);
            return None;
        }
        if let Event::Scroll(e) = event {
            self.scroll = (self.scroll + e.scroll.y).clamp(0., self.overflow);
            e.handled_y.set(true);
            area.redraw(cx);
            return None;
        }
        if matches!(event, Event::FingerCancel(_) | Event::Pause) {
            self.drag = None;
            self.thumb_offset = None;
            return None;
        }
        let frame = area.rect(cx);
        let track = Track::new(frame, frame.size.x, self.overflow, self.scroll);
        match event.hits(cx, area) {
            Hit::FingerDown(e) if e.device.is_primary_hit() => {
                cx.set_key_focus(area);
                if let Some(track) = track.as_ref().filter(|track| track.contains(e.abs)) {
                    self.thumb_offset = track.press(e.abs, &mut self.scroll);
                    self.drag = None;
                    area.redraw(cx);
                } else if frame.size.x < chrome::WIDE
                    || e.abs.x >= frame.pos.x + chrome::menu_width(frame.size.x)
                {
                    self.drag = Some(e.abs.y);
                    self.thumb_offset = None;
                }
            }
            Hit::FingerMove(e) => {
                if let Some(offset) = self.thumb_offset {
                    if let Some(scroll) = track
                        .as_ref()
                        .and_then(|track| track.scroll_at(e.abs.y - offset))
                    {
                        self.scroll = scroll;
                        area.redraw(cx);
                    }
                } else if let Some(last) = self.drag.as_mut() {
                    self.scroll = (self.scroll + *last - e.abs.y).clamp(0., self.overflow);
                    *last = e.abs.y;
                    area.redraw(cx);
                }
            }
            Hit::FingerUp(e) if e.device.is_primary_hit() => {
                self.drag = None;
                self.thumb_offset = None;
                if e.cancelled
                    || !e.is_over
                    || (e.abs - e.abs_start).length() >= AXIS_THRESHOLD
                    || track
                        .as_ref()
                        .is_some_and(|track| track.contains(e.abs_start))
                {
                    return None;
                }
                if frame.size.x >= chrome::WIDE {
                    if let Some(index) = (0..5).find(|index| {
                        let row = chrome::menu_row(frame, *index);
                        row.contains(e.abs) && row.contains(e.abs_start)
                    }) {
                        return Some(Action::Sidebar(index));
                    }
                }
                let action = self.targets.iter().rev().find_map(|(r, action)| {
                    (r.contains(e.abs) && r.contains(e.abs_start)).then_some(*action)
                });
                return match action {
                    Some(Action::LoadMore(_)) => self.begin_page().map(Action::LoadMore),
                    other => other,
                };
            }
            _ => {}
        }
        None
    }

    pub(in crate::app) fn draw(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        frame: Rect,
        back_label: &str,
        subscribed: Option<bool>,
        subscription_pending: bool,
    ) -> Vec<(usize, String)> {
        let colors = g.palette();
        self.targets.clear();
        self.marquee_frame = NextFrame::default();
        let window_width = frame.pos.x + frame.size.x;
        let wide = window_width >= 768.;
        let left_pad = if window_width >= chrome::WIDE {
            32.
        } else if wide {
            28.
        } else {
            16.
        };
        let right_pad = if wide { 28. } else { 16. };
        let left = frame.pos.x + left_pad;
        let top = frame.pos.y + if wide { 20. } else { 12. };
        let no_saved_posts = g.offline && self.posts.is_empty() && self.pending_page.is_none();
        let next = if no_saved_posts {
            None
        } else {
            self.next_page()
        };
        let footer_height = if next.is_some() && (self.page != 0 || self.error.is_some()) {
            48.
        } else {
            0.
        };
        let mut layout = |width| {
            let error = self
                .error
                .as_deref()
                .filter(|_| !no_saved_posts)
                .map(|message| {
                    chrome::notice_lines(message, width, |s| {
                        tags::measure(cx, &mut g.info_value, s)
                    })
                });
            let error_height = error
                .as_ref()
                .map_or(0., |lines| 20. * lines.len() as f64 + 8.);
            let grid_y = top + HEADER_HEIGHT + error_height;
            let grid = Grid::new(width, self.posts.len());
            let end_padding = if wide { 16. } else { 96. };
            let content_end = grid_y + grid.height() + footer_height + end_padding;
            let overflow = (content_end - frame.pos.y - frame.size.y).max(0.);
            (error, grid_y, grid, overflow)
        };
        let base_width = (frame.size.x - left_pad - right_pad).max(1.);
        let initial = layout(base_width);
        let reserved = gutter(window_width, frame.size.y, initial.3);
        let width = (base_width - reserved).max(1.);
        let (error, grid_y, grid, overflow) = if reserved > 0. {
            layout(width)
        } else {
            initial
        };
        self.overflow = overflow;
        self.scroll = self.scroll.min(self.overflow);
        let grid_y = grid_y - self.scroll;
        let footer_y = grid_y + grid.height() + 16.;
        let bar = window_bar();
        let edge = if bar {
            let clip = top + HEADER_HEIGHT - 16.;
            rect(
                dvec2(frame.pos.x, clip),
                frame.size.x,
                (frame.pos.y + frame.size.y - clip).max(0.),
            )
        } else {
            g.scroll_clip(frame, frame, self.scroll >= top + BUTTON - frame.pos.y)
        };
        let visible = grid.visible(edge.pos.y - grid_y, edge.pos.y + edge.size.y - grid_y);
        let mut requests = Vec::new();

        g.surface.color = Vec4f::from_u32(colors.page);
        let background = g.edge_frame(frame);
        g.surface.draw_abs(cx, background);
        cx.begin_turtle(
            Walk {
                abs_pos: Some(edge.pos),
                width: Size::Fixed(edge.size.x.max(1.)),
                height: Size::Fixed(edge.size.y.max(1.)),
                ..Default::default()
            },
            Layout::default(),
        );
        if no_saved_posts {
            let button = g.draw_offline_prompt(
                cx,
                rect(dvec2(left, grid_y), width, 112.),
                g.offline_action_focused,
            );
            self.targets.push((button, Action::ShowDownloaded));
        } else if let Some(lines) = error {
            g.info_value.color = Vec4f::from_u32(colors.destructive);
            for (index, line) in lines.into_iter().enumerate() {
                g.info_value.draw_abs(
                    cx,
                    dvec2(left, top + HEADER_HEIGHT - self.scroll + 20. * index as f64),
                    line,
                );
            }
            g.info_value.color = Vec4f::from_u32(colors.muted_foreground);
        }

        for index in visible.clone() {
            let item = &self.posts[index];
            let bounds = grid.tile(dvec2(left, grid_y), index);
            let target = bounds
                .clip((frame.pos, frame.pos + frame.size))
                .clip((edge.pos, edge.pos + edge.size));
            if target.size.x > 0. && target.size.y > 0. {
                self.targets.push((target, Action::Open(index)));
            }
            let url = item
                .post
                .preview_url
                .as_ref()
                .or(item.post.sample_url.as_ref());
            let tile = &mut g.account_card_surface;
            tile.color = Vec4f::from_u32(colors.surface_media);
            tile.draw_vars
                .set_dyn_instance(cx, live_id!(radii), &[TILE_RADIUS, TILE_RADIUS]);
            tile.draw_vars
                .set_dyn_instance(cx, live_id!(outline), &[0., 0., 0., 0.]);
            tile.draw_abs(cx, bounds);
            if let Some(texture) = self.images.get(&index) {
                g.picture.border_radius = TILE_RADIUS;
                draw_thumbnail(cx, &mut g.picture, texture, bounds);
            } else {
                if let Some(url) = url.filter(|_| !self.failed.contains(&index)) {
                    if self.pending_images.len() < worker::EXPLORE_THUMB_LIMIT
                        && self.pending_images.insert(index)
                    {
                        requests.push((index, url.clone()));
                    }
                } else {
                    center(
                        cx,
                        &mut g.info_value,
                        bounds,
                        "no preview",
                        colors.muted_foreground,
                    );
                }
            }
            if url.is_some() && is_video(item) {
                let icon = bounds.pos + (bounds.size - dvec2(40., 40.)) * 0.5;
                g.capsule.color = Vec4f::from_u32(0x000000b3);
                g.capsule.draw_abs(cx, rect(icon, 40., 40.));
                chrome::glyph(cx, &mut g.pool_play_icon, icon + dvec2(8., 8.), 24., INK);
            }
            let number = item.position.to_string();
            let number_width = tags::measure(cx, &mut g.empty_label, &number) + 16.;
            chip(
                g,
                cx,
                rect(bounds.pos + dvec2(8., TILE_HEIGHT - 30.), number_width, 22.),
                &number,
            );
            if item.post.library_file_id.is_some() {
                let saved = tags::measure(cx, &mut g.empty_label, "saved") + 16.;
                chip(
                    g,
                    cx,
                    rect(
                        bounds.pos + dvec2(bounds.size.x - saved - 8., 8.),
                        saved,
                        22.,
                    ),
                    "saved",
                );
            }
        }
        self.images.retain(|index, _| visible.contains(index));
        cx.end_turtle();
        cx.begin_turtle(
            Walk {
                abs_pos: Some(frame.pos),
                width: Size::Fixed(frame.size.x.max(1.)),
                height: Size::Fixed(frame.size.y.max(1.)),
                ..Default::default()
            },
            Layout::default(),
        );
        if let Some(page) = next.filter(|_| footer_height > 0.) {
            if self.pending_page.is_some() {
                if footer_y + 16. > frame.pos.y && footer_y < frame.pos.y + frame.size.y {
                    g.draw_wave(cx, left + width / 2., footer_y, width);
                }
            } else {
                let label = if self.error.is_some() {
                    "Retry"
                } else {
                    "Load more"
                };
                let w = tags::measure(cx, &mut g.empty_label, label) + 28.;
                let footer = rect(dvec2(left + (width - w) / 2., footer_y), w, 32.);
                g.capsule.color = Vec4f::from_u32(colors.button);
                g.capsule.draw_abs(cx, footer);
                self.targets.push((footer, Action::LoadMore(page)));
                center(cx, &mut g.empty_label, footer, label, colors.foreground);
            }
        }

        let head_y = if bar { top } else { top - self.scroll };
        self.draw_header(
            g,
            cx,
            rect(dvec2(left, head_y), width, BUTTON),
            wide,
            bar.then_some(frame),
            back_label,
            subscribed,
            subscription_pending,
        );
        if let Some(track) = Track::new(frame, window_width, self.overflow, self.scroll) {
            track.draw(g, cx, self.thumb_offset.is_some(), None);
        }
        cx.end_turtle();
        requests
    }

    fn draw_header(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        bounds: Rect,
        wide: bool,
        window: Option<Rect>,
        back_label: &str,
        subscribed: Option<bool>,
        pending: bool,
    ) {
        let colors = g.palette();
        let subscription = if subscribed == Some(true) {
            "Subscribed"
        } else {
            "Subscribe"
        };
        let pad = if window.is_some() { 22. } else { 46. };
        let measure_button = |cx: &mut Cx2d, font: &mut DrawText, label: &str| {
            if wide {
                tags::measure(cx, font, label) + pad
            } else if window.is_some() {
                16.
            } else {
                BUTTON
            }
        };
        let left_width = measure_button(cx, &mut g.empty_label, back_label);
        let right_width = measure_button(cx, &mut g.empty_label, subscription);
        let on = subscribed == Some(true);
        let waiting = subscribed.is_none() || pending;
        let (back, right, back_ink, ink) = if let Some(frame) = window {
            let [back, right] = bar_links(frame, left_width, right_width);
            let ink = if waiting {
                colors.muted_foreground
            } else {
                colors.primary
            };
            (back, right, colors.primary, ink)
        } else {
            let back = rect(bounds.pos, left_width, BUTTON);
            let right = rect(
                bounds.pos + dvec2(bounds.size.x - right_width, 0.),
                right_width,
                BUTTON,
            );
            g.capsule.color = Vec4f::from_u32(colors.button);
            g.capsule.draw_abs(cx, back);
            g.capsule.color = Vec4f::from_u32(if on { colors.primary } else { colors.button });
            g.capsule.draw_abs(cx, right);
            let ink = if on {
                colors.primary_foreground
            } else if waiting {
                colors.muted_foreground
            } else {
                colors.foreground
            };
            (back, right, colors.foreground, ink)
        };
        let inset = if window.is_some() { 0. } else { 12. };
        let glyph_at = |r: Rect| r.pos + dvec2(inset, (r.size.y - 16.) / 2.);
        chrome::glyph(cx, &mut g.back_icon, glyph_at(back), 16., back_ink);
        chrome::glyph(cx, &mut g.rss_icon, glyph_at(right), 16., ink);
        self.targets.push((back, Action::Back));
        if !waiting {
            self.targets.push((right, Action::ToggleSubscription));
        }
        if wide {
            for (r, label, ink) in [(back, back_label, back_ink), (right, subscription, ink)] {
                g.empty_label.color = Vec4f::from_u32(ink);
                g.empty_label
                    .draw_abs(cx, glyph_at(r) + dvec2(22., 0.), label);
            }
        }

        let (pos, title_end) = if window.is_some() {
            (bounds.pos, back.pos.x - 16.)
        } else {
            (bounds.pos + dvec2(left_width + 12., 0.), right.pos.x - 12.)
        };
        let title_width = (title_end - pos.x).max(1.);
        let title = if self.page == 0 { "Pool" } else { &self.name }.to_uppercase();
        let old_size = g.info_title.text_style.font_size;
        g.info_title.text_style.font_size = 18.;
        let overflow = (tags::measure(cx, &mut g.info_title, &title) - title_width).ceil();
        if overflow > 0.
            && pos.y + 28. > cx.turtle().rect().pos.y
            && !tween::tween_ticker_ref(cx).reduced_motion
        {
            let time = self
                .marquee_start
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs_f64();
            let shift = marquee_offset(time, overflow);
            self.marquee_frame = cx.new_next_frame();
            cx.begin_turtle(
                Walk {
                    abs_pos: Some(pos),
                    width: Size::Fixed(title_width),
                    height: Size::Fixed(28.),
                    ..Default::default()
                },
                Layout::default(),
            );
            g.info_title.color = Vec4f::from_u32(colors.foreground);
            g.info_title.draw_abs(cx, pos - dvec2(shift, 3.), &title);
            cx.end_turtle();
        } else {
            self.marquee_start = None;
            line(
                cx,
                &mut g.info_title,
                pos - dvec2(0., 3.),
                title_width,
                &title,
                colors.foreground,
            );
        }
        g.info_title.text_style.font_size = old_size;
        if self.page != 0 {
            let subtitle = format!("{} posts on {}", self.count, self.site_name);
            line(
                cx,
                &mut g.info_value,
                pos + dvec2(0., 32.),
                title_width,
                &subtitle,
                colors.muted_foreground,
            );
        } else if self.pending_page.is_some() {
            line(
                cx,
                &mut g.info_value,
                pos + dvec2(0., 32.),
                title_width,
                "Loading…",
                colors.muted_foreground,
            );
        }
    }
}

fn marquee_offset(elapsed: f64, overflow: f64) -> f64 {
    const SPEED: f64 = 40.;
    const PAUSE: f64 = 0.15;
    const TRAVEL: f64 = 1. - 2. * PAUSE;
    let duration = overflow / SPEED / TRAVEL;
    let pass = (elapsed / duration).rem_euclid(2.);
    let phase = if pass > 1. { 2. - pass } else { pass };
    let traveled = ((phase - PAUSE) / TRAVEL).clamp(0., 1.);
    let ease = tween::Easing::CubicBezier {
        x1: 0.42,
        y1: 0.,
        x2: 0.58,
        y2: 1.,
    };
    overflow * ease.map(traveled)
}

/// Whether the window's own buttons lie over the top of the page.
fn window_bar() -> bool {
    #[cfg(target_os = "linux")]
    return system_appearance::wayland_only();
    #[cfg(not(target_os = "linux"))]
    false
}

/// Where the two links of the window bar go, given the widths of what they show.
fn bar_links(frame: Rect, back: f64, subscribe: f64) -> [Rect; 2] {
    let end = frame.pos.x + frame.size.x - BAR_END;
    let link = |x, width| rect(dvec2(x, frame.pos.y), width, BAR_HEIGHT);
    [
        link(end - subscribe - BAR_GAP - back, back),
        link(end - subscribe, subscribe),
    ]
}

fn is_video(item: &ExplorePoolPost) -> bool {
    item.post.file_ext.as_deref().is_some_and(detail::video_ext)
        || item
            .post
            .file_url
            .as_deref()
            .and_then(|url| url.split(['?', '#']).next())
            .and_then(|url| url.rsplit_once('.'))
            .is_some_and(|(_, ext)| detail::video_ext(ext))
}

fn rect(pos: Vec2d, width: f64, height: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width, height),
    }
}

fn center(cx: &mut Cx2d, font: &mut DrawText, bounds: Rect, label: &str, ink: u32) {
    let width = tags::measure(cx, font, label);
    font.color = Vec4f::from_u32(ink);
    font.draw_abs(
        cx,
        bounds.pos + dvec2((bounds.size.x - width) / 2., (bounds.size.y - 16.) / 2.),
        label,
    );
}

fn line(cx: &mut Cx2d, font: &mut DrawText, pos: Vec2d, width: f64, text: &str, ink: u32) {
    font.color = Vec4f::from_u32(ink);
    if tags::measure(cx, font, text) <= width {
        font.draw_abs(cx, pos, text);
        return;
    }
    let ellipsis = tags::measure(cx, font, "…");
    let end = text
        .char_indices()
        .map(|(index, _)| index)
        .take_while(|index| tags::measure(cx, font, &text[..*index]) + ellipsis <= width)
        .last()
        .unwrap_or(0);
    font.draw_abs(cx, pos, &format!("{}…", &text[..end]));
}

fn chip(g: &mut Gallery, cx: &mut Cx2d, bounds: Rect, text: &str) {
    g.capsule.color = Vec4f::from_u32(0x000000b3);
    g.capsule.draw_abs(cx, bounds);
    center(cx, &mut g.empty_label, bounds, text, INK);
}

struct Grid {
    columns: usize,
    width: f64,
    count: usize,
}

impl Grid {
    fn new(width: f64, count: usize) -> Self {
        let columns = ((width + GAP) / (MIN_TILE_WIDTH + GAP)).floor().max(1.) as usize;
        let width = (width - GAP * (columns - 1) as f64) / columns as f64;
        Self {
            columns,
            width,
            count,
        }
    }

    fn tile(&self, origin: Vec2d, index: usize) -> Rect {
        let row = index / self.columns;
        let column = index % self.columns;
        let offset = dvec2(
            column as f64 * (self.width + GAP),
            row as f64 * (TILE_HEIGHT + GAP),
        );
        rect(origin + offset, self.width, TILE_HEIGHT)
    }

    fn height(&self) -> f64 {
        (self.count.div_ceil(self.columns) as f64 * (TILE_HEIGHT + GAP) - GAP).max(0.)
    }

    fn visible(&self, top: f64, bottom: f64) -> Range<usize> {
        let stride = TILE_HEIGHT + GAP;
        let first = (top / stride).floor().max(0.) as usize * self.columns;
        let last = (bottom / stride).ceil().max(0.) as usize * self.columns;
        first.min(self.count)..last.min(self.count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn semantics_exposes_only_visible_actionable_pool_targets() {
        let frame = rect(dvec2(0., 0.), 390., 744.);
        let mut state = State::new("site".into(), "3".into());
        state.begin_page();
        state.receive_page(1, Ok(page(1, &["90", "30", "60"])));
        state.targets = vec![
            (rect(dvec2(16., 60.), 160., 226.), Action::Open(0)),
            (rect(dvec2(16., 300.), 160., 226.), Action::Open(1)),
            (rect(dvec2(16., 800.), 160., 226.), Action::Open(2)),
            (rect(dvec2(140., 700.), 100., 32.), Action::LoadMore(2)),
            (rect(dvec2(100., 100.), 100., 32.), Action::ShowDownloaded),
            (rect(dvec2(0., -10.), 44., 40.), Action::Back),
            (rect(dvec2(340., 10.), 40., 40.), Action::ToggleSubscription),
        ];
        let controls = state.semantic_controls(frame, "Back to explore", Some(true));
        let names: Vec<_> = controls
            .iter()
            .map(|(_, node, _)| node.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "Back to explore",
                "Subscribed",
                "Open post 90 from Fixture",
                "Open post 30 from Fixture",
                "Load more"
            ]
        );
        assert_eq!(controls[1].1.toggle, Toggle::On);
        assert_eq!(controls[0].1.bounds.h, 30.);
        assert!(controls
            .iter()
            .all(|(_, node, _)| node.actions == Actions::PRESS));
        let ids: HashSet<_> = controls.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(ids.len(), controls.len());
        state.error = Some("failed".into());
        assert_eq!(
            state.semantic_controls(frame, "Back to library", Some(false))[4]
                .1
                .name,
            "Retry"
        );
        assert_eq!(
            state.semantic_controls(frame, "Back to library", Some(false))[1]
                .1
                .toggle,
            Toggle::Off
        );
    }

    fn page(number: usize, ids: &[&str]) -> ExplorePoolPage {
        serde_json::from_value(json!({
            "poolId":"3", "siteId":"site", "siteName":"Fixture", "name":"Test Pool",
            "postCount":4, "page":number, "pageSize":2, "postIds":["90", "30", "7", "22"],
            "posts": ids.iter().enumerate().map(|(i,id)| json!({
                "position":(number-1)*2+i+1, "remoteId":id, "siteId":"site", "siteName":"Fixture", "engine":"e621",
                "sourceUrl":"https://example.invalid/posts/1",
                "tags":[], "read":false, "favorited":false, "favoriteDeclined":false
            })).collect::<Vec<_>>(),
        })).unwrap()
    }

    #[test]
    fn pool_pages_preserve_provider_order_and_stop_at_declared_end_even_with_missing_posts() {
        let mut state = State::new("site".into(), "3".into());
        assert_eq!(state.begin_page(), Some(1));
        assert_eq!(state.begin_page(), None);
        state.receive_page(1, Ok(page(1, &["90", "30"])));
        state.scroll = 210.;
        assert_eq!(state.begin_page(), Some(2));
        state.receive_page(1, Ok(page(1, &["90", "30"])));
        state.receive_page(2, Err("offline".into()));
        assert_eq!(state.begin_page(), Some(2));
        state.receive_page(2, Ok(page(2, &["7"])));
        let ids: Vec<_> = state
            .posts
            .iter()
            .map(|item| item.post.remote_id.as_str())
            .collect();
        assert_eq!(ids, ["90", "30", "7"]);
        assert_eq!(state.scroll, 210.);
        assert_eq!(state.begin_page(), None);
    }

    #[test]
    fn duplicate_provider_posts_do_not_make_duplicate_tiles_inside_or_across_pages() {
        let mut state = State::new("site".into(), "3".into());
        state.begin_page();
        state.receive_page(1, Ok(page(1, &["90", "90"])));
        state.begin_page();
        state.receive_page(2, Ok(page(2, &["90", "7", "7"])));
        let ids: Vec<_> = state
            .posts
            .iter()
            .map(|item| item.post.remote_id.as_str())
            .collect();
        assert_eq!(ids, ["90", "7"]);
    }

    #[test]
    fn window_bar_links_stay_clear_of_the_window_buttons() {
        for width in [390., 1024.] {
            let frame = rect(dvec2(0., 0.), width, 744.);
            let [back, subscribe] = bar_links(frame, 60., 80.);
            assert!(subscribe.pos.x + subscribe.size.x <= width - 124.);
            assert!(back.pos.x + back.size.x < subscribe.pos.x);
            assert!(back.pos.x >= 0.);
        }
    }

    #[test]
    fn long_titles_pause_at_each_end_and_return() {
        let overflow = 70.;
        let pass = 2.5;
        let cases = [
            (0.1, 0.),
            (0.5, 35.),
            (0.9, 70.),
            (1.1, 70.),
            (1.5, 35.),
            (1.9, 0.),
        ];
        for (progress, expected) in cases {
            assert!((marquee_offset(progress * pass, overflow) - expected).abs() < 0.01);
        }
    }

    #[test]
    fn grid_keeps_the_same_tile_order_at_phone_and_desktop_widths() {
        for (width, columns) in [(358., 2), (716., 4), (701., 4)] {
            let grid = Grid::new(width, 12);
            assert_eq!(grid.columns, columns);
            let origin = dvec2(16., 40.);
            assert_eq!(grid.tile(origin, 0).pos, origin);
            assert_eq!(grid.tile(origin, columns).pos, origin + dvec2(0., 228.));
            assert_eq!(grid.visible(228., 448.), columns..2 * columns);
            let right = grid.tile(origin, columns - 1).pos.x + grid.width;
            assert!((right - origin.x - width).abs() < 0.01);
        }
    }
}

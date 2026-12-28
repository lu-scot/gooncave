use super::*;
use detail::scrollbar::{gutter, Track};
use gooncave_core::{ExplorePoolPage, ExplorePoolPost};
use makepad_widgets::image_cache::ImageBuffer;
use std::{ops::Range, time::Instant};

const GAP: f64 = 8.;
const TILE_IMAGE: f64 = 220.;
const TILE_HEIGHT: f64 = 226.;
const MIN_TILE_WIDTH: f64 = 160.;
const HEADER_HEIGHT: f64 = 68.8;
const BUTTON: f64 = 40.;
const INK: u32 = 0xffffffff;
const MUTED: u32 = 0xa6a6a6ff;
const TONAL: u32 = 0x2e2e2eff;
const AMBER: u32 = 0xffc87cff;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app) enum Action {
    Back,
    Sidebar(usize),
    Open(usize),
    LoadMore(usize),
    ToggleSubscription,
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
        let next = self.next_page();
        let footer_height = if next.is_some() && (self.page != 0 || self.error.is_some()) {
            48.
        } else {
            0.
        };
        let mut layout = |width| {
            let error = self.error.as_deref().map(|message| {
                chrome::notice_lines(message, width, |s| tags::measure(cx, &mut g.info_value, s))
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
        let visible = grid.visible(frame.pos.y - grid_y, frame.pos.y + frame.size.y - grid_y);
        let mut requests = Vec::new();

        g.surface.color = Vec4f::from_u32(0x000000ff);
        g.surface.draw_abs(cx, frame);
        cx.begin_turtle(
            Walk {
                abs_pos: Some(frame.pos),
                width: Size::Fixed(frame.size.x.max(1.)),
                height: Size::Fixed(frame.size.y.max(1.)),
                ..Default::default()
            },
            Layout::default(),
        );
        if let Some(lines) = error {
            g.info_value.color = Vec4f::from_u32(0xff6d6dff);
            for (index, line) in lines.into_iter().enumerate() {
                g.info_value.draw_abs(
                    cx,
                    dvec2(left, top + HEADER_HEIGHT - self.scroll + 20. * index as f64),
                    line,
                );
            }
            g.info_value.color = Vec4f::from_u32(MUTED);
        }

        for index in visible.clone() {
            let item = &self.posts[index];
            let bounds = grid.tile(dvec2(left, grid_y), index);
            self.targets.push((bounds, Action::Open(index)));
            let url = item
                .post
                .preview_url
                .as_ref()
                .or(item.post.sample_url.as_ref());
            let color = g.explore_menu_row.color;
            g.explore_menu_row.color = Vec4f::from_u32(0x0d0d0dff);
            g.explore_menu_row.draw_abs(cx, bounds);
            g.explore_menu_row.color = color;
            if let Some(texture) = self.images.get(&index) {
                g.picture.border_radius = 3.;
                let image = rect(
                    bounds.pos + dvec2(0., (TILE_HEIGHT - TILE_IMAGE) / 2.),
                    bounds.size.x,
                    TILE_IMAGE,
                );
                draw_thumbnail(cx, &mut g.picture, texture, image);
            } else {
                if let Some(url) = url.filter(|_| !self.failed.contains(&index)) {
                    if self.pending_images.len() < worker::EXPLORE_THUMB_LIMIT
                        && self.pending_images.insert(index)
                    {
                        requests.push((index, url.clone()));
                    }
                } else {
                    center(cx, &mut g.info_value, bounds, "no preview", MUTED);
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
                g.capsule.color = Vec4f::from_u32(TONAL);
                g.capsule.draw_abs(cx, footer);
                self.targets.push((footer, Action::LoadMore(page)));
                center(cx, &mut g.empty_label, footer, label, INK);
            }
        }

        let head_y = top - self.scroll;
        self.draw_header(
            g,
            cx,
            rect(dvec2(left, head_y), width, BUTTON),
            wide,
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
        back_label: &str,
        subscribed: Option<bool>,
        pending: bool,
    ) {
        let subscription = if subscribed == Some(true) {
            "Subscribed"
        } else {
            "Subscribe"
        };
        let measure_button = |cx: &mut Cx2d, font: &mut DrawText, label: &str| {
            if wide {
                tags::measure(cx, font, label) + 46.
            } else {
                BUTTON
            }
        };
        let left_width = measure_button(cx, &mut g.empty_label, back_label);
        let right_width = measure_button(cx, &mut g.empty_label, subscription);
        let back = rect(bounds.pos, left_width, BUTTON);
        let right = rect(
            bounds.pos + dvec2(bounds.size.x - right_width, 0.),
            right_width,
            BUTTON,
        );
        g.capsule.color = Vec4f::from_u32(TONAL);
        g.capsule.draw_abs(cx, back);
        chrome::glyph(cx, &mut g.back_icon, back.pos + dvec2(12., 12.), 16., INK);
        self.targets.push((back, Action::Back));
        g.capsule.color = Vec4f::from_u32(if subscribed == Some(true) {
            AMBER
        } else {
            TONAL
        });
        g.capsule.draw_abs(cx, right);
        let ink = if subscribed == Some(true) {
            0x634000ff
        } else if subscribed.is_none() || pending {
            MUTED
        } else {
            INK
        };
        chrome::glyph(cx, &mut g.rss_icon, right.pos + dvec2(12., 12.), 16., ink);
        if subscribed.is_some() && !pending {
            self.targets.push((right, Action::ToggleSubscription));
        }
        if wide {
            g.empty_label.color = Vec4f::from_u32(INK);
            g.empty_label
                .draw_abs(cx, back.pos + dvec2(34., 12.), back_label);
            g.empty_label.color = Vec4f::from_u32(ink);
            g.empty_label
                .draw_abs(cx, right.pos + dvec2(34., 12.), subscription);
        }

        let pos = bounds.pos + dvec2(left_width + 12., 0.);
        let title_width = (right.pos.x - pos.x - 12.).max(1.);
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
            g.info_title.color = Vec4f::from_u32(INK);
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
                INK,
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
                MUTED,
            );
        } else if self.pending_page.is_some() {
            line(
                cx,
                &mut g.info_value,
                pos + dvec2(0., 32.),
                title_width,
                "Loading…",
                MUTED,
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
        bounds.pos + dvec2((bounds.size.x - width) / 2., (bounds.size.y - 20.) / 2.),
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
            assert_eq!(grid.tile(origin, columns).pos, origin + dvec2(0., 234.));
            assert_eq!(grid.visible(234., 460.), columns..2 * columns);
            let right = grid.tile(origin, columns - 1).pos.x + grid.width;
            assert!((right - origin.x - width).abs() < 0.01);
        }
    }
}

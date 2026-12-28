use crate::appearance::{Page, Quick};
pub(super) mod bar;
mod empty;
mod focus;
mod gesture;
mod layer;
pub(super) mod prompt;
mod update_notice;
use super::{imports::Notice, Gallery, Order, Query, Request};
use makepad_widgets::*;

pub(super) const WIDE: f64 = 1024.;

#[derive(Default)]
pub(super) struct Chrome {
    pub filters: bool,
    actions: LibraryActions,
    pub(super) notice: Option<(Rect, Option<Rect>)>,
    focus: Option<focus::Target>,
    touch: bool,
    motion: gesture::Motion,
    pub sync_tags: bool,
    pub has_text: bool,
    chips: Vec<Chip>,
    empty: Vec<(Rect, empty::Action)>,
    pub(super) wave_frame: NextFrame,
    wave_start: Option<std::time::Instant>,
    last_scroll: f64,
    hidden: bool,
    header_end: f64,
    pub trash: bool,
    pub drawer: bool,
    pub settings: bool,
    pub update: bool,
    pub(super) settings_root_notice: bool,
    update_banner: Option<Rect>,
    update_targets: Option<(Rect, Rect)>,
    pub add: bool,
    pub reset: bool,
}

fn rect(pos: Vec2d, w: f64, h: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(w, h),
    }
}

pub(super) fn viewport(frame: Rect) -> Rect {
    let (left, top, right) = if frame.size.x >= WIDE {
        (280., 132., 28.)
    } else if frame.size.x >= 768. {
        (28., 120., 28.)
    } else {
        (16., 124., 16.)
    };
    rect(
        frame.pos + dvec2(left, top),
        frame.size.x - left - right,
        frame.size.y - top,
    )
}

pub(super) fn menu_width(width: f64) -> f64 {
    if width >= WIDE {
        248.
    } else {
        256f64.min(width * 0.75)
    }
}

pub(super) fn menu_row(frame: Rect, index: usize) -> Rect {
    let h = if frame.size.x >= WIDE { 44. } else { 52. };
    let y = if index == 4 {
        frame.size.y - h - 16.
    } else {
        76. + (h + 2.) * index as f64
    };
    rect(frame.pos + dvec2(12., y), menu_width(frame.size.x) - 25., h)
}

impl Chrome {
    pub(super) fn dismiss_requested(&self, event: &Event) -> bool {
        (self.filters || self.drawer) && super::dismiss_requested(event)
    }

    pub(super) fn scroll_page(&mut self, frame: Rect, grid: &mut Rect, scroll: f64) -> f64 {
        if scroll < 24. || frame.size.x >= WIDE {
            self.last_scroll = scroll;
            self.hidden = false;
        } else if (scroll - self.last_scroll).abs() >= 8. {
            self.hidden = scroll > self.last_scroll;
            self.last_scroll = scroll;
        }
        let title_top = (viewport(frame).pos.y - frame.pos.y - 112. - scroll).max(0.);
        self.header_end = frame.pos.y + if self.hidden { 0. } else { title_top + 44. };
        for chip in &mut self.chips {
            chip.bounds.pos.y -= scroll;
        }
        let shift = scroll.min(grid.pos.y - frame.pos.y);
        if let Some(banner) = &mut self.update_banner {
            banner.pos.y -= shift;
        }
        grid.pos.y -= shift;
        grid.size.y = (frame.pos.y + frame.size.y - grid.pos.y).max(0.);
        scroll - shift
    }

    pub(super) fn covers_header(&self, abs: Vec2d) -> bool {
        !self.hidden && abs.y < self.header_end
    }

    pub(super) fn page(&mut self, mut frame: Rect) -> Rect {
        if frame.size.x >= WIDE && self.drawer {
            self.close_overlay(false);
        }
        if frame.size.x < WIDE {
            frame.pos.x += menu_width(frame.size.x) * self.drawer_progress();
        }
        frame
    }

    pub(super) fn blocks_press(&self, frame: Rect, abs: Vec2d) -> bool {
        let button = lens(frame);
        self.drawer
            || self.filters
            || button.contains(abs)
            || self.actions.shortcut().is_some() && shortcut_rect(button).contains(abs)
    }
}

pub(super) fn lens(frame: Rect) -> Rect {
    let edge = if frame.size.x >= WIDE { 24. } else { 20. };
    rect(
        frame.pos + frame.size - dvec2(edge + 62., edge + 62.),
        62.,
        62.,
    )
}

pub(super) fn glyph(cx: &mut Cx2d, icon: &mut DrawSvg, pos: Vec2d, size: f64, color: u32) {
    // Lucide icons share a 24-unit viewBox. DrawSvg normally crops to the path.
    if icon.svg_size().is_none() {
        icon.measure(cx, Walk::default());
        icon.content_bounds = (0., 0., 24., 24.);
        icon.content_size = dvec2(24., 24.);
    }
    icon.color = Vec4f::from_u32(color);
    icon.draw_abs(cx, rect(pos, size, size));
}

fn shortcut_rect(button: Rect) -> Rect {
    rect(button.pos + dvec2(-52., 9.), 44., 44.)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum LibraryAction {
    Add,
    Sync,
    Folder,
}

#[derive(Clone, Copy)]
struct LibraryActions {
    chosen: Quick,
    sites: bool,
}

impl Default for LibraryActions {
    fn default() -> Self {
        Self {
            chosen: crate::appearance::Appearance::default().action(Page::Gallery),
            sites: false,
        }
    }
}

impl LibraryActions {
    fn shortcut(self) -> Option<LibraryAction> {
        match self.chosen {
            Quick::Sync if self.sites => Some(LibraryAction::Sync),
            Quick::Add => Some(LibraryAction::Add),
            _ => None,
        }
    }

    fn panel(self) -> impl Iterator<Item = LibraryAction> {
        [
            self.sites.then_some(LibraryAction::Sync),
            Some(LibraryAction::Add),
            (!cfg!(any(target_os = "android", target_os = "ios"))).then_some(LibraryAction::Folder),
        ]
        .into_iter()
        .flatten()
        .filter(move |a| Some(*a) != self.shortcut())
    }
}

pub(super) struct Panel {
    pub input: Rect,
    bounds: Rect,
    wide: bool,
    actions: Vec<(LibraryAction, Rect)>,
    extra_height: f64,
}

impl Panel {
    fn new(frame: Rect, available: LibraryActions) -> Self {
        let wide = frame.size.x >= WIDE;
        let edge = if wide { 24. } else { 0. };
        let width = if wide { 540. } else { frame.size.x };
        let step = if wide { 75.5 } else { 83.5 };
        let h = if wide { 44. } else { 52. };
        let mut actions = Vec::new();
        let mut x = 0.;
        let mut extra_height = 0.;
        for action in available.panel() {
            let w = match action {
                LibraryAction::Sync => 152.,
                LibraryAction::Add => 114.,
                LibraryAction::Folder => 128.,
            };
            if x > 0. && x + w > width - 32. {
                x = 0.;
                extra_height += h - 8. + 6.;
            }
            actions.push((action, rect(dvec2(x, extra_height), w, h - 8.)));
            x += w + 6.;
        }
        let height = if wide { 326. } else { 369. } + extra_height
            - if actions.is_empty() { step } else { 0. };
        let bounds = rect(
            frame.pos + frame.size - dvec2(width + edge, height + edge),
            width,
            height,
        );
        let input = rect(
            bounds.pos + dvec2(16., height - h - 12.),
            (width - 32.).max(0.),
            h,
        );
        Self {
            bounds,
            input,
            wide,
            actions,
            extra_height,
        }
    }

    fn buttons(&self) -> impl Iterator<Item = (LibraryAction, Rect)> + '_ {
        let start = self.row(3).pos;
        self.actions.iter().map(move |&(action, mut r)| {
            r.pos += start;
            (action, r)
        })
    }

    pub(super) fn clear(&self) -> Rect {
        rect(
            self.input.pos + dvec2(self.input.size.x - 46., (self.input.size.y - 40.) * 0.5),
            40.,
            40.,
        )
    }

    pub(super) fn editor(&self, has_text: bool) -> Rect {
        let mut r = self.input;
        if has_text {
            r.size.x = (r.size.x - 48.).max(0.);
        }
        r
    }

    fn row(&self, n: usize) -> Rect {
        let step = self.input.size.y + 31.5;
        rect(
            self.input.pos
                - dvec2(
                    0.,
                    step * n as f64 + if n == 3 { self.extra_height } else { 0. },
                ),
            if n == 3 { 128. } else { self.input.size.x },
            self.input.size.y - 8.,
        )
    }

    fn segment(&self, row: usize, i: usize, count: usize) -> Rect {
        let r = self.row(row);
        let step = (r.size.x + 2.) / count as f64;
        rect(r.pos + dvec2(step * i as f64, 0.), step - 2., r.size.y)
    }

    fn change(&self, abs: Vec2d, query: &mut Query, stars: bool) {
        for (i, flag) in [&mut query.photos, &mut query.videos, &mut query.downloaded]
            .into_iter()
            .enumerate()
        {
            if self.segment(2, i, 3).contains(abs) {
                *flag = !*flag;
                return;
            }
        }
        let count = if stars { 4 } else { 3 };
        for i in 0..count {
            if self.segment(1, i, count).contains(abs) {
                query.order = match i {
                    1 => Order::Oldest,
                    2 => Order::random(),
                    3 => Order::Stars,
                    _ => Order::Newest,
                };
                return;
            }
        }
    }

    fn reset(&self) -> Rect {
        let row = self.row(if self.actions.is_empty() { 2 } else { 3 });
        rect(
            dvec2(self.input.pos.x + self.input.size.x - 106., row.pos.y - 32.),
            106.,
            32.,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Filter {
    Term(usize),
    Media,
    Sites,
    Unread,
    Downloaded,
    Order,
    All,
}

impl Filter {
    fn remove(self, query: &mut Query) {
        match self {
            Self::Term(index) => {
                query.tags = query
                    .terms()
                    .enumerate()
                    .filter_map(|(i, t)| (i != index).then_some(t))
                    .collect::<Vec<_>>()
                    .join(" ")
            }
            Self::Sites | Self::Unread => unreachable!("Explore filter in Library"),
            Self::Media => {
                query.photos = true;
                query.videos = true;
            }
            Self::Downloaded => query.downloaded = false,
            Self::Order => query.order = Order::Newest,
            Self::All => *query = Query::default(),
        }
    }
}

struct Chip {
    bounds: Rect,
    label: String,
    filter: Option<Filter>,
}

impl Chip {
    fn removal(&self, abs: Vec2d) -> Option<Filter> {
        self.filter
            .filter(|f| *f == Filter::All || abs.x >= self.bounds.pos.x + self.bounds.size.x - 32.)
    }
}

fn filters(query: &Query) -> impl Iterator<Item = (&str, Option<Filter>)> {
    let media = match (query.photos, query.videos) {
        (true, true) => None,
        (true, false) => Some("Photos only"),
        (false, true) => Some("Videos only"),
        (false, false) => Some("No photos or videos"),
    };
    let order = match query.order {
        Order::Newest => "Order: Newest",
        Order::Oldest => "Order: Oldest",
        Order::Stars => "Order: Most stars",
        Order::Random(_) => "Order: Random",
    };
    query
        .terms()
        .enumerate()
        .map(|(i, t)| (t, Some(Filter::Term(i))))
        .chain(media.map(|label| (label, Some(Filter::Media))))
        .chain(
            query
                .downloaded
                .then_some(("Downloaded only", Some(Filter::Downloaded))),
        )
        .chain([(
            order,
            (query.order != Order::Newest).then_some(Filter::Order),
        )])
}

fn active(query: &Query) -> usize {
    filters(query).filter(|(_, f)| f.is_some()).count()
}

pub(super) fn fit_label(
    label: &str,
    limit: f64,
    mut measure: impl FnMut(&str) -> f64,
) -> (String, f64) {
    let width = measure(label);
    if width <= limit {
        return (label.to_owned(), width);
    }
    let ends: Vec<_> = label.char_indices().map(|(i, _)| i).collect();
    let n = ends.partition_point(|&i| measure(&format!("{}…", &label[..i])) <= limit);
    (format!("{}…", &label[..ends[n.saturating_sub(1)]]), limit)
}

fn explore_filters(state: &super::explore::State) -> Vec<(String, Option<Filter>)> {
    let query = &state.query;
    let terms = Query {
        tags: query.tags.clone(),
        ..Default::default()
    };
    let mut list: Vec<_> = terms
        .terms()
        .enumerate()
        .map(|(i, t)| (t.to_owned(), Some(Filter::Term(i))))
        .collect();
    if state.history() && query.window != crate::explore::Window::All {
        list.push((
            super::explore::panel::history_label(query.window).into(),
            Some(Filter::Order),
        ));
    }
    if let Some(ids) = &query.site_ids {
        let eligible = state.sites.iter().filter(|site| {
            if state.history() {
                site.enabled
            } else {
                crate::explore::searchable(site, query)
            }
        });
        let total = eligible.clone().count();
        let count = eligible.filter(|site| ids.contains(&site.id)).count();
        if count < total {
            list.push((format!("{count} of {total} sites"), Some(Filter::Sites)));
        }
    }
    if !state.history() && state.unread && !state.tracking_off {
        list.push(("Unread only".into(), Some(Filter::Unread)));
    }
    if !state.history() && !state.subscriptions() {
        list.push((
            super::explore::panel::order_label(query),
            (query.sort != crate::explore::Sort::New).then_some(Filter::Order),
        ));
    }
    if list.iter().filter(|(_, f)| f.is_some()).count() > 1 {
        list.push(("Clear all".into(), Some(Filter::All)));
    }
    list
}

impl Gallery {
    pub(super) fn explore_chip_tap(&mut self, cx: &mut Cx, pos: Vec2d) -> bool {
        let Some(chip) = self.chrome.chips.iter().find(|c| c.bounds.contains(pos)) else {
            return false;
        };
        let Some(filter) = chip.removal(pos) else {
            self.explore_edit();
            return true;
        };
        if matches!(filter, Filter::Unread | Filter::All) {
            self.set_unread(cx, false);
        }
        let s = &mut self.explore;
        match filter {
            Filter::Unread => {}
            Filter::Sites => s.query.site_ids = None,
            Filter::Order if s.history() => s.query.window = crate::explore::Window::All,
            Filter::Order => s.query.sort = crate::explore::Sort::New,
            Filter::Term(_) => {
                let mut terms = Query {
                    tags: std::mem::take(&mut s.query.tags),
                    ..Default::default()
                };
                filter.remove(&mut terms);
                s.query.tags = terms.tags;
            }
            Filter::All => {
                s.query.tags.clear();
                s.query.site_ids = None;
                s.query.sort = crate::explore::Sort::New;
                if s.history() {
                    s.query.window = crate::explore::Window::All;
                }
            }
            Filter::Media | Filter::Downloaded => unreachable!("Library filter in Explore"),
        }
        self.restart_explore(cx);
        true
    }
}

impl Gallery {
    pub(super) fn layout_filters(&mut self, cx: &mut Cx2d, frame: Rect) -> Rect {
        self.surface.color = Vec4f::from_u32(self.palette().page);
        self.surface.draw_abs(cx, frame);
        let mut grid = viewport(self.chrome.page(frame));
        let start = grid.pos - dvec2(0., 52.);
        let mut pos = start;
        self.chrome.chips.clear();
        self.chrome.empty.clear();
        if !self.files.is_empty() {
            self.chrome.wave_start = None;
        }
        let labels;
        let entries: Box<dyn Iterator<Item = (&str, Option<Filter>)> + '_> = if self.explore.open {
            labels = explore_filters(&self.explore);
            Box::new(labels.iter().map(|(text, filter)| (text.as_str(), *filter)))
        } else {
            let clear = (active(&self.query) > 1).then_some(("Clear all", Some(Filter::All)));
            Box::new(filters(&self.query).chain(clear))
        };
        for (text, filter) in entries {
            let padding = match filter {
                Some(Filter::All) => 16.,
                Some(_) => 48.,
                None => 24.,
            };
            let (label, width) = fit_label(text, (grid.size.x - padding).max(0.), |t| {
                self.chip_text
                    .layout(cx, 0., 0., None, false, Align::default(), t)
                    .size_in_lpxs
                    .width as f64
            });
            let width = (width + padding).min(grid.size.x);
            if pos.x > start.x && pos.x + width > start.x + grid.size.x {
                pos.x = start.x;
                pos.y += 42.;
            }
            self.chrome.chips.push(Chip {
                bounds: rect(pos, width, 36.),
                label,
                filter,
            });
            pos.x += width + 6.;
        }
        let extra = if self.chrome.chips.is_empty() {
            -52.
        } else {
            pos.y - start.y
        };
        grid.pos.y += extra;
        grid.size.y -= extra;
        self.chrome.update_banner = None;
        if frame.size.x < WIDE && self.settings.update.notice().is_some() {
            let banner = rect(grid.pos, grid.size.x, update_notice::HEIGHT);
            self.chrome.update_banner = Some(banner);
            grid.pos.y += update_notice::HEIGHT + 8.;
            grid.size.y -= update_notice::HEIGHT + 8.;
        }
        grid
    }

    fn apply_filters(&mut self, cx: &mut Cx, query: Query) {
        if self.query.tags != query.tags {
            self.chrome.sync_tags = true;
            self.completion.dismiss(cx, true);
        }
        if self.query != query {
            self.search(cx, query);
        }
    }

    pub(super) fn main_page(&self) -> bool {
        !self.welcome_open()
            && !self.following.open
            && !self.accounts.open
            && !self.explore.open
            && !self.trash.open
            && self.bulk.adding.is_none()
            && self.detail.is_none()
    }

    fn library_action(&mut self, cx: &mut Cx, action: LibraryAction) {
        match action {
            LibraryAction::Add => {
                self.chrome.filters = false;
                self.chrome.add = true;
            }
            LibraryAction::Sync => self.sync_library_favorites(cx),
            LibraryAction::Folder => self.request(cx, Request::OpenFolder),
        }
    }

    pub(super) fn chrome_tap(&mut self, cx: &mut Cx, frame: Rect, abs: Vec2d) -> bool {
        if self.update_notice_tap(cx, abs) {
            return true;
        }
        if let Some((bounds, retry)) = self.chrome.notice {
            if bounds.contains(abs) {
                if !self.bulk.running
                    && retry.is_some_and(|r| r.contains(abs))
                    && matches!(self.notices.front(), Some(Notice::Retry(..)))
                {
                    if let Some(Notice::Retry(_, batch)) = self.notices.pop_front() {
                        self.chrome.notice = None;
                        if let Some(timer) = self.notice_timer.take() {
                            cx.stop_timer(timer);
                        }
                        self.submit_batch(cx, batch);
                    }
                }
                return true;
            }
        }
        if !self.main_page() && !self.explore.open {
            return false;
        }
        if !self.explore.open && !self.selection.ids.is_empty() && self.selection.bar.tap(cx, abs) {
            return true;
        }
        let wide = frame.size.x >= WIDE;
        if self.chrome.filters {
            let panel = self.chrome.panel(frame);
            if self.chrome.has_text && panel.clear().contains(abs) {
                self.chrome.reset = true;
                return true;
            }
            if self.completion.tap(abs) {
                return true;
            }
            self.completion.dismiss(cx, false);
            if !panel.bounds.contains(abs) || panel.grabber().contains(abs) {
                self.chrome.filters = false;
                return true;
            }
            if let Some((action, _)) = panel.buttons().find(|(_, r)| r.contains(abs)) {
                self.library_action(cx, action);
                return true;
            }
            let mut query = self.query.clone();
            if active(&query) > 0 && panel.reset().contains(abs) {
                query = Query::default();
                self.chrome.sync_tags = true;
                self.completion.dismiss(cx, true);
            } else {
                panel.change(abs, &mut query, self.stars_enabled);
            }
            self.apply_filters(cx, query);
            return true;
        }
        let local = abs - frame.pos;
        let button = lens(frame);
        if self.chrome.drawer || (wide && local.x < 248.) {
            match (0..5).find(|i| menu_row(frame, *i).contains(abs)) {
                Some(4) => self.chrome.settings = true,
                Some(0) if self.explore.open => self.close_explore(cx),
                Some(1) => self.open_explore(cx, None),
                Some(2) => self.open_feed(cx, None, super::explore::Feed::Subscriptions),
                Some(3) => self.open_feed(cx, None, super::explore::Feed::History),
                Some(0) => self.chrome.reset = true,
                Some(_) => unreachable!(),
                None if self.chrome.drawer
                    && local.x < menu_width(frame.size.x)
                    && !rect(dvec2(menu_width(frame.size.x) - 52., 16.), 44., 44.)
                        .contains(local) =>
                {
                    return true
                }
                None => {}
            }
            self.chrome.drawer = false;
            return true;
        }
        if self.chrome.covers_header(abs) {
            if !wide && local.x < 62. {
                self.chrome.drawer = true;
            }
            return true;
        }
        if let Some(chip) = self.chrome.chips.iter().find(|c| c.bounds.contains(abs)) {
            if let Some(filter) = chip.removal(abs) {
                let mut query = self.query.clone();
                filter.remove(&mut query);
                self.apply_filters(cx, query);
            } else {
                self.chrome.filters = true;
            }
            return true;
        }
        if !self.selection.ids.is_empty() {
            return false;
        }
        if button.contains(abs) {
            self.chrome.filters = !self.chrome.filters;
            return true;
        }
        if let Some(action) = self
            .chrome
            .actions
            .shortcut()
            .filter(|_| shortcut_rect(button).contains(abs))
        {
            self.library_action(cx, action);
            return true;
        }
        self.tap_empty(cx, abs)
    }

    pub(super) fn pill(&mut self, cx: &mut Cx2d, bounds: Rect, color: u32) {
        self.capsule.color = Vec4f::from_u32(color);
        self.capsule.draw_abs(cx, bounds);
    }

    pub(super) fn media_badge(&mut self, cx: &mut Cx2d, r: Rect, index: usize) {
        if r.size.y < 32. {
            return;
        }
        let pos = r.pos + dvec2(8., 8.);
        self.pill(cx, rect(pos, 24., 24.), 0x2e2e2e9e);
        let video = matches!(
            gooncave_core::media::detect_kind(std::path::Path::new(&self.files[index].path)),
            Some(gooncave_core::media::MediaKind::Video)
        );
        let icon = if video {
            &mut self.video_icon
        } else {
            &mut self.image_icon
        };
        glyph(cx, icon, pos + dvec2(4., 4.), 16., 0xffffffb3);
    }

    pub(super) fn chrome_draw(&mut self, cx: &mut Cx2d, frame: Rect) {
        self.chrome.actions = LibraryActions {
            chosen: self.welcome.appearance.action(Page::Gallery),
            sites: self.favorites.has_sites,
        };
        let colors = self.palette();
        let wide = frame.size.x >= WIDE;
        let left = self.viewport.pos.x;
        for chip in &self.chrome.chips {
            let r = chip.bounds;
            let clear = chip.filter == Some(Filter::All);
            if !clear {
                self.capsule.color = Vec4f::from_u32(colors.button);
                self.capsule.draw_abs(cx, r);
                if chip.filter.is_some() {
                    glyph(
                        cx,
                        &mut self.close_icon,
                        r.pos + dvec2(r.size.x - 24., 10.),
                        16.,
                        colors.foreground,
                    );
                }
            }
            self.chip_text.color = Vec4f::from_u32(if clear {
                colors.primary
            } else {
                colors.foreground
            });
            self.chip_text.draw_abs(
                cx,
                r.pos + dvec2(if clear { 8. } else { 12. }, 9.),
                &chip.label,
            );
        }
        self.chip_text.color = Vec4f::from_u32(colors.foreground);
        if !self.chrome.hidden {
            let top = self.chrome.header_end - 44.;
            self.surface.color = Vec4f::from_u32(colors.page);
            self.surface.draw_abs(
                cx,
                rect(
                    frame.pos,
                    frame.size.x,
                    self.chrome.header_end - frame.pos.y,
                ),
            );
            if wide {
                glyph(
                    cx,
                    if self.explore.open && self.explore.history() {
                        &mut self.history_icon
                    } else if self.explore.open && self.explore.subscriptions() {
                        &mut self.rss_icon
                    } else if self.explore.open {
                        &mut self.explore_icon
                    } else {
                        &mut self.images_icon
                    },
                    dvec2(left, top + 5.),
                    34.,
                    colors.primary,
                );
            } else {
                glyph(
                    cx,
                    &mut self.panel_icon,
                    dvec2(left + 1., top + 9.),
                    26.,
                    colors.primary,
                );
                self.draw_update_dot(cx, dvec2(left + 20., top + 8.), colors.primary);
            }
            let previous_heading = self.heading.color;
            self.heading.color = Vec4f::from_u32(colors.primary);
            self.heading.draw_abs(
                cx,
                dvec2(left + if wide { 44. } else { 40. }, top - 2.),
                if self.explore.open && self.explore.history() {
                    "History"
                } else if self.explore.open && self.explore.subscriptions() {
                    "Subscriptions"
                } else if self.explore.open {
                    "Explore"
                } else {
                    "Library"
                },
            );
            self.heading.color = previous_heading;
            let count = if self.explore.open {
                (self.explore.history() && !self.explore.tracking_off)
                    .then(|| (self.explore.history_count(), "post"))
                    .filter(|(count, _)| *count > 0)
            } else {
                self.total.map(|n| (n, "item"))
            };
            if let Some((total, kind)) = count {
                let more = self.explore.open && self.explore.more_history();
                let label = format!(
                    "{total}{} {kind}{}",
                    if more { "+" } else { "" },
                    if total == 1 && !more { "" } else { "s" }
                );
                let right = self.viewport.pos.x + self.viewport.size.x
                    - if wide && !self.explore.open { 113. } else { 0. };
                let label_width = self
                    .counter
                    .layout(cx, 0., 0., None, false, Align::default(), &label)
                    .size_in_lpxs
                    .width as f64;
                self.counter.color = Vec4f::from_u32(colors.muted_foreground);
                self.counter.draw_abs(
                    cx,
                    dvec2(
                        right - label_width,
                        if wide && !self.explore.open {
                            frame.pos.y + 12.
                        } else {
                            top + 12.
                        },
                    ),
                    &label,
                );
            }
        }
        if (self.explore.open || self.selection.ids.is_empty())
            && !self.explore.selection.active()
            && !self.chrome.showing_search()
            && !self.explore.editing
            && !(self.explore.history() && self.explore.tracking_off)
        {
            let button = lens(self.chrome.page(frame));
            self.pill(cx, button, colors.primary);
            glyph(
                cx,
                &mut self.search_icon,
                button.pos + dvec2(18., 18.),
                26.,
                colors.primary_foreground,
            );
            let count = if self.explore.open {
                self.chrome
                    .chips
                    .iter()
                    .filter(|c| c.filter.is_some() && c.filter != Some(Filter::All))
                    .count()
            } else {
                active(&self.query)
            };
            if count != 0 {
                let label = count.to_string();
                let width = (12. + 7. * label.len() as f64).max(22.);
                let pos = button.pos + dvec2(button.size.x + 3. - width, -3.);
                self.pill(cx, rect(pos, width, 22.), colors.primary_foreground);
                self.chip_text.color = Vec4f::from_u32(colors.primary);
                self.chip_text.draw_abs(
                    cx,
                    pos + dvec2((width - 7. * label.len() as f64) / 2., 2.),
                    &label,
                );
                self.chip_text.color = Vec4f::from_u32(colors.foreground);
            }
            let shortcut = if self.explore.open {
                self.explore_shortcut()
            } else {
                self.chrome
                    .actions
                    .shortcut()
                    .map(|_| self.chrome.actions.chosen)
            };
            if let Some(shortcut) = shortcut {
                let add = shortcut_rect(button).pos;
                let subscribed = shortcut == Quick::Subscribe
                    && self.search_subscribed(&self.explore.query.tags);
                self.pill(cx, rect(add, 44., 44.), colors.button);
                glyph(
                    cx,
                    match shortcut {
                        Quick::Sync => &mut self.refresh_icon,
                        Quick::Subscribe => &mut self.rss_icon,
                        Quick::Unread if self.explore.unread => &mut self.hidden_icon,
                        Quick::Unread => &mut self.eye_icon,
                        _ => &mut self.add_icon,
                    },
                    add + dvec2(12., 12.),
                    20.,
                    if subscribed || (shortcut == Quick::Sync && self.favorites.busy()) {
                        colors.muted_foreground
                    } else {
                        colors.foreground
                    },
                );
            }
        }
        if !self.explore.open {
            self.draw_selection_bar(cx, frame);
        }
        self.chrome.update_targets = None;
        if let Some(banner) = self.chrome.update_banner {
            let top = self.chrome.header_end.max(frame.pos.y);
            cx.push_clip_rect(rect(
                dvec2(frame.pos.x, top),
                frame.size.x,
                (frame.pos.y + frame.size.y - top).max(0.),
            ));
            self.draw_update_notice(cx, banner, top);
            cx.pop_clip_rect();
        }
        self.draw_navigation(
            cx,
            frame,
            Some(if self.explore.open && self.explore.history() {
                3
            } else if self.explore.open && self.explore.subscriptions() {
                2
            } else {
                usize::from(self.explore.open)
            }),
        );
        if self.chrome.showing_search() {
            self.draw_panel(cx, frame);
        }
        if self.chrome.motion.settled() {
            self.draw_focus(cx, frame);
        }
        self.draw_notice(cx, frame);
    }

    pub(super) fn draw_navigation(&mut self, cx: &mut Cx2d, frame: Rect, selected: Option<usize>) {
        if self.chrome.drawer || self.settings.open || !(self.main_page() || self.explore.open) {
            self.chrome.update_targets = None;
        }
        let colors = self.palette();
        let wide = frame.size.x >= WIDE;
        let progress = self.chrome.drawer_progress();
        if wide || progress > 0. {
            let width = menu_width(frame.size.x);
            let mut menu_frame = frame;
            if !wide {
                menu_frame.pos.x -= (1. - progress) * width;
            }
            let origin = menu_frame.pos;
            if !wide {
                self.surface.color = Vec4f::from_u32((128. * progress).round() as u32);
                self.surface.draw_abs(cx, frame);
            }
            self.surface.color = Vec4f::from_u32(colors.card);
            self.surface.draw_abs(cx, rect(origin, width, frame.size.y));
            self.brand.color = Vec4f::from_u32(colors.primary);
            self.brand
                .draw_abs(cx, origin + dvec2(24., 24.), "GoonCave");
            if let Some(selected) = selected {
                self.pill(cx, menu_row(menu_frame, selected), colors.primary);
            }
            if !wide {
                glyph(
                    cx,
                    &mut self.close_icon,
                    origin + dvec2(width - 40., 28.),
                    20.,
                    colors.foreground,
                );
            }
            for (i, (text, icon)) in [
                ("Library", &mut self.images_icon),
                ("Explore", &mut self.explore_icon),
                ("Subscriptions", &mut self.rss_icon),
                ("History", &mut self.history_icon),
                ("Settings", &mut self.settings_icon),
            ]
            .into_iter()
            .enumerate()
            {
                let row = menu_row(menu_frame, i);
                let y = row.pos.y - origin.y + row.size.y * 0.5 - 22.;
                let color = if Some(i) == selected {
                    colors.primary_foreground
                } else {
                    colors.muted_foreground
                };
                glyph(cx, icon, origin + dvec2(26., y + 12.), 20., color);
                self.nav_text.color = Vec4f::from_u32(color);
                self.nav_text
                    .draw_abs(cx, origin + dvec2(58., y + 11.), text);
            }
            let settings = menu_row(menu_frame, 4);
            self.draw_update_dot(
                cx,
                settings.pos + dvec2(settings.size.x - 22., (settings.size.y - 8.) / 2.),
                if selected == Some(4) {
                    colors.primary_foreground
                } else {
                    colors.primary
                },
            );
            if (self.chrome.settings_root_notice
                || (!self.settings.open && (self.main_page() || self.explore.open)))
                && self.settings.update.notice().is_some()
            {
                let earliest = menu_row(menu_frame, 3).pos.y + menu_row(menu_frame, 3).size.y + 12.;
                let bottom = menu_row(menu_frame, 4).pos.y - 12.;
                let top = bottom - update_notice::HEIGHT;
                if top >= earliest {
                    self.draw_update_notice(
                        cx,
                        rect(
                            dvec2(origin.x + 12., top),
                            width - 24.,
                            update_notice::HEIGHT,
                        ),
                        top,
                    );
                }
            }
        }
    }
    pub(super) fn draw_notice(&mut self, cx: &mut Cx2d, frame: Rect) {
        self.chrome.notice = None;
        let Some(notice) = self.notices.front().or_else(|| self.importing.front()) else {
            return;
        };
        let mobile = frame.size.x <= 600.;
        let left = if mobile { 16. } else { 24. };
        let width = if mobile {
            (frame.size.x - 2. * left).max(1.)
        } else {
            356.
        };
        let obstacle = if self.chrome.showing_search() {
            Panel::new(frame, self.chrome.actions).bounds
        } else {
            lens(frame)
        };
        let floor = if obstacle.pos.x < frame.pos.x + left + width {
            (frame.pos.y + frame.size.y - obstacle.pos.y).min((frame.size.y - 160.).max(0.))
        } else {
            0.
        };
        let colors = self.palette();
        let ink = colors.primary_foreground;
        let previous = (
            self.menu_surface.color,
            self.empty_label.color,
            self.chip_text.color,
        );
        let retry = matches!(notice, Notice::Retry(..));
        let (message, icon) = match notice {
            Notice::Error(s) | Notice::Retry(s, _) => (s, &mut self.failure_icon),
            Notice::Success(s) | Notice::Pool { message: s, .. } => (s, &mut self.success_icon),
            Notice::Pending(s) => (s, &mut self.pending_icon),
        };
        let lines = notice_lines(message, (width - 65.75).max(1.), |text| {
            self.chip_text
                .layout(cx, 0., 0., None, false, Align::default(), text)
                .size_in_lpxs
                .width as f64
        });
        let height = if retry { 54. } else { 26. } + 19.5 * lines.len() as f64;
        let pos = frame.pos + dvec2(left, frame.size.y - height - (floor + 8.).max(16.));
        let bounds = rect(pos, width, height);
        let button = if retry {
            self.menu_surface.color = Vec4f::from_u32(colors.primary);
            self.menu_surface.draw_abs(cx, bounds);
            glyph(cx, icon, pos + dvec2(16.75, 16.75), 16., ink);
            let start = pos + dvec2(46.75, height - 31.);
            let label = "Retry failed";
            self.empty_label.color = Vec4f::from_u32(ink);
            let length = self
                .empty_label
                .layout(cx, 0., 0., None, false, Align::default(), label)
                .size_in_lpxs
                .width as f64;
            self.empty_label.draw_abs(cx, start, label);
            self.surface.color = Vec4f::from_u32(ink);
            self.surface
                .draw_abs(cx, rect(start + dvec2(0., 16.), length, 1.));
            Some(rect(start - dvec2(8., 7.), length + 16., 36.))
        } else {
            self.capsule.color = Vec4f::from_u32(colors.primary);
            self.capsule.draw_abs(cx, bounds);
            glyph(cx, icon, pos + dvec2(13.75, height / 2. - 8.), 16., ink);
            None
        };
        self.chrome.notice = Some((bounds, button));
        self.chip_text.color = Vec4f::from_u32(ink);
        for (i, line) in lines.iter().enumerate() {
            self.chip_text.draw_abs(
                cx,
                pos + dvec2(44.75, 13. + 19.5 * i as f64)
                    + if retry { dvec2(2., 2.) } else { dvec2(0., 0.) },
                line,
            );
        }
        (
            self.menu_surface.color,
            self.empty_label.color,
            self.chip_text.color,
        ) = previous;
    }

    fn draw_panel(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let panel = self.chrome.panel(frame);
        let mut bg = panel.bounds;
        if !panel.wide {
            self.surface.color =
                Vec4f::from_u32((128. * self.chrome.search_progress()).round() as u32);
            self.surface.draw_abs(cx, frame);
            bg.size.y += 28.;
        }
        self.sheet.color = Vec4f::from_u32(colors.card);
        self.sheet.draw_abs(cx, bg);
        self.counter.color = Vec4f::from_u32(colors.muted_foreground);
        if !panel.wide {
            self.pill(
                cx,
                rect(bg.pos + dvec2(bg.size.x / 2. - 18., 9.), 36., 4.),
                colors.button_hover,
            );
        }
        for (i, label) in ["Search", "Order by", "Show", "Actions"].iter().enumerate() {
            if i == 3 && panel.actions.is_empty() {
                continue;
            }
            let row = panel.row(i);
            self.counter.draw_abs(cx, row.pos - dvec2(0., 24.), label);
        }
        let count = active(&self.query);
        if count > 0 {
            self.chip_text.color = Vec4f::from_u32(colors.primary);
            self.chip_text.draw_abs(
                cx,
                panel.reset().pos + dvec2(6., 6.),
                &format!("Reset all ({count})"),
            );
        }
        self.chip_text.color = Vec4f::from_u32(colors.foreground);
        for (action, r) in panel.buttons() {
            self.pill(cx, r, colors.button);
            let busy = action == LibraryAction::Sync && self.favorites.busy();
            let ink = if busy {
                colors.muted_foreground
            } else {
                colors.foreground
            };
            let (icon, label) = match action {
                LibraryAction::Folder => (&mut self.folder_icon, "Open folder"),
                LibraryAction::Add => (&mut self.add_icon, "Add files"),
                LibraryAction::Sync => (
                    &mut self.refresh_icon,
                    if busy { "Syncing…" } else { "Sync favorites" },
                ),
            };
            glyph(cx, icon, r.pos + dvec2(15., r.size.y / 2. - 8.), 16., ink);
            self.chip_text.color = Vec4f::from_u32(ink);
            self.chip_text
                .draw_abs(cx, r.pos + dvec2(39., r.size.y / 2. - 9.), label);
        }
        self.chip_text.color = Vec4f::from_u32(colors.foreground);
        for (row, labels) in [
            (2, &["Photos", "Videos", "Downloaded"][..]),
            (
                1,
                &["Newest", "Oldest", "Random", "Most stars"]
                    [..if self.stars_enabled { 4 } else { 3 }],
            ),
        ] {
            for (i, label) in labels.iter().enumerate() {
                let r = panel.segment(row, i, labels.len());
                let selected = if row == 2 {
                    [self.query.photos, self.query.videos, self.query.downloaded][i]
                } else {
                    self.query.order.index() == i
                };
                let color = if selected {
                    colors.primary
                } else {
                    colors.button
                };
                let shape = if i == 0 {
                    &mut self.first_segment
                } else if i + 1 == labels.len() {
                    &mut self.last_segment
                } else {
                    &mut self.segment
                };
                shape.color = Vec4f::from_u32(color);
                shape.draw_abs(cx, r);
                self.chip_text.color = Vec4f::from_u32(if selected {
                    colors.primary_foreground
                } else {
                    colors.foreground
                });
                self.chip_text.draw_walk(
                    cx,
                    Walk {
                        abs_pos: Some(r.pos + dvec2(0., r.size.y / 2. - 8.)),
                        width: Size::Fixed(r.size.x),
                        height: Size::Fixed(r.size.y),
                        ..Default::default()
                    },
                    Align { x: 0.5, y: 0. },
                    label,
                );
            }
        }
        self.chip_text.color = Vec4f::from_u32(colors.foreground);
        self.pill(cx, panel.input, colors.button);
        if self.chrome.has_text {
            glyph(
                cx,
                &mut self.close_icon,
                panel.clear().pos + dvec2(12., 12.),
                16.,
                colors.muted_foreground,
            );
        }
        self.draw_completions(cx, frame, panel.input, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terms_keep_operators_and_removing_a_chip_preserves_unrelated_filters() {
        let mut query = Query {
            tags: "a,~b a  -a,~b".into(),
            photos: false,
            downloaded: true,
            order: Order::Oldest,
            ..Query::default()
        };
        assert_eq!(active(&query), 6);
        assert_eq!(
            filters(&query).map(|p| p.0).collect::<Vec<_>>(),
            [
                "a",
                "~b",
                "-a",
                "Videos only",
                "Downloaded only",
                "Order: Oldest"
            ]
        );
        Filter::Term(0).remove(&mut query);
        assert_eq!(query.tags, "~b -a");
        Filter::Media.remove(&mut query);
        assert!(query.photos && query.videos && query.downloaded);
        Filter::Order.remove(&mut query);
        assert_eq!(query.order, Order::Newest);
        assert_eq!(active(&query), 3);
        Filter::All.remove(&mut query);
        assert_eq!(query, Query::default());
        assert_eq!(active(&query), 0);
    }

    #[test]
    fn truncated_labels_preserve_utf8_and_the_remove_target() {
        let (label, width) = fit_label("画面写真", 3., |s| s.chars().count() as f64);
        assert_eq!(label, "画面…");
        let chip = Chip {
            label,
            bounds: rect(dvec2(16., 72.), width + 48., 36.),
            filter: Some(Filter::Term(2)),
        };
        assert_eq!(chip.removal(dvec2(18., 84.)), None);
        assert_eq!(chip.removal(dvec2(61., 84.)), Some(Filter::Term(2)));
    }

    #[test]
    fn scroll_reaches_tiles_even_when_filters_are_taller_than_the_window() {
        let mut chrome = Chrome::default();
        let frame = rect(dvec2(0., 0.), 390., 320.);
        for (scroll, hidden, offset) in [
            (0., false, 0.),
            (22., false, 0.),
            (47., true, 0.),
            (44., true, 0.),
            (700., true, 100.),
            (680., false, 80.),
        ] {
            let mut grid = rect(dvec2(16., 600.), 358., -280.);
            assert_eq!(chrome.scroll_page(frame, &mut grid, scroll), offset);
            assert_eq!(chrome.hidden, hidden);
            assert_eq!(grid.pos.y - offset, 600. - scroll);
            assert!(grid.size.y >= 0.);
        }
    }

    #[test]
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    fn library_actions_have_one_reachable_location_across_widths_and_accounts() {
        use LibraryAction::*;
        for (chosen, sites, shortcut, expected) in [
            (Quick::Add, false, Some(Add), vec![Folder]),
            (Quick::Sync, false, None, vec![Add, Folder]),
            (Quick::Sync, true, Some(Sync), vec![Add, Folder]),
            (Quick::Add, true, Some(Add), vec![Sync, Folder]),
            (Quick::None, true, None, vec![Sync, Add, Folder]),
        ] {
            let actions = LibraryActions { chosen, sites };
            assert_eq!(actions.shortcut(), shortcut);
            let chrome = Chrome {
                actions,
                ..Default::default()
            };
            for width in [320., 390., 1024.] {
                let frame = rect(dvec2(0., 0.), width, 768.);
                let panel = Panel::new(frame, actions);
                assert_eq!(
                    panel.buttons().map(|(a, _)| a).collect::<Vec<_>>(),
                    expected
                );
                assert_eq!(
                    chrome.blocks_press(frame, shortcut_rect(lens(frame)).pos + dvec2(22., 22.)),
                    shortcut.is_some()
                );
                for (i, (_, r)) in panel.buttons().enumerate() {
                    assert!(panel.bounds.contains(r.pos));
                    assert!(r.pos.x + r.size.x <= panel.input.pos.x + panel.input.size.x);
                    assert!(r.pos.y + r.size.y <= panel.row(2).pos.y - 24.);
                    assert!(panel
                        .buttons()
                        .take(i)
                        .all(|(_, prev)| prev.pos.x + prev.size.x <= r.pos.x
                            || prev.pos.y + prev.size.y <= r.pos.y));
                }
            }
        }
    }

    #[test]
    fn filter_taps_keep_other_choices_and_skip_the_gap() {
        for (width, height) in [(390., 844.), (1024., 768.)] {
            let panel = Panel::new(rect(dvec2(0., 0.), width, height), Default::default());
            let mut query = Query::default();
            let photos = panel.segment(2, 0, 3);
            panel.change(
                photos.pos + dvec2(photos.size.x + 1., 12.),
                &mut query,
                false,
            );
            assert_eq!(query, Query::default());
            for i in 0..3 {
                let r = panel.segment(2, i, 3);
                panel.change(r.pos + r.size * 0.5, &mut query, false);
            }
            assert!(!query.photos && !query.videos && query.downloaded);
            assert_eq!(active(&query), 2);
            let order = panel.segment(1, 3, 4);
            panel.change(order.pos + order.size * 0.5, &mut query, true);
            assert_eq!(query.order, Order::Stars);
            assert_eq!(active(&query), 3);
            panel.change(order.pos + order.size * 0.5, &mut query, false);
            assert!(matches!(query.order, Order::Random(_)));
            assert!(query.downloaded);
        }
    }

    #[test]
    fn opening_the_drawer_moves_the_page_and_resizing_resets_it() {
        let mut chrome = Chrome {
            drawer: true,
            ..Default::default()
        };
        let phone = rect(dvec2(0., 0.), 320., 640.);
        assert_eq!(chrome.page(phone).pos.x, 240.);
        assert!(chrome.blocks_press(phone, dvec2(301., 300.)));
        assert!(menu_row(phone, 1).contains(dvec2(100., 177.)));
        let desktop = rect(phone.pos, 1024., 768.);
        assert_eq!(chrome.page(desktop), desktop);
        assert_eq!(chrome.page(phone), phone);
        assert!(!chrome.blocks_press(phone, dvec2(301., 300.)));
        assert!(chrome.blocks_press(phone, lens(phone).pos + dvec2(20., 20.)));
    }

    #[test]
    fn original_gallery_bounds_on_each_side_of_the_menu_breakpoint() {
        for (w, h, x, y, width) in [
            (390., 844., 16., 124., 358.),
            (1023., 768., 28., 120., 967.),
            (1024., 768., 280., 132., 716.),
        ] {
            let frame = rect(dvec2(0., 0.), w, h);
            assert_eq!(viewport(frame), rect(dvec2(x, y), width, h - y));
        }
    }
}

pub(super) fn notice_lines(
    mut text: &str,
    width: f64,
    mut measure: impl FnMut(&str) -> f64,
) -> Vec<&str> {
    let mut lines = Vec::new();
    while !text.is_empty() {
        let mut end = 0;
        let mut space = None;
        for (i, c) in text.char_indices() {
            if i > 0 && c.is_whitespace() {
                space = Some(i)
            }
            let next = i + c.len_utf8();
            if i > 0 && measure(&text[..next]) > width {
                end = space.unwrap_or(i);
                break;
            }
            end = next;
        }
        lines.push(&text[..end]);
        text = text[end..].trim_start();
    }
    lines
}

#[test]
fn notice_wraps_long_names_without_splitting_unicode() {
    assert_eq!(
        notice_lines("Added èéêå.png", 5., |s| s.chars().count() as f64),
        ["Added", "èéêå.", "png"]
    );
}

use super::super::*;
use crate::appearance::{Page, Quick};
use crate::explore::{Query, Site, Sort, Window};
use chrono::{Datelike, Days, Months, NaiveDate, Utc};

const WIDTH: f64 = 540.;
const EDGE: f64 = 24.;
const PAD: f64 = 16.;
const LABEL_HEIGHT: f64 = 19.5;
const GAP: f64 = 6.;
const SECTION_GAP: f64 = 14.;
const TIP_TOP: f64 = SECTION_GAP + 16.;
const TIP_BOTTOM: f64 = 12.;

const SORTS: [(Sort, &str); 3] = [
    (Sort::Hot, "Hot"),
    (Sort::Popular, "Score"),
    (Sort::New, "New"),
];
const WINDOWS: [(Window, &str); 5] = [
    (Window::Day, "Day"),
    (Window::Week, "Week"),
    (Window::Month, "Month"),
    (Window::Year, "Year"),
    (Window::All, "All time"),
];

const HISTORY_PERIODS: [(Window, &str); 5] = [
    (Window::Day, "Last day"),
    (Window::Week, "Last week"),
    (Window::Month, "Last month"),
    (Window::Year, "Last year"),
    (Window::All, "All time"),
];

pub(in crate::app) fn history_label(window: Window) -> &'static str {
    HISTORY_PERIODS
        .iter()
        .find(|(value, _)| *value == window)
        .unwrap()
        .1
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app) enum Action {
    Sort(Sort),
    Window(Window),
    Step(i32),
    Site(usize),
    Reset,
    Clear,
    Dismiss,
    Configure,
    Subscribe,
    Unread,
    Help,
}

pub(in crate::app) enum PanelKey {
    FocusField,
    FocusControl,
    Activate(Action),
}

pub(in crate::app) struct Panel {
    bounds: Option<Rect>,
    body: Option<Rect>,
    input: Option<Rect>,
    clear: Option<Rect>,
    handle: Option<Rect>,
    choices: Vec<(Rect, Action)>,
    scroll: f64,
    overflow: f64,
    help: bool,
    focus: Option<Action>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            bounds: None,
            body: None,
            input: None,
            clear: None,
            handle: None,
            choices: Vec::new(),
            scroll: 0.,
            overflow: 0.,
            help: false,
            focus: None,
        }
    }
}

impl Panel {
    pub(in crate::app) fn editor(&self, has_text: bool) -> Option<Rect> {
        self.input.map(|mut input| {
            if has_text {
                input.size.x = (input.size.x - 48.).max(0.);
            }
            input
        })
    }

    pub(in crate::app) fn bounds(&self) -> Rect {
        self.bounds.unwrap_or_default()
    }

    pub(in crate::app) fn tap(&self, point: Vec2d) -> Option<Action> {
        if !self.bounds?.contains(point) || self.handle.is_some_and(|handle| handle.contains(point))
        {
            return Some(Action::Dismiss);
        }
        if self.body.is_some_and(|body| body.contains(point)) {
            return self
                .choices
                .iter()
                .rev()
                .find(|(rect, _)| rect.contains(point))
                .map(|(_, action)| *action);
        }
        if self.clear.is_some_and(|clear| clear.contains(point)) {
            return Some(Action::Clear);
        }
        None
    }

    pub(in crate::app) fn scroll(&mut self, delta: f64) -> bool {
        let next = (self.scroll + delta).clamp(0., self.overflow);
        let moved = next != self.scroll;
        self.scroll = next;
        moved
    }

    pub(in crate::app) fn key(
        &mut self,
        key: KeyCode,
        reverse: bool,
        field: bool,
    ) -> Option<PanelKey> {
        if key == KeyCode::Tab {
            let current = if field {
                None
            } else {
                self.focus
                    .and_then(|focus| self.choices.iter().position(|(_, action)| *action == focus))
            };
            let next = match (current, reverse) {
                (Some(i), true) => i.checked_sub(1),
                (Some(i), false) => Some(i + 1),
                (None, false) => Some(0),
                (None, true) => self.choices.len().checked_sub(1),
            };
            let choice = next.and_then(|i| self.choices.get(i)).or_else(|| {
                if self.input.is_some() {
                    None
                } else if reverse {
                    self.choices.last()
                } else {
                    self.choices.first()
                }
            });
            if let Some((r, action)) = choice.copied() {
                self.focus = Some(action);
                if let Some(body) = self.body {
                    let top = r.pos.y - body.pos.y;
                    let bottom = r.pos.y + r.size.y - body.pos.y - body.size.y;
                    self.scroll(
                        (top.min(0.) + bottom.max(0.)).clamp(-self.overflow, self.overflow),
                    );
                }
                return Some(PanelKey::FocusControl);
            }
            self.focus = None;
            return self.input.map(|_| PanelKey::FocusField);
        }
        if !field
            && matches!(
                key,
                KeyCode::Space | KeyCode::ReturnKey | KeyCode::NumpadEnter
            )
        {
            let action = self
                .focus
                .filter(|focus| self.choices.iter().any(|(_, action)| action == focus))?;
            return Some(PanelKey::Activate(action));
        }
        None
    }

    pub(in crate::app) fn toggle_help(&mut self) {
        self.help = !self.help;
    }
}

fn rect(pos: Vec2d, width: f64, height: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width.max(0.), height.max(0.)),
    }
}

fn clear_rect(input: Rect) -> Rect {
    rect(
        input.pos + dvec2(input.size.x - 46., (input.size.y - 40.) / 2.),
        40.,
        40.,
    )
}

fn anchor(saved: Option<&str>, today: NaiveDate) -> NaiveDate {
    saved
        .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok())
        .unwrap_or(today)
}

fn shift(window: Window, date: NaiveDate, direction: i32) -> Option<NaiveDate> {
    let count = u64::from(direction.unsigned_abs());
    let days = |n| {
        if direction < 0 {
            date.checked_sub_days(Days::new(n))
        } else {
            date.checked_add_days(Days::new(n))
        }
    };
    let months = |n| {
        if direction < 0 {
            date.checked_sub_months(Months::new(n))
        } else {
            date.checked_add_months(Months::new(n))
        }
    };
    match window {
        Window::Day => days(count),
        Window::Week => days(count * 7),
        Window::Month => months(direction.unsigned_abs()),
        Window::Year => months(direction.unsigned_abs().checked_mul(12)?),
        Window::All => None,
    }
}

fn can_advance(window: Window, date: NaiveDate, today: NaiveDate) -> bool {
    if window == Window::Year {
        date.year() < today.year()
    } else {
        shift(window, date, 1).is_some_and(|next| next <= today)
    }
}

pub(in crate::app) fn shift_date(
    window: Window,
    date: Option<&str>,
    direction: i32,
) -> Option<String> {
    let today = Utc::now().date_naive();
    let date = anchor(date, today);
    if !matches!(direction, -1 | 1) || direction > 0 && !can_advance(window, date, today) {
        return None;
    }
    let next = shift(window, date, direction)?;
    if next.year() < 1 || next.year() > 9999 {
        return None;
    }
    Some(next.format("%Y-%m-%d").to_string())
}

pub(in crate::app) fn order_label(query: &Query) -> String {
    let order = SORTS
        .iter()
        .find(|(sort, _)| *sort == query.sort)
        .map_or("New", |(_, label)| *label);
    if query.sort == Sort::Popular {
        let window = WINDOWS
            .iter()
            .find(|(window, _)| *window == query.window)
            .map_or("Day", |(_, label)| *label);
        format!("Order: {order} · {}", window.to_lowercase())
    } else {
        format!("Order: {order}")
    }
}

fn period_label(window: Window, date: NaiveDate) -> String {
    match window {
        Window::Day => date.format("%b %-d, %Y").to_string(),
        Window::Month => date.format("%B %Y").to_string(),
        Window::Year => date.format("%Y").to_string(),
        Window::Week => {
            let monday = date - Days::new(date.weekday().num_days_from_monday() as u64);
            let sunday = monday + Days::new(6);
            format!(
                "{} – {}",
                monday.format("%b %-d"),
                sunday.format("%b %-d, %Y")
            )
        }
        Window::All => "All time".into(),
    }
}

#[derive(Clone, Copy)]
enum Face {
    Pill,
    First,
    Segment,
    Last,
    Plain,
}

struct Control {
    bounds: Rect,
    text: String,
    action: Option<Action>,
    face: Face,
    selected: bool,
    muted: bool,
    subscription: bool,
}

impl Control {
    fn new(bounds: Rect, text: impl Into<String>, action: Option<Action>, face: Face) -> Self {
        Self {
            bounds,
            text: text.into(),
            action,
            face,
            selected: false,
            muted: false,
            subscription: false,
        }
    }
}

struct Scene {
    labels: Vec<(Vec2d, String)>,
    choices: Vec<Control>,
    body_height: f64,
}

fn blacklist_tip_ready(enabled: Option<bool>, blocked: &HashSet<String>, query: &str) -> bool {
    match enabled {
        None => false,
        Some(false) => true,
        Some(true) => {
            let blocked: Vec<_> = blocked.iter().cloned().collect();
            let empty = crate::query::effective_blacklist(&blocked, query)
                .next()
                .is_none();
            empty
        }
    }
}

fn inside_width(text: &str, width: f64, mut measure: impl FnMut(&str) -> f64) -> String {
    if measure(text) <= width {
        return text.into();
    }
    let suffix = "…";
    let available = (width - measure(suffix)).max(0.);
    let end = text
        .char_indices()
        .map(|(i, _)| i)
        .take_while(|i| measure(&text[..*i]) <= available)
        .last()
        .unwrap_or(0);
    format!("{}{suffix}", &text[..end])
}

fn section(labels: &mut Vec<(Vec2d, String)>, y: &mut f64, title: &str) {
    labels.push((dvec2(0., *y), title.into()));
    *y += LABEL_HEIGHT + GAP;
}

fn group<T: Copy + PartialEq>(
    choices: &mut Vec<Control>,
    bounds: Rect,
    options: &[(T, &str)],
    current: T,
    action: impl Fn(T) -> Action,
    with_help: bool,
) {
    let mut x = bounds.pos.x;
    let base = ((bounds.size.x - (options.len() - 1) as f64 * 2.) / options.len() as f64).max(0.);
    for (index, (value, label)) in options.iter().copied().enumerate() {
        let face = if index == 0 {
            Face::First
        } else if index == options.len() - 1 {
            Face::Last
        } else {
            Face::Segment
        };
        // The first button includes a fixed-width help control.
        let width = if with_help && base > 44. {
            base + [-7., 4., 3.][index]
        } else {
            base
        };
        let row = rect(dvec2(x, bounds.pos.y), width, bounds.size.y);
        let mut button = Control::new(row, label, Some(action(value)), face);
        button.selected = value == current;
        choices.push(button);
        if index == 0 && with_help {
            choices.push(Control::new(
                rect(
                    row.pos + dvec2(row.size.x - 25., (row.size.y - 20.) / 2.),
                    20.,
                    20.,
                ),
                "?",
                Some(Action::Help),
                Face::Plain,
            ));
        }
        x += width + 2.;
    }
}

impl Scene {
    fn new(
        query: &Query,
        sites: &[Site],
        draft: &str,
        subscribed: bool,
        unread: bool,
        quick: Quick,
        tracking: bool,
        width: f64,
        height: f64,
        help: bool,
        history: bool,
        subscriptions: bool,
        mut measure: impl FnMut(&str) -> f64,
    ) -> Self {
        let mut labels = Vec::new();
        let mut choices = Vec::new();
        let explore = !history && !subscriptions;
        let sites: Vec<_> = sites
            .iter()
            .enumerate()
            .filter(|(_, site)| {
                if explore {
                    crate::explore::searchable(site, query)
                } else {
                    site.enabled
                }
            })
            .collect();
        let selected = |id: &str| {
            query
                .site_ids
                .as_ref()
                .is_none_or(|ids| ids.iter().any(|entry| entry == id))
        };
        let active_sites = sites.iter().filter(|(_, site)| selected(&site.id)).count();
        let terms: HashSet<_> = draft
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .collect();
        let active = terms.len()
            + usize::from(unread)
            + usize::from(query.sort != Sort::New)
            + usize::from(active_sites < sites.len());
        let mut y = 0.;
        let subscribe_visible = explore && !terms.is_empty() && quick != Quick::Subscribe;
        let unread_visible = !history && tracking && quick != Quick::Unread;
        if subscribe_visible || unread_visible {
            section(&mut labels, &mut y, "Actions");
        }
        let mut left = 0.;
        if subscribe_visible {
            let mut subscribe = Control::new(
                rect(dvec2(0., y), if subscribed { 127. } else { 119. }, height),
                if subscribed {
                    "Subscribed"
                } else {
                    "Subscribe"
                },
                (!subscribed).then_some(Action::Subscribe),
                Face::Pill,
            );
            subscribe.subscription = true;
            subscribe.muted = subscribed;
            left = subscribe.bounds.size.x + GAP;
            choices.push(subscribe);
        }
        if unread_visible {
            let w = 132.;
            if left + w > width {
                left = 0.;
                y += height + GAP;
            }
            let mut toggle = Control::new(
                rect(dvec2(left, y), w, height),
                "Unread only",
                Some(Action::Unread),
                Face::Pill,
            );
            toggle.selected = unread;
            choices.push(toggle);
        }
        if subscribe_visible || unread_visible {
            y += height + SECTION_GAP;
        }
        let reset_y = 0.;
        if explore && active > 0 {
            choices.push(Control::new(
                rect(dvec2(width - 104., reset_y - 4.), 104., LABEL_HEIGHT + 8.),
                format!("Reset all ({active})"),
                Some(Action::Reset),
                Face::Plain,
            ));
        }
        let site_title = if sites.is_empty() {
            "Sites".into()
        } else {
            format!("Sites   {active_sites} of {}", sites.len())
        };
        section(&mut labels, &mut y, &site_title);
        if sites.is_empty() {
            let prefix = "No searchable sites yet.";
            let link = "Configure accounts";
            let left = measure(prefix) + measure(" ");
            labels.push((dvec2(0., y), prefix.into()));
            let inline = left + measure(link) <= width;
            let x = if inline {
                left
            } else {
                y += 20.;
                0.
            };
            let mut configure = Control::new(
                rect(dvec2(x, y), measure(link), 20.),
                link,
                Some(Action::Configure),
                Face::Plain,
            );
            configure.muted = true;
            choices.push(configure);
            y += 20.;
        } else {
            let mut x = 0.;
            for (index, site) in sites {
                let text = inside_width(&site.name, (width - 48.).max(1.), &mut measure);
                let w = (measure(&text) + 48.).min(width);
                if x > 0. && x + w > width {
                    x = 0.;
                    y += height + GAP;
                }
                let mut control = Control::new(
                    rect(dvec2(x, y), w, height),
                    text,
                    Some(Action::Site(index)),
                    Face::Pill,
                );
                control.selected = selected(&site.id);
                choices.push(control);
                x += w + GAP;
            }
            y += height;
        }
        if subscriptions {
            return Self {
                labels,
                choices,
                body_height: y,
            };
        }
        y += SECTION_GAP;
        if history {
            section(&mut labels, &mut y, "Read in");
            group(
                &mut choices,
                rect(dvec2(0., y), width, height),
                &HISTORY_PERIODS,
                query.window,
                Action::Window,
                false,
            );
            return Self {
                labels,
                choices,
                body_height: y + height,
            };
        }
        section(&mut labels, &mut y, "Order by");
        group(
            &mut choices,
            rect(dvec2(0., y), width, height),
            &SORTS,
            query.sort,
            Action::Sort,
            true,
        );
        y += height;
        if help {
            y += GAP;
            let help = "Ranks each site's Hot picks together. Score is compared with other posts from the same site, then older posts lose rank.";
            for line in chrome::notice_lines(help, width, &mut measure) {
                labels.push((dvec2(0., y), line.into()));
                y += 20.;
            }
        }
        if query.sort == Sort::Popular {
            y += GAP;
            group(
                &mut choices,
                rect(dvec2(0., y), width, height),
                &WINDOWS,
                query.window,
                Action::Window,
                false,
            );
            y += height + GAP;
            let today = Utc::now().date_naive();
            let date = anchor(query.date.as_deref(), today);
            let text = period_label(query.window, date);
            if query.window == Window::All {
                choices.push(Control::new(
                    rect(dvec2(0., y), width, height),
                    text,
                    None,
                    Face::Pill,
                ));
            } else {
                let advance = can_advance(query.window, date, today);
                let arrow = 44.;
                choices.push(Control::new(
                    rect(dvec2(0., y), arrow, height),
                    "‹",
                    Some(Action::Step(-1)),
                    Face::First,
                ));
                choices.push(Control::new(
                    rect(dvec2(arrow + 2., y), width - 2. * arrow - 4., height),
                    text,
                    None,
                    Face::Segment,
                ));
                let mut next = Control::new(
                    rect(dvec2(width - arrow, y), arrow, height),
                    "›",
                    advance.then_some(Action::Step(1)),
                    Face::Last,
                );
                next.muted = !advance;
                choices.push(next);
            }
            y += height;
        }
        Self {
            labels,
            choices,
            body_height: y,
        }
    }
}

impl Gallery {
    pub(in crate::app) fn setup_blacklist_tip(&self) -> bool {
        !self.explore.history()
            && !self.explore.subscriptions()
            && blacklist_tip_ready(
                self.setup_hints.explore_blacklist,
                &self.blacklist,
                &self.explore.query.tags,
            )
            && self
                .explore
                .sites
                .iter()
                .any(|site| crate::explore::searchable(site, &self.explore.query))
            && self.setup_tip_visible(setup_hint::Tip::Blacklist)
    }

    pub(in crate::app) fn draw_explore_panel(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let wide = frame.size.x >= chrome::WIDE;
        let edge = if wide { EDGE } else { 0. };
        let width = if wide { WIDTH } else { frame.size.x };
        let input_height = if wide { 44. } else { 52. };
        let grab = if wide { 0. } else { 20. };
        let left = PAD + if wide { 1. } else { 0. };
        let inside = (width - 2. * left).max(0.);
        let has_text = !self.explore.draft.is_empty();
        let history = self.explore.history();
        let subscriptions = self.explore.subscriptions();
        let measure = |cx: &mut Cx2d, font: &mut DrawText, text: &str| {
            font.layout(cx, 0., 0., None, false, Align::default(), text)
                .size_in_lpxs
                .width as f64
        };
        let scene = Scene::new(
            &self.explore.query,
            &self.explore.sites,
            &self.explore.draft,
            !history && !subscriptions && self.search_subscribed(&self.explore.draft),
            self.explore.unread,
            self.welcome.appearance.action(Page::Explore),
            !self.explore.tracking_off,
            inside,
            if wide { 36. } else { 44. },
            self.explore.panel.help,
            history,
            subscriptions,
            |s| measure(cx, &mut self.counter, s),
        );
        let tip = setup_hint::Tip::Blacklist;
        let show_tip = self.setup_blacklist_tip();
        let tip_height = if show_tip {
            self.setup_tip_height(cx, tip, inside)
        } else {
            0.
        };
        let body_height = scene.body_height + if show_tip {
                TIP_TOP + tip_height + TIP_BOTTOM
            } else {
                0.
            };
        let bottom_pad = if wide { 13. } else { 12. };
        let footer = if subscriptions {
            if wide {
                1.
            } else {
                0.
            }
        } else {
            LABEL_HEIGHT + GAP + input_height + bottom_pad
        };
        let fixed = grab + 1. + 12. + SECTION_GAP + footer;
        let room = (frame.size.y - 2. * edge - fixed - 16.).max(0.);
        let visible = room.min(body_height);
        let panel = &mut self.explore.panel;
        panel.overflow = (body_height - visible).max(0.);
        panel.scroll = panel.scroll.min(panel.overflow);
        panel.choices.clear();
        let height = fixed + visible;
        let bounds = rect(
            frame.pos + frame.size - dvec2(width + edge, height + edge),
            width,
            height,
        );
        let body = rect(bounds.pos + dvec2(left, grab + 13.), inside, visible);
        let input = (!subscriptions).then(|| {
            rect(
                bounds.pos + dvec2(left, height - input_height - bottom_pad),
                inside,
                input_height,
            )
        });
        panel.bounds = Some(bounds);
        panel.body = Some(body);
        panel.input = input;
        panel.clear = input.filter(|_| has_text).map(clear_rect);
        panel.handle = (!wide).then(|| rect(bounds.pos, width, grab));
        let origin = body.pos - dvec2(0., panel.scroll);
        for control in &scene.choices {
            if let Some(action) = control.action {
                let mut bounds = control.bounds;
                bounds.pos += origin;
                panel.choices.push((bounds, action));
            }
        }
        let focused = panel.focus;
        let mut surface = bounds;
        if !wide {
            self.surface.color = Vec4f::from_u32(0x00000080);
            self.surface.draw_abs(cx, frame);
            surface.size.y += 28.;
        }
        self.sheet.color = Vec4f::from_u32(colors.outline);
        self.sheet.draw_abs(cx, surface);
        let horizontal_border = if wide { 1. } else { 0. };
        let inset = dvec2(horizontal_border, 1.);
        surface.pos += inset;
        surface.size -= inset * 2.;
        self.sheet.color = Vec4f::from_u32(colors.card);
        self.sheet.draw_abs(cx, surface);
        if !wide {
            self.capsule.color = Vec4f::from_u32(colors.button_hover);
            self.capsule
                .draw_abs(cx, rect(bounds.pos + dvec2(width / 2. - 18., 9.), 36., 4.));
        }
        if visible > 0. {
            cx.begin_turtle(
                Walk {
                    abs_pos: Some(body.pos),
                    width: Size::Fixed(body.size.x),
                    height: Size::Fixed(body.size.y),
                    ..Default::default()
                },
                Layout::default(),
            );
            for (pos, title) in &scene.labels {
                self.counter.color = Vec4f::from_u32(colors.muted_foreground);
                self.counter.draw_abs(cx, origin + *pos, title);
            }
            for control in &scene.choices {
                let mut r = control.bounds;
                r.pos += origin;
                if r.pos.y + r.size.y < body.pos.y || r.pos.y > body.pos.y + body.size.y {
                    continue;
                }
                if control.action == Some(Action::Help) {
                    let circle = rect(r.pos + dvec2(3., 3.), 14., 14.);
                    self.capsule.color = Vec4f::from_u32(colors.primary);
                    self.capsule.draw_abs(cx, circle);
                    self.chip_text.color = Vec4f::from_u32(colors.primary_foreground);
                    let w = measure(cx, &mut self.chip_text, "?");
                    self.chip_text
                        .draw_abs(cx, circle.pos + dvec2((14. - w) / 2., -2.), "?");
                    if focused == control.action {
                        let previous = self.focus_box.color;
                        self.focus_box.color = Vec4f::from_u32(colors.ring);
                        self.focus_box.draw_abs(cx, r);
                        self.focus_box.color = previous;
                    }
                    continue;
                }
                if !matches!(control.face, Face::Plain) {
                    let fill = match control.face {
                        Face::First => &mut self.first_segment,
                        Face::Segment => &mut self.segment,
                        Face::Last => &mut self.last_segment,
                        _ => &mut self.capsule,
                    };
                    fill.color = Vec4f::from_u32(if control.selected {
                        colors.primary
                    } else {
                        colors.button
                    });
                    fill.draw_abs(cx, r);
                }
                let ink = if control.selected {
                    colors.primary_foreground
                } else if control.action == Some(Action::Reset) {
                    colors.primary
                } else if control.muted {
                    colors.muted_foreground
                } else {
                    colors.foreground
                };
                let icon_pos = r.pos + dvec2(14., r.size.y / 2. - 8.);
                if let Some(Action::Site(index)) = control.action {
                    let logo = Self::account_logo_index(&self.explore.sites[index].base_url);
                    self.draw_account_logo_with_ink(
                        cx,
                        logo,
                        rect(icon_pos, 16., 16.),
                        if control.selected {
                            ink
                        } else {
                            colors.muted_foreground
                        },
                    );
                } else if control.action == Some(Action::Unread) {
                    chrome::glyph(
                        cx,
                        if control.selected {
                            &mut self.hidden_icon
                        } else {
                            &mut self.eye_icon
                        },
                        icon_pos,
                        16.,
                        ink,
                    );
                } else if control.subscription {
                    chrome::glyph(cx, &mut self.rss_icon, icon_pos, 16., ink);
                }
                let font = if control.action == Some(Action::Configure) {
                    &mut self.counter
                } else {
                    &mut self.chip_text
                };
                font.color = Vec4f::from_u32(ink);
                let mut text_width = measure(cx, font, &control.text);
                let font_size = font.text_style.font_size;
                if history && matches!(control.action, Some(Action::Window(_))) {
                    let available = (r.size.x - 6.).max(1.);
                    if text_width > available {
                        font.text_style.font_size *= (available / text_width) as f32;
                        text_width = measure(cx, font, &control.text);
                    }
                }
                let x = match control.action {
                    Some(Action::Site(_) | Action::Unread) => 38.,
                    _ if control.subscription => 38.,
                    Some(Action::Sort(Sort::Hot)) => (r.size.x - text_width) / 2. - 10.,
                    Some(Action::Configure) => 0.,
                    _ => (r.size.x - text_width) / 2.,
                };
                let y = if control.action == Some(Action::Configure) {
                    0.
                } else {
                    r.size.y / 2. - 9.
                };
                font.draw_abs(cx, r.pos + dvec2(x, y), &control.text);
                font.text_style.font_size = font_size;
                if control.action.is_some() && focused == control.action {
                    let previous = self.focus_box.color;
                    self.focus_box.color = Vec4f::from_u32(colors.ring);
                    self.focus_box.draw_abs(cx, r);
                    self.focus_box.color = previous;
                }
            }
            if show_tip {
                self.draw_setup_tip(
                    cx,
                    tip,
                    rect(
                        origin + dvec2(0., scene.body_height + TIP_TOP),
                        inside,
                        tip_height,
                    ),
                    body,
                );
            }
            cx.end_turtle();
        }
        let Some(input) = input else { return };
        self.counter.color = Vec4f::from_u32(colors.muted_foreground);
        self.counter
            .draw_abs(cx, input.pos - dvec2(0., LABEL_HEIGHT + GAP), "Search");
        self.capsule.color = Vec4f::from_u32(colors.button);
        self.capsule.draw_abs(cx, input);
        if has_text {
            chrome::glyph(
                cx,
                &mut self.close_icon,
                clear_rect(input).pos + dvec2(12., 12.),
                16.,
                colors.muted_foreground,
            );
        }
        self.draw_completions(cx, frame, input, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blacklist_suggestion_waits_for_settings_and_respects_explicit_search() {
        let blocked = HashSet::from(["wolf".to_owned()]);
        assert!(!blacklist_tip_ready(None, &blocked, "wolf"));
        assert!(blacklist_tip_ready(Some(false), &blocked, ""));
        assert!(!blacklist_tip_ready(Some(true), &blocked, "fox"));
        assert!(blacklist_tip_ready(Some(true), &blocked, "wolf"));
        assert!(blacklist_tip_ready(Some(true), &HashSet::new(), ""));
    }

    #[test]
    fn score_calendar_clamps_months_and_disables_future_periods() {
        let march = NaiveDate::from_ymd_opt(2024, 3, 31).unwrap();
        let feb = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        assert_eq!(shift(Window::Month, march, -1), Some(feb));
        assert_eq!(
            shift(Window::Year, feb, 1),
            NaiveDate::from_ymd_opt(2025, 2, 28)
        );
        assert!(!can_advance(Window::Month, feb, march - Days::new(4)));
        assert!(can_advance(Window::Month, feb, march));
        assert!(!can_advance(Window::Year, feb, march));
        assert_eq!(shift(Window::All, march, -1), None);
        assert!(period_label(Window::Week, feb).contains("Feb 26"));
    }

    #[test]
    fn search_actions_only_move_out_of_the_panel_when_pinned() {
        for (quick, tracking, draft, expected) in [
            (Quick::Unread, true, "fox", vec![Action::Subscribe]),
            (Quick::Subscribe, true, "fox", vec![Action::Unread]),
            (
                Quick::None,
                true,
                "fox",
                vec![Action::Subscribe, Action::Unread],
            ),
            (Quick::None, false, "fox", vec![Action::Subscribe]),
            (Quick::None, false, "", vec![]),
        ] {
            let scene = Scene::new(
                &Query::default(),
                &[],
                draft,
                false,
                false,
                quick,
                tracking,
                240.,
                44.,
                false,
                false,
                false,
                |s| s.len() as f64 * 7.,
            );
            let buttons: Vec<_> = scene
                .choices
                .iter()
                .filter(|c| matches!(c.action, Some(Action::Subscribe | Action::Unread)))
                .collect();
            assert_eq!(
                buttons.iter().filter_map(|c| c.action).collect::<Vec<_>>(),
                expected
            );
            if let [first, second] = buttons.as_slice() {
                assert!(first.bounds.pos.y + first.bounds.size.y <= second.bounds.pos.y);
            }
        }
    }

    #[test]
    fn panel_uses_sites_suited_to_the_query_and_preserves_searcher_indexes() {
        let site = |id: &str, engine: &str, enabled| Site {
            id: id.into(),
            name: id.into(),
            can_favorite: false,
            supports_vote: false,
            account_revision: String::new(),
            base_url: String::new(),
            can_vote: false,
            engine: engine.into(),
            enabled,
        };
        let sites = [
            site("furaffinity", "furaffinity", true),
            site("shimmie", "shimmie", true),
            site("Fixture", "e621", true),
            site("Disabled", "e621", false),
        ];
        let query = Query {
            sort: Sort::Popular,
            window: Window::Month,
            site_ids: Some(vec![]),
            ..Default::default()
        };
        let scene = Scene::new(
            &query,
            &sites,
            "cloud  -rain",
            true,
            false,
            Quick::Unread,
            true,
            358.,
            44.,
            false,
            false,
            false,
            |s| s.len() as f64 * 7.,
        );
        assert!(scene
            .labels
            .iter()
            .any(|(_, label)| label == "Sites   0 of 1"));
        assert!(!scene
            .choices
            .iter()
            .any(|choice| matches!(choice.action, Some(Action::Site(0 | 1 | 3)))));
        let fixture = scene
            .choices
            .iter()
            .find(|c| c.action == Some(Action::Site(2)))
            .unwrap();
        assert!(!fixture.selected);
        assert!(scene
            .choices
            .iter()
            .any(|choice| choice.action == Some(Action::Reset) && choice.text == "Reset all (4)"));
        assert!(scene
            .choices
            .iter()
            .any(|choice| choice.action.is_none() && choice.text == "Subscribed"));
        assert_eq!(order_label(&query), "Order: Score · month");
    }

    #[test]
    fn history_shows_rolling_periods_and_subscriptions_show_only_sites() {
        let site = |id: &str, engine: &str, enabled| Site {
            id: id.into(),
            name: id.into(),
            can_favorite: false,
            supports_vote: false,
            account_revision: String::new(),
            base_url: String::new(),
            can_vote: false,
            engine: engine.into(),
            enabled,
        };
        let sites = [
            site("FurAffinity", "furaffinity", true),
            site("Disabled", "e621", false),
            site("Fixture", "e621", true),
        ];
        let query = Query {
            sort: Sort::Popular,
            window: Window::Month,
            site_ids: Some(vec!["Fixture".into()]),
            ..Default::default()
        };
        for width in [288., 358., 506.] {
            let scene = Scene::new(
                &query,
                &sites,
                "fox -rain",
                true,
                true,
                Quick::Unread,
                true,
                width,
                44.,
                true,
                true,
                false,
                |text| text.len() as f64 * 7.,
            );
            let labels: Vec<_> = scene
                .labels
                .iter()
                .map(|(_, label)| label.as_str())
                .collect();
            assert_eq!(labels, ["Sites   1 of 2", "Read in"]);
            let actions: Vec<_> = scene
                .choices
                .iter()
                .filter_map(|choice| choice.action.map(|action| (action, choice.text.as_str())))
                .collect();
            assert_eq!(
                actions,
                [
                    (Action::Site(0), "FurAffinity"),
                    (Action::Site(2), "Fixture"),
                    (Action::Window(Window::Day), "Last day"),
                    (Action::Window(Window::Week), "Last week"),
                    (Action::Window(Window::Month), "Last month"),
                    (Action::Window(Window::Year), "Last year"),
                    (Action::Window(Window::All), "All time"),
                ],
            );
            assert_eq!(
                scene
                    .choices
                    .iter()
                    .filter(|choice| choice.selected)
                    .filter_map(|choice| choice.action)
                    .collect::<Vec<_>>(),
                [Action::Site(2), Action::Window(Window::Month)],
            );
        }
        let subscriptions = Scene::new(
            &query,
            &sites,
            "fox -rain",
            true,
            true,
            Quick::Unread,
            true,
            358.,
            44.,
            true,
            false,
            true,
            |text| text.len() as f64 * 7.,
        );
        assert_eq!(subscriptions.labels.len(), 1);
        assert_eq!(
            subscriptions
                .choices
                .iter()
                .filter_map(|choice| choice.action)
                .collect::<Vec<_>>(),
            [Action::Site(0), Action::Site(2)],
        );
        assert_eq!(history_label(Window::All), "All time");
    }

    #[test]
    fn taps_follow_the_visible_panel_controls_and_keep_clear_in_the_field() {
        let mut panel = Panel {
            bounds: Some(rect(dvec2(0., 300.), 390., 420.)),
            body: Some(rect(dvec2(16., 332.), 358., 300.)),
            input: Some(rect(dvec2(16., 656.), 358., 52.)),
            handle: Some(rect(dvec2(0., 300.), 390., 20.)),
            choices: vec![
                (rect(dvec2(16., 328.), 110., 44.), Action::Sort(Sort::Hot)),
                (rect(dvec2(100., 336.), 20., 20.), Action::Help),
            ],
            overflow: 120.,
            ..Default::default()
        };
        assert!(matches!(
            panel.key(KeyCode::Tab, true, true),
            Some(PanelKey::FocusControl)
        ));
        assert!(matches!(
            panel.key(KeyCode::ReturnKey, false, false),
            Some(PanelKey::Activate(Action::Help))
        ));
        assert!(matches!(
            panel.key(KeyCode::Tab, false, false),
            Some(PanelKey::FocusField)
        ));
        assert_eq!(panel.tap(dvec2(105., 340.)), Some(Action::Help));
        assert_eq!(panel.tap(dvec2(20., 330.)), None);
        assert_eq!(panel.tap(dvec2(90., 310.)), Some(Action::Dismiss));
        assert_eq!(panel.tap(dvec2(365., 686.)), None);
        panel.clear = panel.input.map(clear_rect);
        assert_eq!(panel.tap(dvec2(365., 686.)), Some(Action::Clear));
        assert_eq!(panel.editor(true).unwrap().size.x, 310.);
        panel.input = None;
        panel.focus = Some(Action::Help);
        assert!(matches!(
            panel.key(KeyCode::Tab, false, false),
            Some(PanelKey::FocusControl)
        ));
        assert_eq!(panel.focus, Some(Action::Sort(Sort::Hot)));
        assert!(panel.scroll(300.));
        assert_eq!(panel.scroll, 120.);
        assert!(!panel.scroll(1.));
    }
}

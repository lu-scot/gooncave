pub(super) mod blacklist;
mod covers;
mod filter;
mod list;
use super::*;
use crate::explore::Site;
use explore::detail::scrollbar as chrome_scrollbar;
use gooncave_core as core;

#[derive(Clone, Debug)]
pub(super) enum Job {
    Load,
    Target(blacklist::Target),
    Add(String),
    Save(Vec<String>),
    Remove(String),
    Restore(String, Vec<String>),
    Artist(String, bool),
    Pool(String, String, String, bool),
}

pub(super) struct Outcome {
    data: core::SubscriptionSettings,
    sites: Vec<Site>,
    undo: Option<Job>,
    added: bool,
    saved: bool,
}

impl Job {
    pub(super) async fn run(self, db: &core::db::Database) -> core::Result<Outcome> {
        let refresh = matches!(self, Self::Load);
        let added = matches!(self, Self::Add(_));
        let saved = matches!(self, Self::Save(_));
        let mut undo = None;
        match self {
            Self::Load => {}
            Self::Target(_) => unreachable!(),
            Self::Add(value) => {
                core::subscribe_search(db, &value).await?;
            }
            Self::Save(values) => core::save_subscription_searches(db, &values).await?,
            Self::Remove(name) => {
                let following = core::remove_subscription_search(db, &name).await?;
                undo = Some(Self::Restore(name, following));
            }
            Self::Restore(name, following) => {
                core::restore_subscription_search(db, &name, &following).await?
            }
            Self::Artist(name, desired) => {
                core::set_subscription_artist(db, &name, desired).await?;
                if !desired {
                    undo = Some(Self::Artist(name, true));
                }
            }
            Self::Pool(site, id, name, desired) => {
                core::set_pool_followed(db, &site, &id, desired).await?;
                if !desired {
                    undo = Some(Self::Pool(site, id, name, true));
                }
            }
        }
        let data = core::subscription_settings(db, refresh).await?;
        let sites = core::explore_sites(db)
            .await?
            .into_iter()
            .filter(|s| s.enabled)
            .collect();
        Ok(Outcome {
            data,
            sites,
            undo,
            added,
            saved,
        })
    }
}

#[derive(Default)]
struct Scrollbar {
    frame: Rect,
    measured: Option<bool>,
    drag_offset: Option<f64>,
}

impl Scrollbar {
    fn gutter(&mut self, frame: Rect) -> f64 {
        if self.frame.size != frame.size {
            self.measured = None;
        }
        self.frame = frame;
        let overflow = if self.measured == Some(true) { 1. } else { 0. };
        chrome_scrollbar::gutter(frame.size.x, frame.size.y, overflow)
    }

    fn measure(&mut self, overflow: f64) -> bool {
        if self.measured.is_some() {
            return false;
        }
        // Measure the full content width once. At the narrowed width a cover may get
        // short enough to fit again, so using that height would toggle the gutter.
        let needed = chrome_scrollbar::gutter(self.frame.size.x, self.frame.size.y, overflow) > 0.;
        self.measured = Some(needed);
        needed
    }

    fn track(&self, overflow: f64, scroll: f64) -> Option<chrome_scrollbar::Track> {
        (self.measured == Some(true))
            .then(|| chrome_scrollbar::Track::new(self.frame, self.frame.size.x, overflow, scroll))
            .flatten()
    }
}

#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    id: usize,
    busy: bool,
    sites: Vec<Site>,
    data: Option<core::SubscriptionSettings>,
    blacklist: bool,
    blocked: Option<crate::query::Blacklist>,
    filter: filter::Filter,
    pub(super) draft: String,
    text: Option<String>,
    help: bool,
    scroll: f64,
    overflow: f64,
    drag: Option<f64>,
    scrollbar: Scrollbar,
    fields: [Option<Rect>; 3],
    actions: Vec<(Rect, Action)>,
    undo: Option<(Timer, Job)>,
    expanded: [bool; 3],
    editing: [bool; 3],
    covers: covers::Covers,
    sync: bool,
    focus: bool,
    pub return_from_pool: bool,
}

#[derive(Clone)]
enum Action {
    Back,
    Help,
    Add,
    Filter,
    ClearFilter,
    AllSites,
    Text,
    Save,
    Undo,
    Expand(usize),
    Edit(usize),
    Search(String),
    OpenPool(String, String, String),
    Write(Job),
}
fn normalized(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
impl State {
    fn can_add(&self, search: &str) -> bool {
        !self.busy && self.text.is_none() && !search.is_empty() && !self.duplicate(search)
    }

    fn after_write(&mut self, cx: &mut Cx, added: bool, saved: bool, undo: Option<Job>) {
        if added {
            self.draft.clear();
            self.sync = true;
        }
        if saved {
            self.text = None;
            self.sync = true;
        }
        if let Some(job) = undo {
            if let Some((timer, _)) = self.undo.take() {
                cx.stop_timer(timer);
            }
            self.undo = Some((cx.start_timeout(4.), job));
        }
    }

    fn duplicate(&self, search: &str) -> bool {
        if self.blacklist {
            return self.already_hidden(search);
        }
        self.data
            .as_ref()
            .is_some_and(|d| d.tags.iter().chain(&d.artists).any(|s| s == search))
    }
    fn scroll_by(&mut self, point: Vec2d, dy: f64) {
        if self.filter.open {
            self.filter.scroll(point, dy);
        } else {
            self.scroll = (self.scroll + dy).clamp(0., self.overflow);
        }
    }
}

impl Gallery {
    pub(super) fn open_following(&mut self, cx: &mut Cx) {
        self.open_list(cx, false);
    }
    fn open_list(&mut self, cx: &mut Cx, blacklist: bool) {
        self.settings.open = false;
        if self.explore.open {
            self.close_explore(cx);
        }
        self.chrome.close_overlay(false);
        self.completion.dismiss(cx, true);
        self.following = State {
            open: true,
            blacklist,
            id: self.following.id,
            sync: true,
            ..Default::default()
        };
        cx.set_key_focus(self.area);
        self.following_job(cx, Job::Load);
    }
    fn following_job(&mut self, cx: &mut Cx, job: Job) {
        if self.following.busy {
            return;
        }
        self.following.busy = true;
        self.following.covers.pending.clear();
        self.following.id = self.following.id.wrapping_add(1);
        self.request(cx, Request::CancelFollowingCovers);
        if self.following.blacklist {
            self.request(cx, Request::EditBlacklist(self.following.id, job));
        } else {
            self.request(cx, Request::Following(self.following.id, job));
        }
        self.area.redraw(cx);
    }
    pub(super) fn following_reply(
        &mut self,
        cx: &mut Cx,
        id: usize,
        result: Result<Outcome, String>,
    ) {
        let s = &mut self.following;
        if s.id != id || !s.open {
            return;
        }
        s.busy = false;
        match result {
            Err(error) => self.notices.push_back(imports::Notice::Error(error)),
            Ok(out) => {
                s.sites = out.sites;
                if !out.data.artist_errors.is_empty() {
                    let names = out
                        .data
                        .artist_errors
                        .iter()
                        .map(|e| e.site_name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.notices.push_back(imports::Notice::Error(format!(
                        "{names} watchlist not synced. Your changes are kept for the next sync."
                    )));
                }
                s.after_write(cx, out.added, out.saved, out.undo);
                s.data = Some(out.data);
                s.scrollbar.measured = None;
            }
        }
        self.area.redraw(cx);
    }
    fn following_action(&mut self, cx: &mut Cx, action: Action) {
        self.completion.dismiss(cx, true);
        let s = &mut self.following;
        if s.busy
            && matches!(
                action,
                Action::Back | Action::Search(_) | Action::OpenPool(..) | Action::Text
            )
        {
            return;
        }
        match action {
            Action::Back if s.filter.open => {
                s.filter.open = false;
                cx.set_key_focus(self.area);
            }
            Action::Back | Action::Search(_) | Action::OpenPool(..) => {
                if let Some((timer, _)) = s.undo.take() {
                    cx.stop_timer(timer);
                }
                s.open = false;
                s.covers.clear();
                self.request(cx, Request::CancelFollowingCovers);
                cx.set_key_focus(self.area);
                match action {
                    Action::Search(name) => self.open_explore(cx, Some(name)),
                    Action::OpenPool(site, id, name) => {
                        self.following.return_from_pool = true;
                        let sites = std::mem::take(&mut self.following.sites);
                        self.open_followed_pool(cx, site, id, name, sites);
                    }
                    _ => self.chrome.settings = true,
                }
            }
            Action::Help => {
                s.help = !s.help;
                s.scrollbar.measured = None;
            }
            Action::Filter => {
                s.filter.open = true;
                s.sync = true;
                cx.set_key_focus(self.area);
            }
            Action::ClearFilter => {
                s.filter.text.clear();
                s.scrollbar.measured = None;
                s.sync = true;
                s.scroll = 0.;
            }
            Action::AllSites => {
                s.filter.hidden.clear();
                s.scrollbar.measured = None;
                s.scroll = 0.;
            }
            Action::Add => {
                let search = normalized(&s.draft);
                if s.can_add(&search) {
                    self.following_job(cx, Job::Add(search));
                }
            }
            Action::Text => {
                if let Some((timer, _)) = s.undo.take() {
                    cx.stop_timer(timer);
                }
                s.scrollbar.measured = None;
                s.editing[0] = false;
                s.text = if s.text.is_some() {
                    None
                } else {
                    s.blocked
                        .as_ref()
                        .map(|b| b.tags.join("\n"))
                        .or_else(|| s.data.as_ref().map(|d| d.tags.join("\n")))
                };
                s.sync = true;
            }
            Action::Save => {
                if let Some(text) = &s.text {
                    let values = text
                        .lines()
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .map(str::to_owned)
                        .collect();
                    self.following_job(cx, Job::Save(values));
                }
            }
            Action::Expand(i) => {
                s.expanded[i] = !s.expanded[i];
                s.scrollbar.measured = None;
            }
            Action::Edit(i) => {
                s.editing[i] = !s.editing[i];
                s.scrollbar.measured = None;
            }
            Action::Undo if !s.busy => {
                if let Some((timer, job)) = s.undo.take() {
                    cx.stop_timer(timer);
                    self.following_job(cx, job);
                }
            }
            Action::Undo => {}
            Action::Write(job) => self.following_job(cx, job),
        }
        self.area.redraw(cx);
    }

    pub(super) fn following_input(&mut self, cx: &mut Cx, event: &Event) {
        if matches!(event, Event::FingerCancel(_) | Event::Pause) {
            self.following.drag = None;
            self.following.scrollbar.drag_offset = None;
        }

        if self
            .following
            .undo
            .as_ref()
            .is_some_and(|(t, _)| t.is_event(event).is_some())
        {
            self.following.undo = None;
            self.area.redraw(cx);
        }
        if dismiss_requested(event) {
            self.following_action(cx, Action::Back);
            return;
        }
        let hit = event.hits(cx, self.area);
        if self.suggestion_gesture(cx, &hit) {
            return;
        }
        if matches!(hit, Hit::FingerDown(_)) {
            self.completion.dismiss(cx, false);
        }
        let s = &mut self.following;
        match hit {
            Hit::FingerScroll(e) => s.scroll_by(e.abs, e.scroll.y),
            Hit::FingerDown(e) => {
                let track = s.scrollbar.track(s.overflow, s.scroll).filter(|track| {
                    !s.filter.open && e.device.is_primary_hit() && track.contains(e.abs)
                });
                if let Some(track) = track {
                    s.scrollbar.drag_offset = track.press(e.abs, &mut s.scroll);
                    s.drag = None;
                } else {
                    s.drag = Some(e.abs.y);
                }
            }
            Hit::FingerMove(e) => {
                if let Some(offset) = s.scrollbar.drag_offset {
                    if let Some(scroll) = s
                        .scrollbar
                        .track(s.overflow, s.scroll)
                        .and_then(|track| track.scroll_at(e.abs.y - offset))
                    {
                        s.scroll = scroll;
                    }
                } else if let Some(y) = s.drag.as_mut() {
                    let delta = *y - e.abs.y;
                    *y = e.abs.y;
                    s.scroll_by(e.abs, delta);
                }
            }
            Hit::FingerUp(e) => {
                s.drag = None;
                if s.scrollbar.drag_offset.take().is_some()
                    || e.cancelled
                    || !e.is_over
                    || !e.device.is_primary_hit()
                    || (e.abs - e.abs_start).length() >= AXIS_THRESHOLD
                {
                    return;
                }
                if s.filter.open {
                    match s.filter.tap(e.abs_start, e.abs) {
                        Some(filter::Action::Dismiss) => self.following_action(cx, Action::Back),
                        Some(filter::Action::Edit) => s.focus = true,
                        Some(filter::Action::ClearText) => {
                            self.following_action(cx, Action::ClearFilter)
                        }
                        Some(filter::Action::ToggleSite(i)) => {
                            if let Some(site) = s.sites.get(i) {
                                if !s.filter.hidden.remove(&site.id) {
                                    s.filter.hidden.insert(site.id.clone());
                                }
                                s.scrollbar.measured = None;
                                s.scroll = 0.;
                            }
                        }
                        None => {}
                    }
                } else if let Some((_, a)) = s
                    .actions
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(e.abs) && r.contains(e.abs_start))
                {
                    let action = a.clone();
                    self.following_action(cx, action);
                }
            }
            _ => return,
        }
        self.area.redraw(cx);
    }
}

#[derive(Default)]
pub(super) struct Fields {
    active: bool,
    locked: bool,
    rects: [Option<Rect>; 3],
}
impl App {
    pub(super) fn following_events(&mut self, cx: &mut Cx, event: &Event, g: &mut Gallery) -> bool {
        let colors = g.palette();
        let s = &mut g.following;
        if !s.open && !self.following_fields.active {
            return false;
        }
        if self.following_fields.active != s.open {
            self.following_fields.active = s.open;
            if s.open {
                self.ui.text_input(cx, ids!(follow_add)).set_empty_text(
                    cx,
                    if s.blacklist {
                        "Tags to hide"
                    } else {
                        "tags · ~either · -not · score:>5"
                    }
                    .into(),
                );
                self.ui.text_input(cx, ids!(follow_text)).set_empty_text(
                    cx,
                    if s.blacklist {
                        "One tag per row"
                    } else {
                        "One search per row"
                    }
                    .into(),
                );
            }
            self.ui
                .widget(cx, ids!(bottom_bar))
                .set_visible(cx, !s.open && !g.settings.open);
            self.ui.widget(cx, ids!(toolbar)).set_visible(cx, false);
            self.input_rect = None;
        }
        let mut edited = false;
        let sync = std::mem::take(&mut s.sync);
        let mut action = None;
        for (i, (view, input)) in [
            (
                self.ui.view(cx, ids!(follow_add_bar)),
                self.ui.text_input(cx, ids!(follow_add)),
            ),
            (
                self.ui.view(cx, ids!(follow_filter_bar)),
                self.ui.text_input(cx, ids!(follow_filter)),
            ),
            (
                self.ui.view(cx, ids!(follow_text_bar)),
                self.ui.text_input(cx, ids!(follow_text)),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = if s.open { s.fields[i] } else { None };
            if self.following_fields.rects[i] != rect {
                if rect.is_some() && self.following_fields.rects[i].is_none() {
                    style_field(cx, input.clone(), colors);
                }
                accounts::fields::place(cx, view, rect);
                self.following_fields.rects[i] = rect;
            }
            if self.following_fields.locked != s.busy {
                input.set_is_read_only(cx, i != 1 && s.busy);
            }
            if sync {
                input.set_text(
                    cx,
                    match i {
                        0 => &s.draft,
                        1 => &s.filter.text,
                        _ => s.text.as_deref().unwrap_or(""),
                    },
                );
            }
            if rect.is_none() {
                continue;
            }
            if i == 1 && std::mem::take(&mut s.focus) {
                input.take_key_focus_from_user(cx);
            }
            if let Event::Actions(actions) = event {
                if input.changed(actions).is_some() {
                    match i {
                        0 => {
                            s.draft = input.text();
                            edited = true;
                        }
                        1 => {
                            s.filter.text = input.text();
                            s.scrollbar.measured = None;
                            s.scroll = 0.;
                        }
                        _ => s.text = Some(input.text()),
                    }
                    g.area.redraw(cx);
                }
                if input.returned(actions).is_some() {
                    action = match i {
                        0 => Some(Action::Add),
                        1 => Some(Action::Back),
                        _ => None,
                    };
                }
            }
        }
        self.following_fields.locked = s.busy;
        if s.open && !s.filter.open && s.fields[0].is_some() {
            let input = self.ui.text_input(cx, ids!(follow_add));
            if edited {
                g.edit(cx, &input, true);
            }
            if self.ui.widget(cx, ids!(follow_add)).key_focus(cx) || g.completion.visible() {
                g.search_event(cx, event, &input);
            }
        }
        if let Some(action) = action {
            g.following_action(cx, action);
        }
        g.following.open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn only_long_desktop_following_pages_reserve_the_scrollbar() {
        let desktop = Rect {
            pos: dvec2(0., 0.),
            size: dvec2(1024., 768.),
        };
        let narrow = Rect {
            size: dvec2(390., 844.),
            ..desktop
        };
        let mut scrollbar = Scrollbar::default();
        assert_eq!(scrollbar.gutter(narrow), 0.);
        assert!(!scrollbar.measure(100.));
        assert_eq!(scrollbar.gutter(narrow), 0.);
        assert_eq!(scrollbar.gutter(desktop), 0.);
        assert!(!scrollbar.measure(0.));
        assert_eq!(scrollbar.gutter(desktop), 0.);
        scrollbar.measured = None; // The list grew.
        assert!(scrollbar.measure(100.));
        assert_eq!(scrollbar.gutter(desktop), 15.);
        assert!(!scrollbar.measure(0.)); // A reduced-width layout does not remeasure.
        assert_eq!(scrollbar.gutter(desktop), 15.);
        assert!(scrollbar.track(100., 0.).is_some());
        assert_eq!(scrollbar.gutter(narrow), 0.);
    }

    #[test]
    fn text_replacement_excludes_concurrent_additions() {
        for blacklist in [false, true] {
            let mut state = State {
                blacklist,
                ..Default::default()
            };
            assert!(state.can_add("new"));
            state.text = Some("old".into());
            assert!(!state.can_add("new"));
        }
    }

    #[test]
    fn search_keeps_operators_and_detects_followed_artists() {
        let mut state = State::default();
        state.data = Some(core::SubscriptionSettings {
            tags: vec!["cats score:>5".into()],
            artists: vec!["avery".into()],
            artist_searches: vec![],
            site_hits: Default::default(),
            artist_errors: vec![],
            pools: vec![],
        });
        assert!(state.duplicate(&normalized(" Cats   SCORE:>5 ")));
        assert!(state.duplicate(&normalized("Avery")));
        assert!(!state.duplicate(&normalized("~cats score:>5")));
    }
}

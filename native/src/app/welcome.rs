mod quick;
mod render;

use super::{settings::Change, Gallery, Request, AXIS_THRESHOLD};
use crate::appearance::{
    Accent, Appearance, Mode, Page, Palette, Quick, Section, ACCENTS, PAGES, SECTIONS,
};
use makepad_widgets::*;

const SAVE_ERROR: &str = "Could not save your choice. Check free disk space and try again.";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Back,
    Navigate(usize),
    OpenSync,
    OpenExtra,
    Section(Section),
    Quick(Page, Quick),
    Mode(Mode),
    Accent(Accent),
    Choice(bool),
    Help,
    Continue(bool),
}

impl Action {
    fn semantic_id(self) -> Option<u64> {
        let offset = match self {
            Self::Back => 0,
            Self::Navigate(i) => 10 + i as u64,
            Self::Section(section) => 20 + section as u64,
            Self::Mode(mode) => 30 + mode as u64,
            Self::Accent(accent) => 40 + ACCENTS.iter().position(|a| *a == accent)? as u64,
            Self::Quick(page, choice) => 100 + (page as u64) * 16 + choice as u64,
            Self::OpenSync => 200,
            Self::OpenExtra => 201,
            _ => return None,
        };
        Some(live_id!(appearance_control).0.wrapping_add(offset))
    }

    fn semantic_label(self) -> Option<String> {
        Some(match self {
            Self::Back => "Back to Settings".into(),
            Self::Navigate(i) => ["Library", "Explore", "Subscriptions", "History"]
                .get(i)?
                .to_string(),
            Self::Section(section) => SECTIONS.iter().find(|(s, _, _)| *s == section)?.2.into(),
            Self::Mode(mode) => mode.label().into(),
            Self::Accent(accent) => accent.label().into(),
            Self::Quick(page, choice) => {
                format!("{}: {}", quick::title(page), quick::label(page, choice))
            }
            Self::OpenSync => "Open Sync".into(),
            Self::OpenExtra => "Open Extra".into(),
            _ => return None,
        })
    }

    fn checked(self, appearance: Appearance) -> Option<bool> {
        match self {
            Self::Section(section) => Some(appearance.shows(section)),
            Self::Mode(mode) => Some(appearance.mode == mode),
            Self::Accent(accent) => Some(appearance.accent == accent),
            Self::Quick(page, choice) => Some(appearance.action(page) == choice),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) appearance: Appearance,
    saved: Appearance,
    writes: usize,
    choice: Option<bool>,
    pub(super) pending: Option<bool>,
    error: Option<&'static str>,
    help: bool,
    help_panel: Rect,
    hover: Option<Vec2d>,
    focus: Option<Action>,
    scroll: f64,
    max_scroll: f64,
    offset: f64,
    max_offset: f64,
    strip: Rect,
    targets: Vec<(Rect, Action)>,
    viewport: Rect,
    icon: Option<Texture>,
    drag: Option<(Vec2d, Option<bool>)>,
    wheel: Option<(f64, bool)>,
}

impl State {
    pub(super) fn reset_controls(&mut self) {
        self.focus = None;
        self.hover = None;
        self.drag = None;
        self.wheel = None;
        self.help = false;
        self.targets.clear();
        self.scroll = 0.;
        self.reveal_accent();
    }

    pub(super) fn appearance_reply(&mut self, result: Result<Appearance, String>) {
        let loading = self.writes == 0;
        self.writes = self.writes.saturating_sub(1);
        match result {
            Ok(value) => self.saved = value,
            Err(e) => {
                eprintln!("[developer] Could not access appearance preferences: {e}");
                self.error = Some(if loading {
                    "Could not load appearance. Choose your colours again."
                } else {
                    "Could not save appearance. Check free disk space and try again."
                });
            }
        }
        if self.writes == 0 {
            self.appearance = self.saved;
        }
        if loading {
            self.reveal_accent();
        }
    }

    fn reveal_accent(&mut self) {
        let index = ACCENTS
            .iter()
            .position(|a| *a == self.appearance.accent)
            .unwrap_or_default();
        self.offset = index as f64 * render::SWATCH_STEP;
    }

    pub(super) fn disconnected(&mut self) {
        if self.pending.take().is_some() || self.writes > 0 {
            self.writes = 0;
            self.appearance = self.saved;
            self.error = Some(SAVE_ERROR);
        }
    }

    fn hit(&self, point: Vec2d) -> Option<Action> {
        if self.help && self.help_panel.contains(point) {
            return None;
        }
        self.targets
            .iter()
            .find(|(rect, action)| {
                if !matches!(action, Action::Accent(_)) {
                    return rect.contains(point);
                }
                self.strip.contains(point)
                    && [0., self.max_offset, -self.max_offset]
                        .into_iter()
                        .any(|shift| rect.contains(point + dvec2(shift, 0.)))
            })
            .map(|(_, a)| *a)
    }

    fn reveal(&mut self, frame: Rect, action: Action) {
        self.focus = Some(action);
        if let Some((r, _)) = self.targets.iter().find(|(_, a)| *a == action) {
            let delta = (r.pos.y - frame.pos.y).min(0.)
                + (r.pos.y + r.size.y - frame.pos.y - frame.size.y).max(0.);
            self.scroll = (self.scroll + delta).clamp(0., self.max_scroll);
            if matches!(action, Action::Accent(_))
                && self.max_offset > 0.
                && (r.pos.x < self.strip.pos.x
                    || r.pos.x + r.size.x > self.strip.pos.x + self.strip.size.x)
            {
                self.offset = (self.offset + r.pos.x - self.strip.pos.x - render::SWATCH_MARGIN)
                    .rem_euclid(self.max_offset);
            }
        }
    }

    fn wheel_on_colours(&mut self, time: f64, point: Vec2d) -> bool {
        const GESTURE_GAP_SECONDS: f64 = 0.5;
        let colours = self
            .wheel
            .filter(|(last, _)| time - last <= GESTURE_GAP_SECONDS)
            .map_or_else(|| self.strip.contains(point), |(_, inside)| inside);
        self.wheel = Some((time, colours));
        colours && self.strip.contains(point) && self.max_offset > 0.
    }

    fn step(&mut self, frame: Rect, back: bool) {
        let n = self.targets.len();
        if n == 0 {
            return;
        }
        let index = self
            .targets
            .iter()
            .position(|(_, a)| Some(*a) == self.focus);
        let start = index.unwrap_or(if back { 0 } else { n - 1 });
        for distance in 1..=n {
            let next = if back {
                (start + n - distance) % n
            } else {
                (start + distance) % n
            };
            let action = self.targets[next].1;
            if matches!(action,Action::Accent(a) if a!=self.appearance.accent) {
                continue;
            }
            if matches!(action, Action::Quick(page, choice) if self.appearance.action(page) != choice)
            {
                continue;
            }
            self.reveal(frame, action);
            break;
        }
    }

    fn arrow(&mut self, frame: Rect, back: bool) -> Option<Action> {
        if let Some(Action::Quick(page, choice)) = self.focus {
            let choices = page.choices();
            let index = choices.iter().position(|q| *q == choice)?;
            let n = choices.len();
            let action = Action::Quick(page, choices[(index + if back { n - 1 } else { 1 }) % n]);
            self.reveal(frame, action);
            Some(action)
        } else if let Some(Action::Accent(current)) = self.focus {
            let i = ACCENTS.iter().position(|a| *a == current)?;
            let n = ACCENTS.len();
            let next = if back { (i + n - 1) % n } else { (i + 1) % n };
            let action = Action::Accent(ACCENTS[next]);
            self.reveal(frame, action);
            Some(action)
        } else {
            self.step(frame, back);
            None
        }
    }

    fn activate(&mut self, frame: Rect, action: Action) -> Option<Request> {
        if self.pending.is_some() {
            return None;
        }
        self.help = action == Action::Help && !self.help;
        let old = self.appearance;
        match action {
            Action::Back | Action::Navigate(_) | Action::OpenSync | Action::OpenExtra => {
                return None
            }
            Action::Quick(page, choice) => self.appearance.choose(page, choice),
            Action::Section(section) => self.appearance.toggle(section),
            Action::Mode(mode) => self.appearance.mode = mode,
            Action::Accent(accent) => self.appearance.accent = accent,
            Action::Choice(value) => {
                self.choice = Some(value);
                self.error = None;
            }
            Action::Help => {}
            Action::Continue(accounts) => {
                let Some(value) = self.choice else {
                    self.error = Some("Choose an option to continue.");
                    self.reveal(frame, Action::Choice(true));
                    return None;
                };
                self.pending = Some(accounts);
                return Some(Request::Save(Change::Statistics(value)));
            }
        }
        if old != self.appearance {
            self.error = None;
            self.writes += 1;
            return Some(Request::Appearance(self.appearance));
        }
        None
    }
}

impl Gallery {
    fn appearance_controls(&self) -> impl Iterator<Item = (u64, Rect, Action)> + '_ {
        let visible = self.settings.open && self.settings.appearance && !self.chrome.drawer;
        let state = &self.welcome;
        state.targets.iter().filter_map(move |&(bounds, action)| {
            if !visible {
                return None;
            }
            let key = action.semantic_id()?;
            let viewport = if matches!(action, Action::Accent(_)) {
                state.strip
            } else {
                state.viewport
            };
            let bounds = if matches!(action, Action::Accent(_)) {
                render::swatch_copies(bounds, state.strip, state.max_offset)
                    .map(|r| r.clip((viewport.pos, viewport.pos + viewport.size)))
                    .find(|r| r.size.x > 0. && r.size.y > 0.)?
            } else {
                bounds
            };
            let bounds =
                bounds.clip((state.viewport.pos, state.viewport.pos + state.viewport.size));
            (bounds.size.x > 0. && bounds.size.y > 0.).then_some((key, bounds, action))
        })
    }

    pub(in crate::app) fn appearance_semantics(
        &self,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, Role, States, Toggle},
        };
        for (key, bounds, action) in self.appearance_controls() {
            let Some(name) = action.semantic_label() else {
                continue;
            };
            let toggle = match action.checked(self.welcome.appearance) {
                Some(true) => Toggle::On,
                Some(false) => Toggle::Off,
                None => Toggle::None,
            };
            out.push((
                key,
                None,
                Node {
                    role: if matches!(action, Action::OpenSync | Action::OpenExtra) {
                        Role::Link
                    } else {
                        Role::Button
                    },
                    name,
                    bounds: a11y::semantic_rect(bounds),
                    toggle,
                    states: States::FOCUSABLE
                        | if self.welcome.focus == Some(action) {
                            States::FOCUSED
                        } else {
                            States::empty()
                        },
                    actions: Actions::PRESS | Actions::FOCUS,
                    ..Default::default()
                },
            ));
        }
    }

    pub(in crate::app) fn appearance_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        let Some(key) = cx.a11y.action_part_key(request.node) else {
            return ActionResult::Unhandled;
        };
        let Some((_, _, action)) = self.appearance_controls().find(|(id, _, _)| *id == key) else {
            return ActionResult::Unhandled;
        };
        match request.action {
            Actions::PRESS => self.dispatch_welcome(cx, self.welcome.viewport, action),
            Actions::FOCUS => {
                self.welcome.focus = Some(action);
                cx.set_key_focus(self.area);
                self.area.redraw(cx);
            }
            _ => return ActionResult::Unhandled,
        }
        ActionResult::Handled
    }

    fn dispatch_welcome(&mut self, cx: &mut Cx, frame: Rect, action: Action) {
        if matches!(
            action,
            Action::Back | Action::Navigate(_) | Action::OpenSync | Action::OpenExtra
        ) {
            self.settings.appearance = false;
            match action {
                Action::Navigate(index) => cx.action(super::settings::RootAction::Navigate(index)),
                Action::OpenSync => cx.action(super::settings::RootAction::Backup),
                Action::OpenExtra => cx.action(super::settings::RootAction::Extra),
                _ => {}
            }
        } else if let Some(req) = self.welcome.activate(frame, action) {
            self.request(cx, req);
        }
        self.area.redraw(cx);
    }

    pub(super) fn palette(&self) -> Palette {
        self.welcome.appearance.palette(self.system_dark)
    }

    pub(super) fn welcome_open(&self) -> bool {
        if self.ready {
            self.settings.statistics.is_none()
        } else {
            self.error.is_none()
        }
    }

    pub(super) fn welcome_saved(&mut self, cx: &mut Cx, result: Result<Change, String>) {
        let accounts = self.welcome.pending.take() == Some(true);
        if let Ok(Change::Statistics(value)) = result {
            self.settings.statistics = Some(value);
            self.welcome.icon = None;
            self.welcome.targets.clear();
            if accounts {
                self.open_accounts(cx);
            }
        } else {
            self.welcome.error = Some(SAVE_ERROR);
            self.welcome
                .reveal(self.area.rect(cx), Action::Choice(true));
        }
    }

    pub(super) fn welcome_input(&mut self, cx: &mut Cx, event: &Event) {
        if !self.ready {
            return;
        }
        let frame = self.area.rect(cx);
        let s = &mut self.welcome;
        let mut action = None;
        if s.help && super::dismiss_requested(event) {
            s.help = false;
            s.focus = Some(Action::Help);
            self.area.redraw(cx);
            return;
        }
        match event {
            Event::MouseMove(e) if s.drag.is_none() => {
                let hover = s.strip.contains(e.abs).then_some(e.abs);
                if s.hover == hover {
                    return;
                }
                s.hover = hover;
            }
            Event::Pause | Event::FingerCancel(_) => {
                s.drag = None;
                s.hover = None;
            }
            Event::KeyDown(e) => match e.key_code {
                KeyCode::Tab => {
                    s.help = false;
                    s.step(frame, e.modifiers.shift)
                }
                KeyCode::ArrowLeft | KeyCode::ArrowUp => action = s.arrow(frame, true),
                KeyCode::ArrowRight | KeyCode::ArrowDown => action = s.arrow(frame, false),
                KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space if !e.is_repeat => {
                    action = s.focus
                }
                KeyCode::Escape => s.help = false,
                _ => return,
            },
            Event::Scroll(e) => {
                if e.modifiers.control {
                    return;
                }
                if s.wheel_on_colours(e.time, e.abs) {
                    let delta = if e.scroll.x.abs() >= e.scroll.y.abs() {
                        e.handled_x.set(true);
                        e.scroll.x
                    } else {
                        e.handled_y.set(true);
                        e.scroll.y
                    };
                    s.offset = (s.offset + delta).rem_euclid(s.max_offset);
                } else {
                    s.scroll = (s.scroll + e.scroll.y).clamp(0., s.max_scroll);
                    e.handled_y.set(true);
                }
            }
            _ => match event.hits(cx, self.area) {
                Hit::FingerDown(e) => {
                    s.hover = None;
                    s.drag = Some((e.abs, None));
                    s.focus = None;
                }
                Hit::FingerMove(e) => {
                    if let Some((last, axis)) = s.drag {
                        let d = last - e.abs;
                        if axis.is_none() && d.length() < AXIS_THRESHOLD {
                            return;
                        }
                        let across = axis.unwrap_or(
                            s.strip.contains(last) && s.max_offset > 0. && d.x.abs() > d.y.abs(),
                        );
                        if across && s.max_offset > 0. {
                            s.offset = (s.offset + d.x).rem_euclid(s.max_offset);
                        } else {
                            s.scroll = (s.scroll + d.y).clamp(0., s.max_scroll);
                        }
                        s.drag = Some((e.abs, Some(across)));
                    }
                }
                Hit::FingerUp(e) => {
                    if matches!(s.drag.take(), Some((_, None)))
                        && e.is_over
                        && (e.abs - e.abs_start).length() < AXIS_THRESHOLD
                    {
                        action = s.hit(e.abs).filter(|a| Some(*a) == s.hit(e.abs_start));
                        if action.is_none() && !s.help_panel.contains(e.abs) {
                            s.help = false;
                        }
                    }
                }
                _ => return,
            },
        }
        if let Some(action) = action {
            self.dispatch_welcome(cx, frame, action);
        }
        self.area.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_controls_have_distinct_ids_and_reflect_choices() {
        let appearance = Appearance::default();
        let actions = [Action::Back, Action::OpenSync, Action::OpenExtra]
            .into_iter()
            .chain((0..4).map(Action::Navigate))
            .chain(SECTIONS.map(|(section, _, _)| Action::Section(section)))
            .chain(Mode::ALL.map(Action::Mode))
            .chain(ACCENTS.map(Action::Accent))
            .chain(PAGES.into_iter().flat_map(|page| {
                page.choices()
                    .iter()
                    .map(move |&choice| Action::Quick(page, choice))
            }));
        let mut ids = std::collections::HashSet::new();
        for action in actions {
            assert!(ids.insert(action.semantic_id().unwrap()), "{action:?}");
            assert!(action.semantic_label().is_some(), "{action:?}");
        }
        assert_eq!(
            Action::Mode(appearance.mode).checked(appearance),
            Some(true)
        );
        assert_eq!(
            Action::Accent(appearance.accent).checked(appearance),
            Some(true)
        );
        let (section, _, _) = SECTIONS[0];
        assert_eq!(Action::Section(section).checked(appearance), Some(true));
        assert_eq!(Action::OpenSync.checked(appearance), None);
    }
    #[test]
    fn reading_help_cannot_change_a_covered_choice() {
        let panel = Rect {
            pos: dvec2(0., 0.),
            size: dvec2(80., 40.),
        };
        let mut s = State {
            help_panel: panel,
            help: true,
            targets: vec![(panel, Action::Choice(true))],
            ..Default::default()
        };
        let point = dvec2(20., 20.);
        assert_eq!(s.hit(point), None);
        s.help = false;
        assert_eq!(s.hit(point), Some(Action::Choice(true)));
    }

    #[test]
    fn arrows_wrap_around_the_radio_group_without_moving_to_other_controls() {
        let frame = Rect::default();
        let mut s = State {
            focus: Some(Action::Accent(ACCENTS[0])),
            ..Default::default()
        };
        let last = Action::Accent(*ACCENTS.last().unwrap());
        assert_eq!(s.arrow(frame, true), Some(last));
        assert!(matches!(
            s.activate(frame, last),
            Some(Request::Appearance(_))
        ));
        assert_eq!(s.arrow(frame, false), Some(Action::Accent(ACCENTS[0])));
    }

    #[test]
    fn tab_visits_only_the_checked_colour_in_either_direction() {
        let frame = Rect::default();
        let mut s = State::default();
        s.appearance.accent = ACCENTS[4];
        s.targets.push((frame, Action::Mode(Mode::System)));
        s.targets
            .extend(ACCENTS.map(|a| (frame, Action::Accent(a))));
        s.targets.push((frame, Action::Help));
        s.step(frame, false);
        s.step(frame, false);
        assert_eq!(s.focus, Some(Action::Accent(ACCENTS[4])));
        s.step(frame, false);
        assert_eq!(s.focus, Some(Action::Help));
        s.step(frame, true);
        assert_eq!(s.focus, Some(Action::Accent(ACCENTS[4])));
        s.step(frame, true);
        assert_eq!(s.focus, Some(Action::Mode(Mode::System)));
    }

    #[test]
    fn page_scroll_does_not_switch_to_colours_mid_gesture() {
        let mut s = State {
            strip: Rect {
                pos: dvec2(0., 100.),
                size: dvec2(780., 60.),
            },
            max_offset: 780.,
            ..Default::default()
        };
        assert!(!s.wheel_on_colours(1., dvec2(10., 200.)));
        assert!(!s.wheel_on_colours(1.2, dvec2(10., 120.)));
        assert!(s.wheel_on_colours(2., dvec2(10., 120.)));
        let accent = Action::Accent(ACCENTS[0]);
        s.targets.push((
            Rect {
                pos: dvec2(765., 106.),
                size: dvec2(48., 48.),
            },
            accent,
        ));
        assert_eq!(s.hit(dvec2(775., 120.)), Some(accent));
        assert_eq!(s.hit(dvec2(10., 120.)), Some(accent));
        assert_eq!(s.hit(dvec2(790., 120.)), None);
    }

    #[test]
    fn tab_reveals_clipped_colours_without_clicking_outside_the_strip() {
        let frame = Rect {
            pos: dvec2(0., 0.),
            size: dvec2(390., 400.),
        };
        let chip = Rect {
            pos: dvec2(360., 380.),
            size: dvec2(48., 48.),
        };
        let action = Action::Accent(ACCENTS[6]);
        let mut s = State {
            targets: vec![(chip, action)],
            appearance: Appearance {
                accent: ACCENTS[6],
                ..Default::default()
            },
            strip: Rect {
                pos: dvec2(0., 380.),
                size: dvec2(320., 48.),
            },
            max_offset: 780.,
            max_scroll: 240.,
            ..Default::default()
        };
        assert_eq!(s.hit(dvec2(370., 390.)), None);
        s.step(frame, true);
        assert_eq!(s.focus, Some(action));
        assert_eq!(s.offset, 360. - render::SWATCH_MARGIN);
        assert_eq!(s.scroll, 28.);
    }

    #[test]
    fn accepting_after_a_colour_change_queues_consent_without_a_second_click() {
        let mut s = State::default();
        let frame = Rect::default();
        s.activate(frame, Action::Choice(true));
        assert!(matches!(
            s.activate(frame, Action::Mode(Mode::Light)),
            Some(Request::Appearance(_))
        ));
        assert!(matches!(
            s.activate(frame, Action::Continue(true)),
            Some(Request::Save(Change::Statistics(true)))
        ));
        s.appearance_reply(Ok(s.appearance));
        assert_eq!(s.pending, Some(true));
    }

    #[test]
    fn both_destinations_require_explicit_consent_and_ignore_double_submit() {
        for connect in [false, true] {
            let mut s = State::default();
            let frame = Rect::default();
            let proceed = Action::Continue(connect);
            assert!(s.activate(frame, proceed).is_none());
            assert_eq!(s.focus, Some(Action::Choice(true)));
            assert_eq!(s.choice, None);
            s.activate(frame, Action::Choice(false));
            assert!(matches!(
                s.activate(frame, proceed),
                Some(Request::Save(Change::Statistics(false)))
            ));
            assert!(s.activate(frame, Action::Continue(!connect)).is_none());
            assert_eq!(s.pending, Some(connect));
            s.disconnected();
            assert!(s.error.is_some());
            assert!(s.activate(frame, proceed).is_some());
        }
    }

    #[test]
    fn failed_last_colour_write_restores_last_persisted_value() {
        let mut s = State::default();
        s.activate(Rect::default(), Action::Mode(Mode::Light));
        let first = s.appearance;
        s.activate(Rect::default(), Action::Accent(ACCENTS[1]));
        s.appearance_reply(Ok(first));
        assert_eq!(s.appearance.accent, ACCENTS[1]);
        s.appearance_reply(Err("disk full".into()));
        assert_eq!(s.appearance, first);
        assert!(s.error.is_some());
    }

    #[test]
    fn section_retry_keeps_the_saved_colour_and_clears_the_error() {
        let mut state = State::default();
        let initial = Appearance {
            accent: ACCENTS[6],
            ..Default::default()
        };
        state.appearance_reply(Ok(initial));
        state.reset_controls();
        assert_eq!(state.offset, 6. * render::SWATCH_STEP);
        let toggle = Action::Section(Section::Comments);
        state.activate(Rect::default(), toggle);
        assert!(!state.appearance.shows(Section::Comments));
        state.appearance_reply(Err("disk full".into()));
        assert_eq!(state.appearance, initial);
        assert!(state.error.is_some());
        let Some(Request::Appearance(next)) = state.activate(Rect::default(), toggle) else {
            panic!("missing retry")
        };
        state.appearance_reply(Ok(next));
        assert!(state.error.is_none());
        assert_eq!(state.appearance.accent, initial.accent);
        assert!(!state.appearance.shows(Section::Comments));
    }

    #[test]
    fn keyboard_uses_one_tab_stop_per_quick_group_and_wraps_within_it() {
        let frame = Rect::default();
        let mut state = State::default();
        for page in PAGES {
            for &choice in page.choices() {
                state.targets.push((frame, Action::Quick(page, choice)));
            }
        }
        state.step(frame, false);
        assert_eq!(state.focus, Some(Action::Quick(Page::Gallery, Quick::Add)));
        let action = state.arrow(frame, true).unwrap();
        assert_eq!(action, Action::Quick(Page::Gallery, Quick::None));
        state.activate(frame, action);
        state.step(frame, false);
        assert_eq!(
            state.focus,
            Some(Action::Quick(Page::Explore, Quick::Unread))
        );
        state.step(frame, true);
        assert_eq!(state.focus, Some(action));
    }
}

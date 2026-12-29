use super::*;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(super) const FILE: &str = "setup-hints.json";
const EXTRA_DELAY: Duration = Duration::from_secs(24 * 60 * 60);
const BODY_LINE: f64 = 18.;
const INSET: f64 = 16.;

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "camelCase")]
pub(super) enum Tip {
    Sources,
    Backup,
    Matching,
    Blacklist,
    Extra,
}

impl Tip {
    fn copy(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Sources => (
                "Find the original posts",
                "Automatically find where your pictures were posted and import their tags.",
                "Set up file sources",
            ),
            Self::Backup => (
                "Back up your library",
                "Save a backup or share your library with your other devices.",
                "Backup & sync",
            ),
            Self::Matching => (
                "Matching images",
                "Find copies across your sites and choose which favorites to keep.",
                "Choose how to handle copies",
            ),
            Self::Blacklist => (
                "Hide unwanted tags",
                "Choose which tags to hide in Explore, Subscriptions and Library.",
                "Edit blacklist",
            ),
            Self::Extra => (
                "Extra",
                "Explore Settings → Extra for more ways to customize GoonCave.",
                "Open Extra",
            ),
        }
    }
}

#[derive(Clone, Default, serde::Deserialize, serde::Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Saved {
    first_launch: u64,
    closed: std::collections::BTreeSet<Tip>,
}

impl Saved {
    pub(super) fn session() -> Self {
        Self {
            first_launch: timestamp(),
            ..Self::default()
        }
    }

    pub(super) fn load(path: &Path) -> io::Result<Self> {
        let mut saved: Self = match std::fs::read(path.join(FILE)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => return Err(error),
        };
        let now = timestamp();
        if saved.first_launch == 0 || saved.first_launch > now {
            saved.first_launch = now;
            if let Err(error) = saved.save(path) {
                eprintln!("[developer] Setup suggestions will last only for this session: {error}");
            }
        }
        Ok(saved)
    }

    pub(super) fn dismiss(&mut self, tip: Tip, path: &Path) -> io::Result<()> {
        self.closed.insert(tip);
        self.save(path)
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)?;
        let mut file = tempfile::NamedTempFile::new_in(path)?;
        serde_json::to_writer(&mut file, self)?;
        file.persist(path.join(FILE)).map_err(|error| error.error)?;
        Ok(())
    }

    fn extra_remaining(&self, now: u64) -> Duration {
        EXTRA_DELAY.saturating_sub(Duration::from_secs(now.saturating_sub(self.first_launch)))
    }
}

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Action {
    pub(super) tip: Tip,
    pub(super) open: bool,
}

impl Action {
    fn key(self) -> u64 {
        32 + self.tip as u64 * 2 + u64::from(self.open)
    }

    fn name(self) -> String {
        let (title, _, label) = self.tip.copy();
        if self.open {
            label.into()
        } else {
            format!("Dismiss {title}")
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) saved: Option<Saved>,
    pub(super) explore_blacklist: Option<bool>,
    pub(super) sources_automatic: Option<bool>,
    sources_pending: bool,
    imported: bool,
    extra_timer: Option<Timer>,
    targets: Vec<(Rect, Action)>,
    contextual: bool,
    focus: Option<Action>,
}

impl State {
    pub(super) fn clear_frame(&mut self) {
        self.targets.clear();
        self.contextual = false;
    }

    fn wants_sources(&self) -> bool {
        self.imported && self.sources_automatic == Some(false)
    }
}

fn rect(pos: Vec2d, width: f64, height: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width.max(0.), height.max(0.)),
    }
}

impl Gallery {
    pub(super) fn setup_tip_visible(&self, tip: Tip) -> bool {
        self.setup_hints
            .saved
            .as_ref()
            .is_some_and(|saved| !saved.closed.contains(&tip))
    }

    pub(super) fn setup_sources_tip(&self) -> bool {
        self.setup_tip_visible(Tip::Sources) && self.setup_hints.wants_sources()
    }

    pub(super) fn setup_extra_tip(&self) -> bool {
        !self.setup_hints.contextual
            && !(self.explore.open && self.explore.editing && self.setup_blacklist_tip())
            && self.settings.update.checked.is_some()
            && self.settings.update.notice().is_none()
            && self.setup_tip_visible(Tip::Extra)
            && self
                .setup_hints
                .saved
                .as_ref()
                .is_some_and(|saved| saved.extra_remaining(timestamp()).is_zero())
    }

    pub(super) fn setup_hints_loaded(&mut self, cx: &mut Cx, saved: Saved) {
        self.setup_hints.saved = Some(saved);
        self.setup_hint_tick(cx, &Event::Resume);
    }

    pub(super) fn setup_hint_tick(&mut self, cx: &mut Cx, event: &Event) {
        let due = self
            .setup_hints
            .extra_timer
            .is_some_and(|timer| timer.is_event(event).is_some());
        if !due && !matches!(event, Event::Resume) {
            return;
        }
        if let Some(timer) = self.setup_hints.extra_timer.take() {
            cx.stop_timer(timer);
        }
        if self.setup_tip_visible(Tip::Extra) {
            if let Some(saved) = &self.setup_hints.saved {
                let left = saved.extra_remaining(timestamp());
                if !left.is_zero() {
                    self.setup_hints.extra_timer = Some(cx.start_timeout(left.as_secs_f64()));
                }
            }
        }
        self.area.redraw(cx);
    }

    pub(super) fn note_setup_import(&mut self, cx: &Cx) {
        self.setup_hints.imported = true;
        if self.setup_tip_visible(Tip::Sources)
            && self.setup_hints.sources_automatic.is_none()
            && !self.setup_hints.sources_pending
        {
            self.setup_hints.sources_pending = true;
            self.request(cx, Request::SetupSources);
        }
    }

    pub(super) fn setup_sources_read(&mut self, cx: &mut Cx, result: Result<bool, String>) {
        self.setup_hints.sources_pending = false;
        match result {
            Ok(automatic) => {
                self.setup_hints.sources_automatic.get_or_insert(automatic);
            }
            Err(error) => {
                eprintln!("[developer] Could not read file sources preferences for setup: {error}")
            }
        }
        self.area.redraw(cx);
    }

    fn setup_tip_lines(&mut self, cx: &mut Cx2d, tip: Tip, width: f64) -> Vec<&'static str> {
        let (_, description, _) = tip.copy();
        chrome::notice_lines(description, (width - 2. * INSET).max(1.), |text| {
            tags::measure(cx, &mut self.info_value, text)
        })
    }

    pub(super) fn setup_tip_height(&mut self, cx: &mut Cx2d, tip: Tip, width: f64) -> f64 {
        94. + self.setup_tip_lines(cx, tip, width).len() as f64 * BODY_LINE
    }

    pub(super) fn draw_setup_tip(&mut self, cx: &mut Cx2d, tip: Tip, bounds: Rect, viewport: Rect) {
        self.setup_hints.contextual |= tip != Tip::Extra;
        let clip = (viewport.pos, viewport.pos + viewport.size);
        let visible = bounds.clip(clip);
        if visible.size.x <= 0. || visible.size.y <= 0. {
            return;
        }
        let colors = self.palette();
        self.draw_notice_card(cx, bounds, colors);
        let (title, _, label) = tip.copy();
        let icon = match tip {
            Tip::Sources => &mut self.settings_source_icon,
            Tip::Blacklist => &mut self.settings_blacklist_icon,
            Tip::Matching => &mut self.copy_icon,
            Tip::Backup => &mut self.settings_backup_icon,
            Tip::Extra => &mut self.settings_extra_icon,
        };
        chrome::glyph(
            cx,
            icon,
            bounds.pos + dvec2(INSET, 13.),
            18.,
            colors.primary,
        );
        self.info_label.color = Vec4f::from_u32(colors.foreground);
        self.info_label
            .draw_abs(cx, bounds.pos + dvec2(42., 12.), title);
        let close = rect(bounds.pos + dvec2(bounds.size.x - 42., 0.), 42., 40.);
        chrome::glyph(
            cx,
            &mut self.close_icon,
            close.pos + dvec2(13., 11.),
            16.,
            colors.muted_foreground,
        );
        let lines = self.setup_tip_lines(cx, tip, bounds.size.x);
        self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
        for (index, line) in lines.iter().enumerate() {
            self.info_value.draw_abs(
                cx,
                bounds.pos + dvec2(INSET, 40. + index as f64 * BODY_LINE),
                line,
            );
        }
        let button = rect(
            bounds.pos + dvec2(INSET, 52. + lines.len() as f64 * BODY_LINE),
            (tags::measure(cx, &mut self.info_label, label) + 24.)
                .min((bounds.size.x - 2. * INSET).max(1.)),
            30.,
        );
        self.pill(cx, button, colors.primary);
        self.info_label.color = Vec4f::from_u32(colors.primary_foreground);
        self.info_label
            .draw_abs(cx, button.pos + dvec2(12., 6.), label);
        for (bounds, open) in [(button, true), (close, false)] {
            let action = Action { tip, open };
            let bounds = bounds.clip(clip);
            if bounds.size.x > 0. && bounds.size.y > 0. {
                if self.setup_hints.focus == Some(action) {
                    self.focus_pill.color = Vec4f::from_u32(colors.ring);
                    self.focus_pill.draw_abs(cx, bounds);
                }
                self.setup_hints.targets.push((bounds, action));
            }
        }
    }

    pub(super) fn dismiss_setup_hint(&mut self, cx: &mut Cx, tip: Tip) {
        if let Some(saved) = &mut self.setup_hints.saved {
            if saved.closed.insert(tip) {
                self.request(cx, Request::DismissSetupHint(tip));
            }
        }
        if tip == Tip::Extra {
            if let Some(timer) = self.setup_hints.extra_timer.take() {
                cx.stop_timer(timer);
            }
        }
        self.setup_hints.focus = None;
        self.area.redraw(cx);
    }

    pub(super) fn setup_tip_tap(&mut self, cx: &mut Cx, abs: Vec2d) -> bool {
        let Some((_, action)) = self
            .setup_tip_actions()
            .find(|(bounds, _)| bounds.contains(abs))
            .copied()
        else {
            return false;
        };
        self.activate_setup_hint(cx, action);
        true
    }

    pub(super) fn setup_tip_actions(&self) -> impl Iterator<Item = &(Rect, Action)> {
        self.setup_hints.targets.iter().filter(|(_, action)| {
            self.setup_tip_visible(action.tip)
                && (!self.chrome.drawer || action.tip == Tip::Extra)
                && (action.tip != Tip::Sources
                    || !self.chrome.showing_search() && !self.chrome.filters)
        })
    }

    pub(super) fn setup_hint_semantics(
        &self,
        output: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, Role, States},
        };
        for (bounds, action) in self.setup_tip_actions() {
            let (title, text, _) = action.tip.copy();
            output.push((
                action.key(),
                None,
                Node {
                    role: Role::Button,
                    name: action.name(),
                    description: if action.open {
                        format!("{title}. {text}")
                    } else {
                        String::new()
                    },
                    bounds: a11y::semantic_rect(*bounds),
                    states: States::FOCUSABLE,
                    actions: Actions::PRESS | Actions::FOCUS,
                    ..Default::default()
                },
            ));
        }
    }

    pub(super) fn setup_hint_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        let Some(key) = cx.a11y.action_part_key(request.node) else {
            return ActionResult::Unhandled;
        };
        let action = self
            .setup_tip_actions()
            .find_map(|(_, action)| (action.key() == key).then_some(*action));
        let Some(action) = action else {
            return ActionResult::Unhandled;
        };
        match request.action {
            Actions::PRESS => self.activate_setup_hint(cx, action),
            Actions::FOCUS => {
                self.setup_hints.focus = Some(action);
                cx.set_key_focus(self.area);
                self.area.redraw(cx);
            }
            _ => return ActionResult::Unhandled,
        }
        ActionResult::Handled
    }

    pub(super) fn setup_hint_keys(&mut self, cx: &mut Cx, event: &Event) -> bool {
        let Event::KeyDown(event) = event else {
            return false;
        };
        if !cx.has_key_focus(self.area)
            || event.modifiers.control
            || event.modifiers.alt
            || event.modifiers.logo
        {
            return false;
        }
        let current = self.setup_hints.focus;
        let mut actions = self
            .setup_tip_actions()
            .map(|(_, action)| *action)
            .collect::<Vec<_>>();
        if event.modifiers.shift {
            actions.reverse();
        }
        let index =
            current.and_then(|selected| actions.iter().position(|action| *action == selected));
        match event.key_code {
            KeyCode::Tab if index.is_some() => {
                let next = actions.get(index.map_or(0, |index| index + 1)).copied();
                self.setup_hints.focus = next;
                if next.is_some() || current.is_some() {
                    self.area.redraw(cx);
                }
                next.is_some()
            }
            KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space if !event.is_repeat => {
                if let Some(action) = index.and(current) {
                    self.activate_setup_hint(cx, action);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    pub(super) fn activate_setup_hint(&mut self, cx: &mut Cx, action: Action) {
        self.dismiss_setup_hint(cx, action.tip);
        if action.open {
            self.open_setup_destination(cx, action.tip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_dismissal_survives_restart_for_only_the_selected_hint() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let mut saved = Saved::load(&data).unwrap();
        let first = saved.first_launch;
        assert!(data.join(FILE).is_file());
        saved.dismiss(Tip::Sources, &data).unwrap();
        let saved = Saved::load(&data).unwrap();
        assert_eq!(saved.first_launch, first);
        assert!(saved.closed.contains(&Tip::Sources));
        assert!(!saved.closed.contains(&Tip::Matching));
        assert!(!saved.closed.contains(&Tip::Extra));
    }

    #[test]
    fn waits_a_day_and_requires_a_successful_import_and_loaded_source_preferences() {
        let saved = Saved {
            first_launch: 100,
            ..Default::default()
        };
        assert_eq!(
            saved.extra_remaining(100 + EXTRA_DELAY.as_secs() - 1),
            Duration::from_secs(1)
        );
        assert!(saved.extra_remaining(100 + EXTRA_DELAY.as_secs()).is_zero());
        let mut state = State::default();
        assert!(!state.wants_sources());
        state.imported = true;
        assert!(!state.wants_sources());
        state.sources_automatic = Some(true);
        assert!(!state.wants_sources());
        state.sources_automatic = Some(false);
        assert!(state.wants_sources());
    }
}

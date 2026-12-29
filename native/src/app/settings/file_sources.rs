use super::*;
use crate::app::accounts::list::{content, Face};
use crate::app::{chrome, tags};
use serde::Deserialize;

mod render;

#[derive(Deserialize)]
struct Site {
    key: String,
    label: String,
}

#[derive(Deserialize)]
struct Settings {
    automatic: bool,
    targets: Vec<String>,
}

#[derive(Deserialize)]
struct Progress {
    total: u64,
    matched: u64,
    pending: u64,
    failed: u64,
    queued: u64,
}

#[derive(Deserialize)]
struct Overview {
    sources: Vec<Site>,
    settings: Settings,
    progress: Progress,
}

#[derive(Deserialize)]
struct Credentials {
    credentials: Vec<Credential>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Credential {
    has_api_key: bool,
}

pub(in crate::app) enum Job {
    Read,
    Settings {
        automatic: bool,
        targets: Vec<String>,
    },
    Retry,
    Key(String),
}

pub(in crate::app) struct Outcome {
    overview: Overview,
    has_key: bool,
}

impl Job {
    pub(in crate::app) async fn run(self, db: &Database) -> Result<Outcome, String> {
        use gooncave_core::{
            read_file_sources, read_source_credentials, retry_file_sources,
            save_file_source_settings, save_source_credential,
        };
        let result = match self {
            Self::Read => Ok(()),
            Self::Settings { automatic, targets } => {
                save_file_source_settings(db, json!({"automatic": automatic, "targets": targets}))
                    .await
                    .map(|_| ())
            }
            Self::Retry => retry_file_sources(db).await.map(|_| ()),
            Self::Key(key) => {
                save_source_credential(db, json!({"provider":"SAUCENAO","apiKey":key}))
                    .await
                    .map(|_| ())
            }
        };
        result.map_err(|error| error.to_string())?;
        let overview = read_file_sources(db)
            .await
            .map_err(|error| error.to_string())?;
        let credentials = read_source_credentials(db)
            .await
            .map_err(|error| error.to_string())?;
        let credentials: Credentials =
            serde_json::from_value(credentials).map_err(|error| error.to_string())?;
        Ok(Outcome {
            overview: serde_json::from_value(overview).map_err(|error| error.to_string())?,
            has_key: credentials
                .credentials
                .iter()
                .any(|entry| entry.has_api_key),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Back,
    Automatic,
    Preferred,
    Any,
    Site(usize),
    Retry,
    Key,
    SaveKey,
    CancelKey,
    RemoveKey,
    Accounts,
    Reload,
    Navigate(usize),
}

#[derive(Default)]
pub(in crate::app) struct FileSources {
    pub(in crate::app) open: bool,
    token: u64,
    busy: bool,
    writing: bool,
    data: Option<Outcome>,
    error: Option<String>,
    preferred: bool,
    editing: bool,
    key: String,
    seed: bool,
    field: Option<Rect>,
    timer: Option<Timer>,
    controls: Vec<(Rect, Action)>,
    focus: Option<Action>,
    drag: Option<f64>,
    scroll: f64,
    overflow: f64,
}

impl FileSources {
    fn scroll_by(&mut self, delta: f64) {
        self.scroll = (self.scroll + delta).clamp(0., self.overflow);
    }

    fn targets(&self) -> Vec<String> {
        self.data
            .as_ref()
            .map(|d| d.overview.settings.targets.clone())
            .unwrap_or_default()
    }

    fn selected(&self, key: &str) -> bool {
        self.targets()
            .iter()
            .any(|target| canonical_key(target) == canonical_key(key))
    }

    fn toggle_site(&self, key: &str) -> Vec<String> {
        let mut targets = self.targets();
        if targets
            .iter()
            .any(|target| canonical_key(target) == canonical_key(key))
        {
            targets.retain(|target| canonical_key(target) != canonical_key(key));
        } else {
            targets.push(canonical_key(key));
        }
        targets
    }

    fn automatic(&self) -> bool {
        self.data
            .as_ref()
            .is_some_and(|d| d.overview.settings.automatic)
    }

    fn available(&self) -> bool {
        self.data.as_ref().is_some_and(|d| {
            !d.overview.sources.is_empty()
                && (self.targets().is_empty()
                    || d.overview
                        .sources
                        .iter()
                        .any(|site| self.selected(&site.key)))
        })
    }
}

fn canonical_key(key: &str) -> String {
    let key = key.trim().to_ascii_lowercase();
    if key == "e621.net" || key.ends_with(".e621.net") {
        "e621".into()
    } else if matches!(
        key.as_str(),
        "danbooru.donmai.us" | "www.danbooru.donmai.us"
    ) {
        "danbooru".into()
    } else {
        key
    }
}

impl Gallery {
    pub(super) fn open_file_sources(&mut self, cx: &mut Cx) {
        let token = self.settings.file_sources.token.wrapping_add(1);
        self.settings.file_sources = FileSources {
            open: true,
            token,
            ..Default::default()
        };
        self.file_sources_request(cx, Job::Read);
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    pub(super) fn close_file_sources(&mut self, cx: &mut Cx) {
        let state = &mut self.settings.file_sources;
        if state.writing {
            return;
        }
        if let Some(timer) = state.timer.take() {
            cx.stop_timer(timer);
        }
        state.open = false;
        state.key.clear();
        state.editing = false;
        state.field = None;
        state.token = state.token.wrapping_add(1);
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    fn file_sources_request(&mut self, cx: &Cx, job: Job) {
        let state = &mut self.settings.file_sources;
        if state.busy {
            return;
        }
        state.busy = true;
        state.writing = !matches!(job, Job::Read);
        if state.writing {
            state.error = None;
        }
        state.token = state.token.wrapping_add(1);
        let token = state.token;
        self.request(cx, Request::FileSources(token, job));
    }

    pub(in crate::app) fn file_sources_reply(
        &mut self,
        cx: &mut Cx,
        token: u64,
        result: Result<Outcome, String>,
    ) {
        let state = &mut self.settings.file_sources;
        if !state.open || state.token != token {
            return;
        }
        state.busy = false;
        state.writing = false;
        match result {
            Ok(data) => {
                self.setup_hints.sources_automatic = Some(data.overview.settings.automatic);
                state.data = Some(data);
                state.error = None;
            }
            Err(error) => state.error = Some(error),
        }
        if let Some(timer) = state.timer.take() {
            cx.stop_timer(timer);
        }
        state.timer = Some(cx.start_timeout(10.));
        self.area.redraw(cx);
    }

    pub(in crate::app) fn file_sources_tick(&mut self, cx: &mut Cx, event: &Event) {
        let state = &mut self.settings.file_sources;
        if !state.open {
            return;
        }
        let due = state
            .timer
            .is_some_and(|timer| timer.is_event(event).is_some());
        if due {
            state.timer = None;
        }
        if due && state.editing {
            state.timer = Some(cx.start_timeout(10.));
            return;
        }
        if (due || matches!(event, Event::Resume)) && !state.editing && !state.busy {
            self.file_sources_request(cx, Job::Read);
        }
    }

    pub(in crate::app) fn file_sources_editing(&self) -> bool {
        self.settings.file_sources.editing
    }

    pub(in crate::app) fn file_sources_write_pending(&self) -> bool {
        self.settings.file_sources.writing
    }

    fn file_sources_action(&mut self, cx: &mut Cx, action: Action) {
        if self.settings.file_sources.writing {
            return;
        }
        if action == Action::Back {
            self.close_file_sources(cx);
            return;
        }
        if let Action::Navigate(index) = action {
            self.close_file_sources(cx);
            cx.action(RootAction::Navigate(index));
            return;
        }
        if action == Action::Accounts {
            self.close_file_sources(cx);
            cx.action(RootAction::Accounts);
            return;
        }
        let state = &mut self.settings.file_sources;
        if action == Action::Preferred {
            state.preferred = !state.preferred;
            self.area.redraw(cx);
            return;
        }
        if state.busy {
            return;
        }
        let job = match action {
            Action::Automatic if state.automatic() || state.available() => Some(Job::Settings {
                automatic: !state.automatic(),
                targets: state.targets(),
            }),
            Action::Any => Some(Job::Settings {
                automatic: state.automatic(),
                targets: vec![],
            }),
            Action::Site(index) => state
                .data
                .as_ref()
                .and_then(|d| d.overview.sources.get(index))
                .map(|site| Job::Settings {
                    automatic: state.automatic(),
                    targets: state.toggle_site(&site.key),
                }),
            Action::Retry => Some(Job::Retry),
            Action::Key => {
                state.editing = true;
                state.seed = true;
                state.key.clear();
                None
            }
            Action::CancelKey => {
                state.editing = false;
                state.key.clear();
                None
            }
            Action::SaveKey if !state.key.trim().is_empty() => {
                let key = state.key.trim().to_owned();
                state.key.clear();
                state.editing = false;
                Some(Job::Key(key))
            }
            Action::RemoveKey => Some(Job::Key(String::new())),
            Action::Reload => Some(Job::Read),
            _ => None,
        };
        if let Some(job) = job {
            self.file_sources_request(cx, job);
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn file_sources_input(&mut self, cx: &mut Cx, event: &Event) {
        let panel = &mut self.settings.file_sources;
        let over_field = |point| panel.field.is_some_and(|field| field.contains(point));
        if matches!(event, Event::MouseDown(e) if over_field(e.abs))
            || matches!(event, Event::TouchUpdate(e) if e.touches.iter().any(|touch| over_field(touch.abs)))
            || matches!(event, Event::KeyDown(_)) && !cx.has_key_focus(self.area)
        {
            return;
        }
        let action = match event {
            Event::Scroll(e) => {
                panel.scroll_by(e.scroll.y);
                None
            }
            Event::KeyDown(e) if e.key_code == KeyCode::Tab && !panel.editing => {
                let n = panel.controls.len();
                if n != 0 {
                    let current = panel
                        .controls
                        .iter()
                        .position(|(_, a)| Some(*a) == panel.focus);
                    let next = if e.modifiers.shift {
                        (current.unwrap_or(0) + n - 1) % n
                    } else {
                        (current.unwrap_or(n - 1) + 1) % n
                    };
                    panel.focus = Some(panel.controls[next].1);
                }
                None
            }
            Event::KeyDown(e)
                if !e.is_repeat
                    && matches!(
                        e.key_code,
                        KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
                    ) =>
            {
                panel.focus
            }
            Event::FingerCancel(_) => {
                panel.drag = None;
                None
            }
            _ => match event.hits(cx, self.area) {
                Hit::FingerDown(e) if e.device.is_primary_hit() => {
                    panel.focus = None;
                    panel.drag = Some(e.abs.y);
                    if !panel.editing {
                        cx.set_key_focus(self.area);
                    }
                    None
                }
                Hit::FingerMove(e)
                    if e.device.is_touch() && e.move_distance() >= super::super::AXIS_THRESHOLD =>
                {
                    if let Some(y) = panel.drag.replace(e.abs.y) {
                        panel.scroll_by(y - e.abs.y);
                    }
                    None
                }
                Hit::FingerUp(e) => {
                    panel.drag = None;
                    if e.cancelled
                        || !e.is_over
                        || (e.abs - e.abs_start).length() >= super::super::AXIS_THRESHOLD
                    {
                        return;
                    }
                    panel
                        .controls
                        .iter()
                        .find(|(r, _)| r.contains(e.abs) && r.contains(e.abs_start))
                        .map(|(_, a)| *a)
                }
                _ => return,
            },
        };
        if let Some(action) = action {
            self.file_sources_action(cx, action);
        }
        self.area.redraw(cx);
    }
}

impl App {
    pub(in crate::app) fn file_sources_field_key(
        &self,
        cx: &mut Cx,
        key: &KeyEvent,
        g: &mut Gallery,
    ) -> bool {
        if key.key_code != KeyCode::Tab {
            return false;
        }
        let input = self.ui.text_input(cx, ids!(dav_pass));
        if self.sync_fields[2].is_none() {
            return false;
        }
        let panel = &mut g.settings.file_sources;
        let field_focused = input.borrow().is_some_and(|field| field.key_focus(cx));
        let save_available = !panel.key.trim().is_empty();
        let next = match (field_focused, panel.focus, key.modifiers.shift) {
            (true, _, false) if save_available => Some(Action::SaveKey),
            (true, _, _) => Some(Action::CancelKey),
            (false, Some(Action::SaveKey), false) => Some(Action::CancelKey),
            (false, Some(Action::CancelKey), true) if save_available => Some(Action::SaveKey),
            _ => None,
        };
        panel.focus = next;
        if next.is_some() {
            cx.set_key_focus(g.area);
        } else {
            input.set_key_focus(cx);
        }
        g.area.redraw(cx);
        true
    }

    pub(in crate::app) fn file_sources_field(
        &mut self,
        cx: &mut Cx,
        event: &Event,
        g: &mut Gallery,
    ) {
        use crate::app::{accounts::fields::place, style_field};
        let colors = g.palette();
        let state = &mut g.settings.file_sources;
        let rect = state
            .field
            .filter(|_| g.settings.open && state.open && state.editing);
        let input = self.ui.text_input(cx, ids!(dav_pass));
        if self.sync_fields[2] != rect {
            if rect.is_some() && self.sync_fields[2].is_none() {
                style_field(cx, input.clone(), colors);
            }
            place(cx, self.ui.view(cx, ids!(dav_pass_bar)), rect);
            self.sync_fields[2] = rect;
        }
        if rect.is_some() {
            if input.borrow().is_some_and(|field| field.key_focus(cx)) {
                state.focus = None;
            }
            if std::mem::take(&mut state.seed) {
                input.set_text(cx, "");
                input.set_key_focus(cx);
            }
            if let Event::Actions(actions) = event {
                if input.changed(actions).is_some() {
                    state.key = input.text();
                    g.area.redraw(cx);
                }
                if input.returned(actions).is_some() {
                    g.file_sources_action(cx, Action::SaveKey);
                }
            }
        } else if !input.text().is_empty() {
            input.set_text(cx, "");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_targets_remain_selected_until_the_user_changes_them() {
        let data = serde_json::from_value(json!({
            "sources":[{"key":"e621","label":"e621"}],
            "settings":{"automatic":false,"targets":["disabled"]},
            "progress":{"total":3,"matched":1,"pending":1,"failed":1,"queued":0}
        }))
        .unwrap();
        let panel = FileSources {
            data: Some(Outcome {
                overview: data,
                has_key: false,
            }),
            ..Default::default()
        };
        assert!(!panel.available());
        assert_eq!(panel.toggle_site("e621"), vec!["disabled", "e621"]);
        assert_eq!(panel.toggle_site("DISABLED"), Vec::<String>::new());
    }
}

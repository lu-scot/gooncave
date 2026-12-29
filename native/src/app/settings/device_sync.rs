mod render;

use super::*;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::app) struct Target {
    url: Option<String>,
    username: Option<String>,
    has_password: bool,
    google_account: Option<String>,
    google_available: bool,
    only_in_folder: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::app) struct Status {
    state: String,
    last_sync_at: Option<String>,
    error: Option<String>,
}

#[derive(Default)]
pub(super) struct DeviceSync {
    data: Option<Snapshot>,
    busy: bool,
    request: u64,
    choosing: bool,
    draft: Option<Draft>,
    error: Option<String>,
    confirm: Option<(Destination, u64)>,
    google_url: Option<String>,
    seed: bool,
    fields: [Option<Rect>; 3],
    timer: Option<Timer>,
}

pub(in crate::app) struct Snapshot {
    target: Target,
    status: Status,
    google: Google,
}

#[derive(Default)]
pub(in crate::app) struct Draft {
    pub(in crate::app) url: String,
    pub(in crate::app) username: String,
    pub(in crate::app) password: String,
}

#[derive(Deserialize)]
struct Google {
    waiting: bool,
    error: Option<String>,
}

pub(in crate::app) enum Destination {
    Webdav(Draft),
    Google,
}

pub(in crate::app) enum Job {
    Read,
    Connect(Draft),
    CheckReplacement(Destination),
    StartGoogle,
    CancelGoogle,
    Disconnect,
    Sync,
}

pub(in crate::app) enum Outcome {
    State(Snapshot),
    Replacement(Destination, u64),
    GoogleStarted(Option<String>),
}

impl Job {
    pub(in crate::app) async fn run(self, db: &Database) -> Result<Outcome, String> {
        use gooncave_core::{
            connect_sync_webdav, disconnect_sync, read_sync_settings, request_sync, sync_status,
        };
        let settings = match self {
            Self::Read => read_sync_settings(db).await,
            Self::CheckReplacement(destination) => {
                let saved = read_sync_settings(db)
                    .await
                    .map_err(|error| error.to_string())?;
                let target: Target =
                    serde_json::from_value(saved).map_err(|error| error.to_string())?;
                let same =
                    matches!(&destination, Destination::Webdav(draft) if draft.is_current(&target));
                return Ok(Outcome::Replacement(
                    destination,
                    if same { 0 } else { target.only_in_folder },
                ));
            }
            Self::StartGoogle => {
                let state = gooncave_core::start_google_sign_in(db)
                    .await
                    .map_err(|error| error.to_string())?;
                return Ok(Outcome::GoogleStarted(
                    state["open"].as_str().map(str::to_owned),
                ));
            }
            Self::CancelGoogle => {
                gooncave_core::cancel_google_sign_in(db);
                read_sync_settings(db).await
            }
            Self::Connect(draft) => connect_sync_webdav(db, draft.into_request()).await,
            Self::Disconnect => disconnect_sync(db).await,
            Self::Sync => {
                request_sync(db).await.map_err(|error| error.to_string())?;
                read_sync_settings(db).await
            }
        }
        .map_err(|error| error.to_string())?;
        let target = serde_json::from_value(settings).map_err(|error| error.to_string())?;
        let status: Status =
            serde_json::from_value(sync_status(db)).map_err(|error| error.to_string())?;
        if let Some(error) = &status.error {
            eprintln!("[developer] Sync did not finish: {error}");
        }
        let google = serde_json::from_value(gooncave_core::google_sign_in_state(db))
            .map_err(|error| error.to_string())?;
        Ok(Outcome::State(Snapshot {
            target,
            status,
            google,
        }))
    }
}

impl Draft {
    fn is_current(&self, target: &Target) -> bool {
        target.url.as_deref() == Some(self.url.trim())
            && target.username.as_deref() == Some(self.username.as_str())
    }

    fn into_request(self) -> serde_json::Value {
        let password = (!self.password.is_empty()).then_some(self.password);
        json!({"url": self.url, "username": self.username, "password": password})
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Webdav,
    Google,
    CancelGoogle,
    ReopenGoogle,
    Choose,
    Cancel,
    Keep,
    Sync,
    Disconnect,
    Submit,
    Reload,
    ReleasedApp,
}

const RELEASES: &str = "https://github.com/lu-scot/gooncave/releases/latest";

/// Pure so the wording can be tested without a window.
pub(super) fn folder_change_message(count: u64, connected: bool) -> String {
    let location = if connected { "use now" } else { "used last" };
    let (files, leave, keep) = if count == 1 {
        ("1 file is".to_owned(), "it leaves", "it")
    } else {
        (format!("{count} files are"), "they leave", "them")
    };
    format!("{files} only in the folder you {location}. If you connect another folder, {leave} the Gallery. To keep {keep}, turn on Keep every file on this device first and wait for the download.")
}

impl DeviceSync {
    pub(super) fn editing(&self) -> bool {
        self.draft.is_some()
    }

    pub(super) fn confirmation(&self) -> Option<String> {
        let (_, count) = self.confirm.as_ref()?;
        let connected = self.data.as_ref().is_some_and(|s| s.target.connected());
        Some(folder_change_message(*count, connected))
    }
}

impl Target {
    fn connected(&self) -> bool {
        self.url.is_some() || self.google_account.is_some()
    }
}

impl Gallery {
    pub(super) fn sync_request(&mut self, cx: &Cx, job: Job) {
        let state = &mut self.settings.device_sync;
        if state.busy {
            return;
        }
        let reading = matches!(job, Job::Read);
        if !reading {
            state.busy = true;
            state.error = None;
        }
        state.request = state.request.wrapping_add(1);
        let token = state.request;
        self.request(cx, Request::DeviceSync(token, job));
    }

    pub(in crate::app) fn sync_reply(
        &mut self,
        cx: &mut Cx,
        token: u64,
        result: Result<Outcome, String>,
        changed: bool,
    ) {
        let state = &mut self.settings.device_sync;
        if state.request != token {
            return;
        }
        if changed {
            state.busy = false;
        }
        match result {
            Ok(Outcome::State(data)) => {
                if changed {
                    state.draft = None;
                    state.choosing = false;
                    state.error = None;
                }
                if !data.google.waiting {
                    if state.data.as_ref().is_some_and(|s| s.google.waiting) {
                        state.error = data.google.error.clone();
                        state.choosing = false;
                    }
                    state.google_url = None;
                }
                state.data = Some(data);
            }
            Ok(Outcome::Replacement(destination, count)) if self.settings.backup.open => {
                if count == 0 {
                    self.connect_destination(cx, destination);
                } else {
                    state.confirm = Some((destination, count));
                }
            }
            Ok(Outcome::Replacement(_, _)) => {}
            Ok(Outcome::GoogleStarted(page)) => {
                state.google_url = page;
                if let Some(url) = &state.google_url {
                    cx.open_url(url, makepad_widgets::makepad_platform::OpenUrlInPlace::No);
                }
                self.sync_request(cx, Job::Read);
            }
            Err(error) => state.error = Some(error),
        }
        if changed {
            self.storage_request(cx, super::storage::Job::Read);
        }
        let soon = self.google_waiting()
            || self
                .settings
                .device_sync
                .data
                .as_ref()
                .is_some_and(|s| s.status.state == "syncing");
        let state = &mut self.settings.device_sync;
        if let Some(timer) = state.timer.take() {
            cx.stop_timer(timer);
        }
        let connected = state.data.as_ref().is_some_and(|s| s.target.connected());
        if self.settings.backup.open && (soon || connected) {
            state.timer = Some(cx.start_timeout(if soon { 1. } else { 5. }));
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn sync_tick(&mut self, cx: &mut Cx, event: &Event) {
        let state = &mut self.settings.device_sync;
        if !self.settings.backup.open {
            if let Some(timer) = state.timer.take() {
                cx.stop_timer(timer);
            }
            return;
        }
        let due = state
            .timer
            .is_some_and(|timer| timer.is_event(event).is_some());
        if due {
            state.timer = None;
        }
        if (due || matches!(event, Event::Resume)) && state.confirm.is_none() {
            self.sync_request(cx, Job::Read);
        }
    }

    pub(super) fn google_waiting(&self) -> bool {
        self.settings
            .device_sync
            .data
            .as_ref()
            .is_some_and(|s| s.google.waiting)
            || self.settings.device_sync.google_url.is_some()
    }

    fn connect_destination(&mut self, cx: &Cx, destination: Destination) {
        self.sync_request(
            cx,
            match destination {
                Destination::Webdav(draft) => Job::Connect(draft),
                Destination::Google => Job::StartGoogle,
            },
        );
    }

    pub(super) fn sync_confirm(&mut self, cx: &mut Cx, apply: bool) -> bool {
        let Some((destination, _)) = self.settings.device_sync.confirm.take() else {
            return false;
        };
        self.dialog = None;
        if apply {
            self.connect_destination(cx, destination);
        } else if let Destination::Webdav(draft) = destination {
            self.settings.device_sync.draft = Some(draft);
            self.settings.device_sync.seed = true;
        }
        self.area.redraw(cx);
        true
    }

    pub(super) fn clear_sync_editor(&mut self) {
        let state = &mut self.settings.device_sync;
        state.draft = None;
        state.confirm = None;
        state.choosing = false;
        state.seed = false;
        state.fields = [None; 3];
    }

    pub(super) fn sync_field_at(&self, point: Vec2d) -> bool {
        self.settings
            .device_sync
            .fields
            .iter()
            .flatten()
            .any(|field| field.contains(point))
    }

    pub(super) fn dismiss_sync_editor(&mut self, cx: &mut Cx) -> bool {
        let state = &mut self.settings.device_sync;
        if state.draft.is_none() {
            return false;
        }
        if !state.busy {
            state.draft = None;
            state.choosing = true;
            cx.set_key_focus(self.area);
            self.area.redraw(cx);
        }
        true
    }

    pub(super) fn sync_action(&mut self, cx: &mut Cx, action: Action) {
        let state = &mut self.settings.device_sync;
        if state.busy {
            return;
        }
        state.error = None;
        match action {
            Action::Webdav => {
                let initial = state.data.as_ref().map(|value| &value.target);
                state.draft = Some(Draft {
                    url: initial.and_then(|t| t.url.clone()).unwrap_or_default(),
                    username: initial.and_then(|t| t.username.clone()).unwrap_or_default(),
                    ..Default::default()
                });
                state.seed = true;
            }
            Action::Google => self.sync_request(cx, Job::CheckReplacement(Destination::Google)),
            Action::CancelGoogle => self.sync_request(cx, Job::CancelGoogle),
            Action::ReopenGoogle => {
                if let Some(url) = &state.google_url {
                    cx.open_url(url, makepad_widgets::makepad_platform::OpenUrlInPlace::No);
                }
            }
            Action::Choose => state.choosing = true,
            Action::Cancel => {
                state.draft = None;
                state.choosing = true;
            }
            Action::Keep => state.choosing = false,
            Action::Reload => self.sync_request(cx, Job::Read),
            Action::ReleasedApp => cx.open_url(RELEASES, makepad_widgets::makepad_platform::OpenUrlInPlace::No),
            Action::Sync => self.sync_request(cx, Job::Sync),
            Action::Disconnect => self.sync_request(cx, Job::Disconnect),
            Action::Submit => {
                if let Some(draft) = state
                    .draft
                    .as_mut()
                    .filter(|draft| !draft.url.trim().is_empty())
                {
                    let submitted = Draft {
                        url: draft.url.clone(),
                        username: draft.username.clone(),
                        password: std::mem::take(&mut draft.password),
                    };
                    state.seed = true;
                    self.sync_request(cx, Job::CheckReplacement(Destination::Webdav(submitted)));
                }
            }
        }
        self.area.redraw(cx);
    }
}

impl App {
    pub(in crate::app) fn sync_field_key(&self, cx: &mut Cx, key: &KeyEvent) -> bool {
        if key.key_code != KeyCode::Tab || !self.sync_fields.iter().all(Option::is_some) {
            return false;
        }
        let fields = [
            self.ui.text_input(cx, ids!(dav_url)),
            self.ui.text_input(cx, ids!(dav_user)),
            self.ui.text_input(cx, ids!(dav_pass)),
        ];
        let focused = fields
            .iter()
            .position(|field| field.borrow().is_some_and(|input| input.key_focus(cx)));
        let index = if key.modifiers.shift {
            (focused.unwrap_or(0) + fields.len() - 1) % fields.len()
        } else {
            focused.map_or(0, |i| (i + 1) % fields.len())
        };
        fields[index].set_key_focus(cx);
        true
    }

    pub(in crate::app) fn device_sync_fields(
        &mut self,
        cx: &mut Cx,
        event: &Event,
        g: &mut Gallery,
    ) {
        use crate::app::{accounts::fields::place, style_field};
        let colors = g.palette();
        let state = &mut g.settings.device_sync;
        let show = g.settings.open && g.settings.backup.open && state.confirm.is_none();
        let seed =
            show && state.fields.iter().any(Option::is_some) && std::mem::take(&mut state.seed);
        let mut submit = false;
        for (i, (bar, input)) in [
            (
                self.ui.view(cx, ids!(dav_url_bar)),
                self.ui.text_input(cx, ids!(dav_url)),
            ),
            (
                self.ui.view(cx, ids!(dav_user_bar)),
                self.ui.text_input(cx, ids!(dav_user)),
            ),
            (
                self.ui.view(cx, ids!(dav_pass_bar)),
                self.ui.text_input(cx, ids!(dav_pass)),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = state.fields[i].filter(|_| show);
            if self.sync_fields[i] != rect {
                if rect.is_some() && self.sync_fields[i].is_none() {
                    style_field(cx, input.clone(), colors);
                }
                place(cx, bar, rect);
                self.sync_fields[i] = rect;
            }
            if let Some(draft) = state.draft.as_mut().filter(|_| rect.is_some()) {
                let field = match i {
                    0 => &mut draft.url,
                    1 => &mut draft.username,
                    _ => &mut draft.password,
                };
                if seed {
                    input.set_text(cx, field);
                }
                input.set_is_read_only(cx, state.busy);
                if let Event::Actions(actions) = event {
                    if !state.busy && !seed {
                        if input.changed(actions).is_some() {
                            *field = input.text();
                            state.error = None;
                            g.area.redraw(cx);
                        }
                        submit |= input.returned(actions).is_some();
                    }
                }
            } else if !input.text().is_empty() {
                input.set_text(cx, "");
            }
        }
        if submit {
            g.sync_action(cx, Action::Submit);
        }
    }
}

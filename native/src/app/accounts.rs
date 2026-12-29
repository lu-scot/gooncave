mod accessibility;
mod editor;
pub(super) mod favorites;
pub(super) mod fields;
mod jobs;
pub(super) mod list;
pub(super) mod refresh;
use super::*;
use crate::accounts::{
    catalog,
    form::{self, Form, Mode, RemovalChoice, RemovalPrompt},
    Catalog, Site,
};
pub(super) use fields::Fields;
pub(super) use jobs::{Job, Outcome};

enum Confirmation {
    Remove(RemovalPrompt),
    Refresh {
        id: String,
        title: String,
        message: String,
    },
}

impl Confirmation {
    fn copy(&self) -> (&str, &str) {
        match self {
            Self::Remove(p) => (p.title.as_str(), p.message.as_str()),
            Self::Refresh { title, message, .. } => (title.as_str(), message.as_str()),
        }
    }

    fn label(&self, choice: Choice) -> &'static str {
        match (self, choice) {
            (Self::Remove(p), Choice::Remove(choice)) => p.label(choice),
            (_, Choice::Cancel) => "Cancel",
            _ => "Start",
        }
    }
}

#[derive(Clone, Copy)]
enum Choice {
    Remove(RemovalChoice),
    Start,
    Cancel,
}

fn account_tip(sites: &[Site]) -> Option<setup_hint::Tip> {
    match sites.iter().filter(|site| site.enabled).count() {
        1 => Some(setup_hint::Tip::Backup),
        2.. => Some(setup_hint::Tip::Matching),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_site() -> Site {
        serde_json::from_value(serde_json::json!({
            "id":"fixture", "name":"Fixture", "engine":"fixture", "baseUrl":"https://example.invalid",
            "hasApiKey":false, "hasSessionCookie":false, "isPreset":false, "enabled":true,
            "siteAutoSyncMidnight":false, "siteReverseSyncEnabled":false, "siteAutoFavEnabled":false,
            "sortOrder":0, "createdAt":"", "updatedAt":"", "engineCredentialSchema":"",
            "engineSupportsSessionCookie":false, "access":{"read":{"state":"ok"}}
        })).unwrap()
    }

    #[test]
    fn account_controls_clip_rows_and_hide_stale_targets_when_editing() {
        let viewport = Rect {
            pos: dvec2(0., 80.),
            size: dvec2(390., 120.),
        };
        let row = Rect {
            pos: dvec2(0., 60.),
            size: dvec2(390., 80.),
        };
        let mut state = State {
            open: true,
            viewport,
            sites: vec![fixture_site()],
            layout: Some(list::ListLayout {
                rows: vec![(row, 0)],
                add: Some(Rect {
                    pos: dvec2(0., 220.),
                    ..row
                }),
                favorites: vec![],
                end: 300.,
            }),
            ..Default::default()
        };
        let labels = |s: &State| {
            let mut rows = vec![];
            s.controls(|_, bounds, name, _| rows.push((name.to_owned(), bounds.size.y)));
            rows
        };
        assert_eq!(state.settings_depth(), 1);
        assert_eq!(labels(&state), [("Fixture".into(), 60.)]);
        state.form = Some(Form::add());
        assert_eq!(state.settings_depth(), 2);
        state
            .editor
            .help_targets
            .push((row, editor::Action::RefreshHelp, "Refresh tags"));
        assert_eq!(labels(&state), [("Refresh tags".into(), 60.)]);
        state.open = false;
        assert!(labels(&state).is_empty());
    }

    #[test]
    fn credentials_with_shared_help_have_independent_accessible_buttons() {
        let mut site = fixture_site();
        site.engine_credential_schema = "userid+apikey".into();
        let mut state = State {
            open: true,
            viewport: Rect {
                pos: dvec2(0., 0.),
                size: dvec2(390., 600.),
            },
            form: Some(Form::edit(&site, false)),
            ..Default::default()
        };
        for (i, field) in [form::Field::Username, form::Field::ApiKey]
            .into_iter()
            .enumerate()
        {
            let rect = Rect {
                pos: dvec2(20., 100. + i as f64 * 80.),
                size: dvec2(20., 20.),
            };
            state
                .editor
                .help_targets
                .push((rect, editor::Action::Help(field), "Open Options"));
        }
        let mut controls = vec![];
        state.controls(|key, _, name, _| controls.push((key, name.to_owned())));
        assert_eq!(controls.len(), 2);
        assert_ne!(controls[0].0, controls[1].0);
        assert!(controls[0].1.contains("User ID"));
        assert!(controls[1].1.contains("API key"));
    }

    #[test]
    fn confirmation_exposes_only_its_buttons() {
        let row = Rect {
            pos: dvec2(0., 60.),
            size: dvec2(390., 80.),
        };
        let state = State {
            open: true,
            sites: vec![fixture_site()],
            layout: Some(list::ListLayout {
                rows: vec![(row, 0)],
                add: None,
                favorites: vec![],
                end: 300.,
            }),
            prompt: Some(Confirmation::Refresh {
                id: "fixture".into(),
                title: String::new(),
                message: String::new(),
            }),
            choices: vec![(row, Choice::Start), (row, Choice::Cancel)],
            ..Default::default()
        };
        let mut names = vec![];
        state.controls(|_, _, name, _| names.push(name.to_owned()));
        assert_eq!(names, ["Start", "Cancel"]);
    }

    #[test]
    fn closing_confirmation_returns_focus_to_its_opener() {
        let mut state = State {
            opener: Some(editor::Action::Remove),
            ..Default::default()
        };
        assert!(!state.returns_focus_to(editor::Action::Remove));
        state.return_focus = true;
        assert!(state.returns_focus_to(editor::Action::Remove));
        assert!(!state.returns_focus_to(editor::Action::RefreshTags));
    }

    #[test]
    fn suggestions_follow_enabled_accounts() {
        let site = fixture_site();
        let mut disabled = site.clone();
        disabled.enabled = false;
        assert_eq!(account_tip(&[disabled.clone()]), None);
        assert_eq!(
            account_tip(&[site.clone(), disabled]),
            Some(setup_hint::Tip::Backup)
        );
        assert_eq!(
            account_tip(&[site.clone(), site]),
            Some(setup_hint::Tip::Matching)
        );
    }
}

#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    sites: Vec<Site>,
    catalog: Option<Catalog>,
    form: Option<Form>,
    editor: editor::Editor,
    layout: Option<list::ListLayout>,
    back: Rect,
    viewport: Rect,
    scroll: f64,
    overflow: f64,
    drag: Option<f64>,
    sync: bool,
    busy: bool,
    changed: bool,
    error: Option<String>,
    revision: usize,
    tip_token: u64,
    tip_requested: Option<setup_hint::Tip>,
    tip_ready: bool,
    timer: Option<Timer>,
    prompt: Option<Confirmation>,
    prompt_scroll: f64,
    prompt_limit: f64,
    reveal_progress: bool,
    choices: Vec<(Rect, Choice)>,
    prompt_panel: Rect,
    opener: Option<editor::Action>,
    return_focus: bool,
}

impl State {
    pub(super) fn sites(&self) -> &[Site] {
        &self.sites
    }

    fn scroll_by(&mut self, delta: f64) {
        if self.prompt.is_some() {
            self.prompt_scroll = (self.prompt_scroll + delta).clamp(0., self.prompt_limit);
        } else {
            self.scroll = (self.scroll + delta).clamp(0., self.overflow);
        }
    }

    fn site(&self) -> Option<&Site> {
        match &self.form.as_ref()?.mode {
            Mode::Edit(site) => Some(site),
            _ => None,
        }
    }
    pub(super) fn settings_depth(&self) -> u8 {
        match self.form.as_ref().map(|form| &form.mode) {
            None => 1,
            Some(Mode::Add | Mode::Edit(_)) => 2,
            Some(Mode::Preset(_)) => 3,
        }
    }

    fn title(&self) -> (&str, &'static str) {
        match self.form.as_ref().map(|form| &form.mode) {
            None => ("Accounts", "Back to Settings"),
            Some(Mode::Add) => ("Add a site", "Back to Accounts"),
            Some(Mode::Preset(site)) => (form::preset_name(site), "Back to Add a site"),
            Some(Mode::Edit(site)) => (&site.name, "Back to Accounts"),
        }
    }
}

impl Gallery {
    pub(super) fn open_accounts(&mut self, cx: &mut Cx) {
        if self.accounts.open {
            return;
        }
        self.favorites.expanded = false;
        self.completion.dismiss(cx, true);
        self.chrome.close_overlay(false);
        if self.explore.editing {
            self.explore_submit(cx, true);
        }
        self.accounts = State {
            open: true,
            sites: std::mem::take(&mut self.accounts.sites),
            revision: self.accounts.revision,
            tip_token: self.accounts.tip_token,
            ..Default::default()
        };
        cx.set_key_focus(self.area);
        match catalog() {
            Ok(c) => {
                self.accounts.catalog = Some(c);
                self.account_job(cx, Job::List);
            }
            Err(error) => self.accounts.error = Some(error),
        }
        self.area.redraw(cx);
    }
    fn cancel_account_probe(&mut self, cx: &mut Cx) {
        if let Some(t) = self.accounts.timer.take() {
            cx.stop_timer(t);
        }
        self.accounts.revision = self.accounts.revision.wrapping_add(1);
        self.request(cx, Request::CancelAccountProbe);
    }
    fn account_job(&mut self, cx: &mut Cx, job: Job) {
        if self.accounts.busy {
            return;
        }
        self.cancel_account_probe(cx);
        self.accounts.error = None;
        self.accounts.busy = matches!(
            job,
            Job::List | Job::Write(_) | Job::Removal(_) | Job::Options(..) | Job::SignIn(_)
        );
        self.request(cx, Request::Accounts(self.accounts.revision, Box::new(job)));
        self.area.redraw(cx);
    }
    fn account_address_changed(&mut self, cx: &mut Cx) {
        self.cancel_account_probe(cx);
        self.accounts.timer = Some(cx.start_timeout(form::DETECT_DELAY_MS as f64 / 1000.));
    }
    fn account_page(&mut self, cx: &mut Cx, form: Option<Form>) {
        self.cancel_account_probe(cx);
        let s = &mut self.accounts;
        let read_refresh = matches!(
            form,
            Some(Form {
                mode: Mode::Edit(_),
                ..
            })
        );
        s.form = form;
        s.sync = true;
        s.scroll = 0.;
        s.reveal_progress = false;
        s.overflow = 0.;
        s.editor = editor::Editor::default();
        s.layout = None;
        s.error = None;
        s.prompt = None;
        s.choices.clear();
        s.return_focus = false;
        if read_refresh {
            self.site_refresh_command(cx, refresh::Command::Read);
        }
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }
    fn account_back(&mut self, cx: &mut Cx) {
        if self.accounts.busy {
            return;
        }
        if self.accounts.prompt.is_some() {
            self.close_prompt(cx);
            return;
        }
        match self.accounts.form.as_ref().map(|form| &form.mode) {
            Some(Mode::Preset(_)) => self.account_page(cx, Some(Form::add())),
            Some(_) => self.account_page(cx, None),
            None => self.leave_accounts(cx, 4),
        }
    }
    fn leave_accounts(&mut self, cx: &mut Cx, destination: usize) {
        if self.accounts.busy {
            return;
        }
        self.cancel_account_probe(cx);
        let changed = self.accounts.changed;
        self.accounts = State {
            sites: std::mem::take(&mut self.accounts.sites),
            revision: self.accounts.revision,
            tip_token: self.accounts.tip_token.wrapping_add(1),
            ..Default::default()
        };
        self.settings.open = false;
        if destination == 0 && self.explore.open {
            self.close_explore(cx);
        }
        if destination == 1 && !self.explore.open {
            self.open_explore(cx, None);
        } else if changed && self.explore.open {
            self.invalidate_explore_sites();
            self.restart_explore(cx);
        }
        self.chrome.settings = destination == 4;
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }
    pub(super) fn account_sites_loaded(&mut self, cx: &mut Cx, sites: Vec<Site>) {
        self.favorites.has_sites = !sites.is_empty();
        self.accounts.sites = sites;
        self.area.redraw(cx);
    }

    pub(super) fn accounts_reply(
        &mut self,
        cx: &mut Cx,
        id: usize,
        result: Result<Outcome, String>,
    ) {
        if !self.accounts.open || id != self.accounts.revision {
            return;
        }
        let s = &mut self.accounts;
        s.busy = false;
        match result {
            Err(error) => s.error = Some(error),
            Ok(Outcome::List(sites)) => {
                self.favorites.has_sites = !sites.is_empty();
                s.sites = sites;
            }
            Ok(Outcome::Detection(req, result)) => {
                if let Some(form) = &mut s.form {
                    form.apply_detection(&req, result);
                }
            }
            Ok(Outcome::Options(mut site)) => {
                if let Some(old) = s.sites.iter_mut().find(|old| old.id == site.id) {
                    s.changed |= old.enabled != site.enabled;
                    site.access.apply_check(&old.access);
                    *old = site.clone();
                }
                if let Some(Mode::Edit(previous)) = s.form.as_mut().map(|form| &mut form.mode) {
                    *previous = site;
                }
            }
            Ok(Outcome::Saved(site, check)) => {
                let id = site.id.clone();
                s.changed = true;
                s.sites.retain(|other| other.id != site.id);
                s.sites.push(site.clone());
                self.favorites.has_sites = true;
                s.sites.sort_by_cached_key(|site| site.name.to_lowercase());
                self.account_page(
                    cx,
                    Some(Form::edit(
                        &site,
                        gooncave_core::browser::available() && site.browser_sign_in.is_some(),
                    )),
                );
                if check {
                    self.account_job(cx, Job::Check(id));
                }
            }
            Ok(Outcome::Checked(id, access)) => {
                if let Some(site) = s.sites.iter_mut().find(|site| site.id == id) {
                    site.access.apply_check(&access);
                }
                if let Some(Mode::Edit(site)) = s.form.as_mut().map(|form| &mut form.mode) {
                    if site.id == id {
                        site.access.apply_check(&access);
                    }
                }
            }
            Ok(Outcome::Confirm(id, counts)) => {
                s.prompt_scroll = 0.;
                s.choices.clear();
                if let Some(site) = s.site().filter(|site| site.id == id) {
                    s.prompt = Some(Confirmation::Remove(RemovalPrompt::new(site, &counts)));
                    cx.set_key_focus(self.area);
                }
            }
            Ok(Outcome::Cancelled) => {}
            Ok(Outcome::Removed(id)) => {
                s.changed = true;
                s.sites.retain(|site| site.id != id);
                self.favorites.has_sites = !s.sites.is_empty();
                self.refresh = true;
                self.account_page(cx, None);
            }
        }
        self.refresh_account_tip(cx);
        self.area.redraw(cx);
    }

    fn refresh_account_tip(&mut self, cx: &mut Cx) {
        let tip = account_tip(&self.accounts.sites);
        if self.accounts.tip_requested == tip {
            return;
        }
        self.accounts.tip_token = self.accounts.tip_token.wrapping_add(1);
        self.accounts.tip_requested = tip;
        self.accounts.tip_ready = false;
        if let Some(tip) = tip.filter(|tip| self.setup_tip_visible(*tip)) {
            self.request(cx, Request::SetupAccountTip(self.accounts.tip_token, tip));
        }
    }

    pub(in crate::app) fn setup_account_tip_reply(
        &mut self,
        cx: &mut Cx,
        token: u64,
        tip: setup_hint::Tip,
        result: Result<bool, String>,
    ) {
        if !self.accounts.open
            || self.accounts.tip_token != token
            || self.accounts.tip_requested != Some(tip)
        {
            return;
        }
        self.accounts.tip_ready = match result {
            Ok(ready) => ready,
            Err(error) => {
                eprintln!("[developer] Could not read setup suggestion: {error}");
                false
            }
        };
        self.area.redraw(cx);
    }

    fn submit_account(&mut self, cx: &mut Cx) {
        if self.accounts.busy || self.accounts.prompt.is_some() {
            return;
        }
        let Some(form) = &self.accounts.form else {
            return;
        };
        match form.submit() {
            Ok(job) => self.account_job(cx, Job::Write(job)),
            Err(error) => {
                self.accounts.error = Some(error);
                self.area.redraw(cx);
            }
        }
    }
    fn editor_action(&mut self, cx: &mut Cx, action: editor::Action) {
        use editor::Action as A;
        let s = &mut self.accounts;
        s.opener = Some(action);
        s.return_focus = false;
        match action {
            A::Preset(i) => {
                if let Some(preset) = s.catalog.as_ref().and_then(|cat| cat.presets.get(i)) {
                    let form = Form::preset(preset);
                    self.account_page(cx, Some(form));
                }
            }
            A::Add | A::Save => self.submit_account(cx),
            A::Help(_) | A::RefreshHelp | A::OptionHelp(_) => s.editor.toggle_help(action),
            A::RefreshTags => {
                s.prompt_scroll = 0.;
                if let Some(site) = s.site() {
                    let name = &site.name;
                    s.prompt=Some(Confirmation::Refresh{id:site.id.clone(),title:format!("Re-read tags from {name}"),message:format!("Reads every post {name} tagged again, one at a time, and keeps the better answer. Nothing is deleted, so a run that the site refuses changes nothing.")});
                    s.choices.clear();
                    cx.set_key_focus(self.area);
                }
            }
            A::StopRefresh => {
                if let Some(site) = s.site() {
                    let id = site.id.clone();
                    self.site_refresh_command(cx, refresh::Command::Stop(id));
                }
            }
            A::SignIn => {
                if let Some(id) = s.site().map(|site| site.id.clone()) {
                    self.account_job(cx, Job::SignIn(id));
                }
            }
            A::Clear(field) => {
                if let Some(action) = s.form.as_ref().and_then(|f| f.clear(field)) {
                    self.account_job(cx, Job::Write(action));
                }
            }
            A::Test | A::Remove | A::ToggleEnabled | A::ToggleAutomatic | A::ToggleReverse => {
                let Some(site) = s.site() else { return };
                let id = site.id.clone();
                let job = match action {
                    A::Test => Job::Check(id),
                    A::Remove => Job::Removal(id),
                    _ => Job::Options(
                        id,
                        match action {
                            A::ToggleAutomatic => {
                                serde_json::json!({"siteAutoSyncMidnight":!site.site_auto_sync_midnight})
                            }
                            A::ToggleReverse => {
                                serde_json::json!({"siteReverseSyncEnabled":!site.site_reverse_sync_enabled})
                            }
                            _ => serde_json::json!({"enabled":!site.enabled}),
                        },
                    ),
                };
                self.account_job(cx, job);
            }
        }
    }
    fn edit_account_at(&mut self, cx: &mut Cx, index: usize) {
        if let Some(site) = self.accounts.sites.get(index) {
            let form = Form::edit(
                site,
                gooncave_core::browser::available() && site.browser_sign_in.is_some(),
            );
            let id = site.id.clone();
            self.account_page(cx, Some(form));
            self.account_job(cx, Job::Check(id));
        }
    }
    fn close_prompt(&mut self, cx: &mut Cx) {
        self.accounts.prompt = None;
        self.accounts.return_focus = true;
        self.area.redraw(cx);
    }
    fn prompt_choose(&mut self, cx: &mut Cx, choice: Choice) {
        let Some(prompt) = self.accounts.prompt.take() else {
            return;
        };
        self.accounts.return_focus = true;
        match (prompt, choice) {
            (Confirmation::Remove(prompt), Choice::Remove(choice)) => {
                if let Some(action) = prompt.choose(choice) {
                    self.account_job(cx, Job::Write(action));
                }
            }
            (Confirmation::Refresh { id, .. }, Choice::Start) => {
                self.site_refresh_command(cx, refresh::Command::Start(id))
            }
            _ => {}
        }
        self.area.redraw(cx);
    }
    fn account_tap(&mut self, cx: &mut Cx, frame: Rect, point: Vec2d, start: Vec2d, touch: bool) {
        let s = &mut self.accounts;
        let hit = |r: Rect| r.contains(point) && r.contains(start);
        if s.prompt.is_none() {
            if s.editor.help_consumes_tap(point, start) {
                return;
            }
            if let Some(action) = s.editor.help_at(point) {
                if touch && s.editor.help_at(start) == Some(action) {
                    s.editor.toggle_help(action);
                }
                return;
            }
        }
        if s.busy {
            return;
        }
        if s.prompt.is_some() {
            let choice = s.choices.iter().find(|(r, _)| hit(*r)).map(|(_, c)| *c);
            if let Some(choice) = choice {
                self.prompt_choose(cx, choice);
            }
            return;
        }
        if hit(s.back) {
            self.account_back(cx);
            return;
        }
        if frame.size.x >= chrome::WIDE {
            if let Some(i) = [0, 1, 4]
                .into_iter()
                .find(|i| hit(chrome::menu_row(frame, *i)))
            {
                self.leave_accounts(cx, i);
                return;
            }
        }
        if s.form.is_some() {
            if let Some(action) = s
                .editor
                .tap(point)
                .filter(|a| Some(*a) == s.editor.tap(start))
            {
                self.editor_action(cx, action);
            }
        } else if let Some(layout) = &s.layout {
            if let Some((_, action, _)) = layout.favorites.iter().find(|(rect, _, _)| hit(*rect)) {
                let action = *action;
                self.favorites_action(cx, action);
            } else if layout.add.is_some_and(hit) {
                self.account_page(cx, Some(Form::add()));
            } else if let Some((_, i)) = layout.rows.iter().find(|(r, _)| hit(*r)) {
                let index = *i;
                self.edit_account_at(cx, index);
            }
        }
    }
    pub(super) fn accounts_input(&mut self, cx: &mut Cx, event: &Event) {
        if dismiss_requested(event) {
            if self.accounts.editor.dismiss_help() {
                self.area.redraw(cx);
            } else {
                self.account_back(cx);
            }
            return;
        }
        match event {
            Event::MouseMove(e) if self.accounts.drag.is_none() => {
                let hover = self.accounts.prompt.is_none().then_some(e.abs);
                let (hovered, changed) = self.accounts.editor.hover_help(hover);
                if hovered {
                    cx.set_cursor(MouseCursor::Help);
                }
                if changed {
                    if !hovered {
                        cx.set_cursor(MouseCursor::Default);
                    }
                    self.area.redraw(cx);
                }
                return;
            }
            Event::MouseLeave(_) | Event::WindowLostFocus(_) | Event::Pause => {
                if self.accounts.editor.dismiss_help() {
                    self.area.redraw(cx);
                }
            }
            _ => {}
        }
        if self
            .accounts
            .timer
            .is_some_and(|t| t.is_event(event).is_some())
        {
            self.accounts.timer = None;
            if let Some(req) = self.accounts.form.as_mut().and_then(Form::detect_request) {
                self.account_job(cx, Job::Detect(req));
            }
        } else if let Event::Scroll(e) = event {
            self.accounts.editor.dismiss_help();
            self.accounts.scroll_by(e.scroll.y);
            e.handled_y.set(true);
        } else {
            match event.hits(cx, self.area) {
                Hit::FingerDown(e) => self.accounts.drag = Some(e.abs.y),
                Hit::FingerMove(e) => {
                    if let Some(y) = self.accounts.drag.replace(e.abs.y) {
                        if e.move_distance() >= AXIS_THRESHOLD {
                            self.accounts.editor.dismiss_help();
                        }
                        self.accounts.scroll_by(y - e.abs.y);
                    }
                }
                Hit::FingerUp(e) => {
                    if self.accounts.drag.take().is_some()
                        && e.is_over
                        && (e.abs - e.abs_start).length() < AXIS_THRESHOLD
                    {
                        if !self.setup_tip_tap(cx, e.abs) {
                            self.account_tap(
                                cx,
                                self.area.rect(cx),
                                e.abs,
                                e.abs_start,
                                e.device.is_touch(),
                            );
                        }
                    }
                }
                _ => return,
            }
        }
        self.area.redraw(cx);
    }
}

impl Gallery {
    pub(super) fn draw_accounts(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let edge = self.edge_frame(frame);
        self.surface.color = Vec4f::from_u32(colors.page);
        self.surface.draw_abs(cx, edge);
        self.info_label.color = Vec4f::from_u32(colors.foreground);
        self.empty_label.color = Vec4f::from_u32(colors.foreground);
        if frame.size.x >= chrome::WIDE {
            self.draw_navigation(cx, frame, Some(4));
        }
        let (title, back) = self.accounts.title();
        let title = title.to_owned();
        self.accounts.back = self.draw_accounts_header(cx, frame, &title, back);
        let rect = list::content(frame);
        self.accounts.viewport = rect;
        cx.begin_turtle(
            Walk {
                abs_pos: Some(rect.pos),
                width: Size::Fixed(rect.size.x),
                height: Size::Fixed((edge.pos.y + edge.size.y - rect.pos.y).max(0.)),
                ..Default::default()
            },
            Layout::default(),
        );
        let height = if self.accounts.form.is_none() {
            let mut bounds = rect;
            bounds.pos.y -= self.accounts.scroll;
            let layout = self.draw_accounts_list(cx, bounds);
            let mut end = layout.end;
            if self.accounts.tip_ready {
                if let Some(tip) = self
                    .accounts
                    .tip_requested
                    .filter(|tip| self.setup_tip_visible(*tip))
                {
                    let h = self.setup_tip_height(cx, tip, bounds.size.x);
                    let card = Rect {
                        pos: dvec2(bounds.pos.x, end + 16.),
                        size: dvec2(bounds.size.x, h),
                    };
                    self.draw_setup_tip(cx, tip, card, rect);
                    end += 16. + h;
                }
            }
            let height = end - bounds.pos.y;
            self.accounts.layout = Some(layout);
            height
        } else {
            self.draw_account_editor(cx, rect);
            self.accounts.editor.content_height()
        };
        cx.end_turtle();
        let s = &mut self.accounts;
        s.overflow = (height + 16. - rect.size.y).max(0.);
        if std::mem::take(&mut s.reveal_progress) || s.scroll > s.overflow {
            s.scroll = s.overflow;
            self.area.redraw(cx);
        }
        let Some(prompt) = &s.prompt else { return };
        self.surface.color = Vec4f::from_u32(0x00000080);
        self.surface.draw_abs(cx, edge);
        let width = (frame.size.x - 64.).clamp(1., 420.);
        let measure = |cx: &mut Cx2d, font: &mut DrawText, text: &str| {
            chrome::notice_lines(text, width, |line| {
                font.layout(cx, 0., 0., None, false, Align::default(), line)
                    .size_in_lpxs
                    .width as f64
            })
            .len() as f64
                * 20.
        };
        let (title, message, mut choices) = match prompt {
            Confirmation::Remove(p) => (
                &p.title,
                &p.message,
                p.choices()
                    .iter()
                    .map(|&choice| (Choice::Remove(choice), p.label(choice)))
                    .collect::<Vec<_>>(),
            ),
            Confirmation::Refresh { title, message, .. } => {
                (title, message, vec![(Choice::Start, "Start")])
            }
        };
        choices.push((Choice::Cancel, "Cancel"));
        let buttons = choices
            .into_iter()
            .map(|(choice, label)| (choice, label, measure(cx, &mut self.counter, label) + 24.))
            .collect::<Vec<_>>();
        let height = measure(cx, &mut self.prompt_title, title)
            + measure(cx, &mut self.counter, message)
            + buttons.iter().map(|b| b.2).sum::<f64>()
            + 56.;
        let size = dvec2(width + 32., height);
        s.prompt_limit = (height + 32. - frame.size.y).max(0.);
        s.prompt_scroll = s.prompt_scroll.min(s.prompt_limit);
        let panel = Rect {
            pos: frame.pos
                + (frame.size - size) * 0.5
                + dvec2(0., s.prompt_limit * 0.5 - s.prompt_scroll),
            size,
        };
        s.prompt_panel = panel;
        self.suggestion_surface.color = Vec4f::from_u32(colors.popover);
        self.suggestion_surface.draw_abs(cx, panel);
        let mut pos = panel.pos + dvec2(16., 16.);
        pos.y += editor::wrapped(
            cx,
            &mut self.prompt_title,
            pos,
            width,
            colors.foreground,
            title,
        ) + 12.;
        pos.y += editor::wrapped(
            cx,
            &mut self.counter,
            pos,
            width,
            colors.muted_foreground,
            message,
        ) + 12.;
        s.choices.clear();
        for (choice, label, h) in buttons {
            s.choices.push((
                Rect {
                    pos,
                    size: dvec2(width, h),
                },
                choice,
            ));
            editor::wrapped(
                cx,
                &mut self.counter,
                pos + dvec2(0., 12.),
                width,
                match choice {
                    Choice::Remove(_) => colors.destructive,
                    Choice::Start => colors.primary,
                    Choice::Cancel => colors.foreground,
                },
                label,
            );
            pos.y += h;
        }
    }
}

#[test]
fn scrolling_long_account_confirmation_preserves_underlying_form() {
    let mut state = State {
        scroll: 80.,
        overflow: 110.,
        prompt: Some(Confirmation::Refresh {
            id: "test".into(),
            title: String::new(),
            message: String::new(),
        }),
        prompt_limit: 120.,
        ..Default::default()
    };
    state.scroll_by(200.);
    assert_eq!(state.prompt_scroll, 120.);
    assert_eq!(state.scroll, 80.);
    state.prompt = None;
    state.scroll_by(-90.);
    assert_eq!(state.scroll, 0.);
}

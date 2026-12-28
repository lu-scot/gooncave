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
#[derive(Clone, Copy)]
enum Choice {
    Remove(RemovalChoice),
    Start,
    Cancel,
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
    scroll: f64,
    overflow: f64,
    drag: Option<f64>,
    sync: bool,
    busy: bool,
    changed: bool,
    error: Option<String>,
    revision: usize,
    timer: Option<Timer>,
    prompt: Option<Confirmation>,
    prompt_scroll: f64,
    prompt_limit: f64,
    reveal_progress: bool,
    choices: Vec<(Rect, Choice)>,
}

impl State {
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
            revision: self.accounts.revision,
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
        if self.accounts.prompt.take().is_some() {
            self.area.redraw(cx);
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
            revision: self.accounts.revision,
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
        match action {
            A::Preset(i) => {
                if let Some(preset) = s.catalog.as_ref().and_then(|cat| cat.presets.get(i)) {
                    let form = Form::preset(preset);
                    self.account_page(cx, Some(form));
                }
            }
            A::Add | A::Save => self.submit_account(cx),
            A::Help(field) => s.editor.toggle_help(field),
            A::RefreshHelp => s.editor.toggle_refresh_help(),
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
            A::OptionHelp(setting) => s.editor.toggle_option_help(setting),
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
    fn account_tap(&mut self, cx: &mut Cx, frame: Rect, point: Vec2d, start: Vec2d) {
        let s = &mut self.accounts;
        let hit = |r: Rect| r.contains(point) && r.contains(start);
        if s.busy {
            return;
        }
        if s.prompt.is_some() {
            if let Some((_, choice)) = s.choices.iter().copied().find(|(r, _)| hit(*r)) {
                match (s.prompt.take(), choice) {
                    (Some(Confirmation::Remove(prompt)), Choice::Remove(choice)) => {
                        if let Some(action) = prompt.choose(choice) {
                            self.account_job(cx, Job::Write(action));
                        }
                    }
                    (Some(Confirmation::Refresh { id, .. }), Choice::Start) => {
                        self.site_refresh_command(cx, refresh::Command::Start(id))
                    }
                    _ => {}
                }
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
            if let Some((_, action)) = layout.favorites.iter().find(|(rect, _)| hit(*rect)) {
                let action = *action;
                self.favorites_action(cx, action);
            } else if layout.add.is_some_and(hit) {
                self.account_page(cx, Some(Form::add()));
            } else if let Some((_, i)) = layout.rows.iter().find(|(r, _)| hit(*r)) {
                if let Some(site) = s.sites.get(*i) {
                    let form = Form::edit(
                        site,
                        gooncave_core::browser::available() && site.browser_sign_in.is_some(),
                    );
                    let id = site.id.clone();
                    self.account_page(cx, Some(form));
                    self.account_job(cx, Job::Check(id));
                }
            }
        }
    }
    pub(super) fn accounts_input(&mut self, cx: &mut Cx, event: &Event) {
        if dismiss_requested(event) {
            self.account_back(cx);
            return;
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
            self.accounts.scroll_by(e.scroll.y);
            e.handled_y.set(true);
        } else {
            match event.hits(cx, self.area) {
                Hit::FingerDown(e) => self.accounts.drag = Some(e.abs.y),
                Hit::FingerMove(e) => {
                    if let Some(y) = self.accounts.drag.replace(e.abs.y) {
                        self.accounts.scroll_by(y - e.abs.y);
                    }
                }
                Hit::FingerUp(e) => {
                    if self.accounts.drag.take().is_some()
                        && e.is_over
                        && (e.abs - e.abs_start).length() < AXIS_THRESHOLD
                    {
                        self.account_tap(cx, self.area.rect(cx), e.abs, e.abs_start);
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
        self.surface.color = Vec4f::from_u32(colors.page);
        self.surface.draw_abs(cx, frame);
        self.info_label.color = Vec4f::from_u32(colors.foreground);
        self.empty_label.color = Vec4f::from_u32(colors.foreground);
        if frame.size.x >= chrome::WIDE {
            self.draw_navigation(cx, frame, Some(4));
        }
        let (title, back) = self.accounts.title();
        let title = title.to_owned();
        self.accounts.back = self.draw_accounts_header(cx, frame, &title, back);
        let rect = list::content(frame);
        cx.begin_turtle(
            Walk {
                abs_pos: Some(rect.pos),
                width: Size::Fixed(rect.size.x),
                height: Size::Fixed(rect.size.y),
                ..Default::default()
            },
            Layout::default(),
        );
        let height = if self.accounts.form.is_none() {
            let mut bounds = rect;
            bounds.pos.y -= self.accounts.scroll;
            let layout = self.draw_accounts_list(cx, bounds);
            let height = layout.end - bounds.pos.y;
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
        self.surface.draw_abs(cx, frame);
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

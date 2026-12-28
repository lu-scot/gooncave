mod data;
mod render;

use super::*;
pub(in crate::app) use data::{Job, Report};
use makepad_widgets::makepad_platform::OpenUrlInPlace;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Back,
    Open,
    Copy,
    Toggle,
    Reload,
    Description,
    Navigate(usize),
}

#[derive(Default)]
pub(in crate::app) struct Panel {
    pub(in crate::app) open: bool,
    token: u64,
    busy: bool,
    report: Option<Report>,
    issue: Option<data::Issue>,
    error: Option<String>,
    draft: String,
    field: Option<Rect>,
    targets: Vec<(Rect, Action)>,
    focus: Option<Action>,
    progress_scroll: f64,
    overflow: f64,
    drag: Option<f64>,
    screen: String,
}

impl Panel {
    fn scroll_by(&mut self, by: f64) {
        self.progress_scroll = (self.progress_scroll + by).clamp(0., self.overflow);
    }
}

impl Gallery {
    pub(super) fn open_report(&mut self, cx: &mut Cx) {
        let token = self.settings.report.token.wrapping_add(1);
        self.settings.report = Panel {
            token,
            open: true,
            ..Default::default()
        };
        self.report_request(cx, Job::Read);
        cx.set_key_focus(self.area);
    }

    pub(super) fn close_report(&mut self, cx: &mut Cx) {
        self.settings.report.open = false;
        self.settings.report.draft.clear();
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    fn report_request(&mut self, cx: &mut Cx, job: Job) {
        let panel = &mut self.settings.report;
        if !panel.busy {
            panel.busy = true;
            let token = panel.token;
            self.request(cx, Request::IssueReport(token, job));
            self.area.redraw(cx);
        }
    }

    pub(in crate::app) fn report_reply(
        &mut self,
        cx: &mut Cx,
        token: u64,
        result: Result<Report, String>,
    ) {
        let panel = &mut self.settings.report;
        if panel.token == token && panel.open {
            panel.busy = false;
            match result {
                Ok(report) => {
                    panel.report = Some(report);
                    panel.issue = None;
                    panel.error = None;
                }
                Err(error) => panel.error = Some(error),
            }
            self.area.redraw(cx);
        }
    }

    fn report_action(&mut self, cx: &mut Cx, action: Action) {
        let panel = &self.settings.report;
        match action {
            Action::Back => self.close_report(cx),
            Action::Navigate(index) => {
                self.close_report(cx);
                cx.action(RootAction::Navigate(index));
            }
            Action::Reload => self.report_request(cx, Job::Read),
            Action::Toggle => {
                if let Some(report) = &panel.report {
                    self.report_request(cx, Job::SetLogging(!report.logging));
                }
            }
            Action::Copy => {
                if let Some(report) = &panel.report {
                    cx.copy_to_clipboard(&report.body(&panel.draft, &panel.screen));
                    self.notices
                        .push_back(super::super::imports::Notice::Success(
                            "Report copied".into(),
                        ));
                }
            }
            Action::Open => {
                let url = panel.report.as_ref().map_or_else(
                    || data::address(None),
                    |report| report.issue(&panel.draft, &panel.screen).url,
                );
                cx.open_url(&url, OpenUrlInPlace::No);
            }
            Action::Description => cx.action(FocusDescription),
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn report_input(&mut self, cx: &mut Cx, event: &Event) {
        let panel = &mut self.settings.report;
        let over_field = |point| panel.field.is_some_and(|field| field.contains(point));
        if matches!(event, Event::MouseDown(e) if over_field(e.abs))
            || matches!(event, Event::TouchUpdate(e) if e.touches.iter().any(|t| over_field(t.abs)))
            || matches!(event, Event::KeyDown(_) if !cx.has_key_focus(self.area))
        {
            return;
        }
        let viewport = self.area.rect(cx);
        let action = match event {
            Event::Scroll(e) => {
                panel.scroll_by(e.scroll.y);
                None
            }
            Event::KeyDown(e) if e.key_code == KeyCode::Tab => {
                let n = panel.targets.len();
                if n != 0 {
                    let i = panel
                        .targets
                        .iter()
                        .position(|(_, a)| Some(*a) == panel.focus);
                    let i = if e.modifiers.shift {
                        (i.unwrap_or(0) + n - 1) % n
                    } else {
                        (i.unwrap_or(n - 1) + 1) % n
                    };
                    let (r, action) = panel.targets[i];
                    panel.focus = Some(action);
                    let above = (r.pos.y - viewport.pos.y).min(0.);
                    let below = (r.pos.y + r.size.y - viewport.pos.y - viewport.size.y).max(0.);
                    panel.scroll_by(above + below);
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
                    panel.drag = Some(e.abs.y);
                    cx.set_key_focus(self.area);
                    None
                }
                Hit::FingerMove(e)
                    if e.device.is_touch() && e.move_distance() >= super::super::AXIS_THRESHOLD =>
                {
                    if let Some(last) = panel.drag.replace(e.abs.y) {
                        panel.scroll_by(last - e.abs.y);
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
                        .targets
                        .iter()
                        .find(|(r, _)| r.contains(e.abs) && r.contains(e.abs_start))
                        .map(|&(_, action)| action)
                }
                _ => return,
            },
        };
        if let Some(action) = action {
            self.report_action(cx, action);
        }
        self.area.redraw(cx);
    }
}

#[derive(Clone, Debug)]
struct FocusDescription;

impl App {
    pub(in crate::app) fn report_field(&mut self, cx: &mut Cx, event: &Event, g: &mut Gallery) {
        let colors = g.palette();
        let panel = &mut g.settings.report;
        let viewport = g.area.rect(cx);
        let field = panel.field.filter(|r| {
            panel.open
                && g.settings.open
                && viewport.contains(r.pos)
                && viewport.contains(r.pos + r.size - dvec2(1., 1.))
        });
        let bar = self.ui.view(cx, ids!(report_text_bar));
        let input = self.ui.text_input(cx, ids!(report_text));
        if self.report_field != field {
            if field.is_some() && self.report_field.is_none() {
                super::super::style_field(cx, input.clone(), colors);
                input.set_text(cx, &panel.draft);
            }
            super::super::accounts::fields::place(cx, bar, field);
            self.report_field = field;
        }
        if !panel.open && !input.text().is_empty() {
            input.set_text(cx, "");
        }
        if let Event::Actions(actions) = event {
            if field.is_some() && input.changed(actions).is_some() {
                panel.draft = input.text();
                panel.issue = None;
                g.area.redraw(cx);
            }
            if field.is_some()
                && actions
                    .iter()
                    .any(|a| a.downcast_ref::<FocusDescription>().is_some())
            {
                input.set_key_focus(cx);
            }
        }
    }
}

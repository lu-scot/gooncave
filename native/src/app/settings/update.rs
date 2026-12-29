mod dialog;

use super::*;
use gooncave_core::app_update::{self, AppUpdate, Install};
use makepad_widgets::makepad_platform::OpenUrlInPlace;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Notes,
    Link(usize),
    Reveal((usize, usize)),
    Back,
    Cancel,
    Update,
    Restart,
    Releases,
}

#[derive(Default)]
pub(in crate::app) struct Panel {
    pub(in crate::app) checked: Option<AppUpdate>,
    pub(in crate::app) installing: bool,
    pub(in crate::app) error: Option<String>,
    notes: bool,
    timer: Option<Timer>,
    check_timer: Option<Timer>,
    last_check: Option<std::time::Instant>,
    paused: bool,
    dialog_scroll: f64,
    dialog_limit: f64,
    dialog_targets: Vec<(Rect, Action)>,
    dialog_focus: Option<Action>,
    dialog_focus_visible: bool,
    dialog_press: Option<Action>,
    dialog_drag: Option<f64>,
    dialog_body: Option<Rect>,
    dialog_links: Vec<String>,
    dialog_revealed: std::collections::HashSet<(usize, usize)>,
    pub(in crate::app) closed: Option<String>,
}

impl Panel {
    pub(in crate::app) fn notes_open(&self) -> bool {
        self.notes
    }

    pub(in crate::app) fn offer(&self) -> Option<&str> {
        self.checked
            .as_ref()
            .filter(|update| update.newer)?
            .latest
            .as_deref()
    }

    pub(in crate::app) fn notice(&self) -> Option<&str> {
        self.offer()
            .filter(|version| Some(*version) != self.closed.as_deref())
    }

    fn release_action(update: &AppUpdate) -> Action {
        if update.installs {
            Action::Update
        } else {
            Action::Releases
        }
    }

    fn release_notes(update: &AppUpdate) -> &str {
        if update.notes.trim().is_empty() {
            "This version has no notes."
        } else {
            &update.notes
        }
    }
}

impl Gallery {
    pub(in crate::app) fn open_update_notes(&mut self, cx: &mut Cx) {
        if self.settings.update.offer().is_none() {
            return;
        }
        let panel = &mut self.settings.update;
        panel.notes = true;
        panel.error = None;
        panel.dialog_scroll = 0.;
        panel.dialog_focus = Some(Action::Notes);
        panel.dialog_focus_visible = false;
        panel.dialog_press = None;
        panel.dialog_revealed.clear();
        if matches!(app_update::install_state(), Ok(Install::Installing { .. }))
            && panel.timer.is_none()
        {
            panel.timer = Some(cx.start_interval(0.5));
        }
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    pub(in crate::app) fn update_checked(
        &mut self,
        cx: &mut Cx,
        update: AppUpdate,
        closed: Option<String>,
    ) {
        self.settings.update.last_check = Some(std::time::Instant::now());
        self.settings.update.checked = Some(update);
        self.settings.update.closed = closed;
        if self.settings.update.notes && self.settings.update.offer().is_none() {
            self.update_action(cx, Action::Back);
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn update_tick(&mut self, cx: &mut Cx, event: &Event) {
        const CHECK_AFTER: std::time::Duration = std::time::Duration::from_secs(60 * 60);
        let panel = &mut self.settings.update;
        if matches!(event, Event::Pause | Event::Shutdown) {
            panel.paused = true;
            if let Some(timer) = panel.check_timer.take() {
                cx.stop_timer(timer);
            }
            return;
        }
        if matches!(event, Event::Resume) {
            panel.paused = false;
        }
        if panel.paused {
            return;
        }
        let fired = panel
            .check_timer
            .is_some_and(|timer| timer.is_event(event).is_some());
        if fired {
            if let Some(timer) = panel.check_timer.take() {
                cx.stop_timer(timer);
            }
        }
        if panel.check_timer.is_none() {
            let elapsed = panel
                .last_check
                .map_or(std::time::Duration::ZERO, |last| last.elapsed());
            if fired || elapsed >= CHECK_AFTER {
                self.request(cx, Request::UpdateCheck);
                self.settings.update.last_check = Some(std::time::Instant::now());
                self.settings.update.check_timer =
                    Some(cx.start_timeout(CHECK_AFTER.as_secs_f64()));
            } else {
                self.settings.update.check_timer =
                    Some(cx.start_timeout((CHECK_AFTER - elapsed).as_secs_f64()));
            }
        }
    }

    pub(in crate::app) fn update_installed(
        &mut self,
        cx: &mut Cx,
        result: Result<Install, String>,
    ) {
        let panel = &mut self.settings.update;
        panel.installing = false;
        if let Err(error) = result {
            panel.error = Some(error);
        }
        self.area.redraw(cx);
    }

    fn update_action(&mut self, cx: &mut Cx, action: Action) {
        match action {
            Action::Back | Action::Cancel => {
                let panel = &mut self.settings.update;
                panel.notes = false;
                panel.dialog_press = None;
                panel.dialog_drag = None;
                if let Some(timer) = panel.timer.take() {
                    cx.stop_timer(timer);
                }
            }
            Action::Update if !self.settings.update.installing => {
                self.settings.update.installing = true;
                self.settings.update.error = None;
                if self.settings.update.timer.is_none() {
                    self.settings.update.timer = Some(cx.start_interval(0.5));
                }
                self.request(cx, Request::UpdateInstall);
            }
            Action::Restart => {
                if let Err(error) = app_update::restart_into_update() {
                    self.settings.update.error = Some(error.to_string());
                }
            }
            Action::Releases => {
                if let Some(update) = &self.settings.update.checked {
                    cx.open_url(&update.url, OpenUrlInPlace::No);
                }
            }
            Action::Link(index) => {
                if let Some(url) = self.settings.update.dialog_links.get(index) {
                    cx.open_url(url, OpenUrlInPlace::No);
                }
            }
            Action::Reveal(id) => {
                self.settings.update.dialog_revealed.insert(id);
            }
            Action::Update | Action::Notes => {}
        }
        self.area.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> AppUpdate {
        AppUpdate {
            current: "1.0.0".into(),
            latest: Some(version.into()),
            newer: true,
            notes: String::new(),
            installs: false,
            url: "https://github.com/lu-scot/gooncave/releases".into(),
        }
    }

    #[test]
    fn preview_opens_release_notes_and_links_without_installing() {
        let mut update = release("v1.1.0");
        update.notes = "**New**\n- Gallery filters".into();
        assert_eq!(Panel::release_notes(&update), "**New**\n- Gallery filters");
        assert!(matches!(Panel::release_action(&update), Action::Releases));
        update.notes.clear();
        assert_eq!(Panel::release_notes(&update), "This version has no notes.");
        update.installs = true;
        assert!(matches!(Panel::release_action(&update), Action::Update));
    }

    #[test]
    fn closing_a_notice_keeps_settings_access_and_a_new_release_reopens_it() {
        let mut panel = Panel {
            checked: Some(release("v1.1.0")),
            closed: Some("v1.1.0".into()),
            ..Default::default()
        };
        assert_eq!(panel.offer(), Some("v1.1.0"));
        assert_eq!(panel.notice(), None);
        panel.checked = Some(release("v1.2.0"));
        assert_eq!(panel.notice(), Some("v1.2.0"));
        panel.checked.as_mut().unwrap().newer = false;
        assert_eq!(panel.offer(), None);
        assert_eq!(panel.notice(), None);
    }
}

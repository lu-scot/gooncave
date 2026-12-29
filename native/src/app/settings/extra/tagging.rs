use super::*;
use gooncave_core::db::Database;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::app) struct Status {
    available: bool,
    enabled: bool,
    model_bytes: u64,
    total: u64,
    completed: u64,
    state: String,
    downloaded_bytes: u64,
    failed: u64,
    error: Option<String>,
}

pub(in crate::app) enum Job {
    Status,
    Enable(bool),
}

impl Job {
    pub(in crate::app) async fn run(self, db: &Database) -> Result<Status, String> {
        let value = match self {
            Self::Status => gooncave_core::tagging_status(db).await,
            Self::Enable(enabled) => gooncave_core::set_tagging_enabled(db, enabled).await,
        }
        .map_err(|error| error.to_string())?;
        serde_json::from_value(value).map_err(|error| error.to_string())
    }
}

#[derive(Default)]
pub(super) struct State {
    status: Option<Result<Status, String>>,
    timer: Option<Timer>,
    paused: bool,
    busy: bool,
}

impl State {
    fn current(&self) -> Option<&Status> {
        self.status.as_ref()?.as_ref().ok()
    }
    pub(super) fn button(&self) -> &'static str {
        match self.current() {
            Some(s) if !s.available => "Unavailable",
            Some(s) if s.enabled => "Stop tagging",
            Some(_) => "Enable tagging",
            None if matches!(self.status, Some(Err(_))) => "Check tagging again",
            None => "Check again",
        }
    }
    pub(super) fn action(&self) -> Option<Action> {
        if self.busy {
            return None;
        }
        match &self.status {
            Some(Ok(s)) if s.available => Some(Action::Tagging(!s.enabled)),
            Some(Err(_)) => Some(Action::TaggingRetry),
            _ => None,
        }
    }
}

impl Gallery {
    pub(in crate::app) fn tagging_stop(&mut self, cx: &mut Cx) {
        let s = &mut self.settings.extra_ui.tagging;
        if let Some(timer) = s.timer.take() {
            cx.stop_timer(timer);
        }
        s.paused = false;
    }
    pub(in crate::app) fn tagging_event(&mut self, cx: &mut Cx, event: &Event) {
        let s = &mut self.settings.extra_ui.tagging;
        match event {
            Event::Pause => s.paused = true,
            Event::Resume => s.paused = false,
            _ => {}
        }
        if !(self.settings.open && self.settings.extra && !s.paused) {
            if let Some(timer) = s.timer.take() {
                cx.stop_timer(timer);
            }
            return;
        }
        if s.timer.is_none() {
            s.timer = Some(cx.start_interval(2.));
        } else if !s.timer.is_some_and(|timer| timer.is_event(event).is_some()) {
            return;
        }
        if !s.busy {
            s.busy = true;
            self.request(cx, Request::Tagging(Job::Status));
        }
    }
    pub(in crate::app) fn tagging_set(&mut self, cx: &Cx, enabled: bool) {
        let s = &mut self.settings.extra_ui.tagging;
        if s.busy {
            return;
        }
        s.busy = true;
        self.request(cx, Request::Tagging(Job::Enable(enabled)));
    }
    pub(in crate::app) fn tagging_retry(&mut self, cx: &Cx) {
        let s = &mut self.settings.extra_ui.tagging;
        if s.busy {
            return;
        }
        s.busy = true;
        self.request(cx, Request::Tagging(Job::Status));
    }
    pub(in crate::app) fn tagging_reply(&mut self, cx: &mut Cx, result: Result<Status, String>) {
        let s = &mut self.settings.extra_ui.tagging;
        s.busy = false;
        s.status = Some(result);
        self.area.redraw(cx);
    }
}

impl Status {
    fn lines(&self, debug: bool) -> Vec<String> {
        let mut lines = vec![format!(
            "Needs a {} download.",
            format_bytes(self.model_bytes)
        )];
        if !self.available {
            lines.push("This device cannot run the tagging model. Use Android, iPhone or a Linux computer with AVX2.".into());
            return lines;
        }
        let status = match self.state.as_str() {
            "downloading" => format!(
                "Downloading model: {} of {}.",
                format_bytes(self.downloaded_bytes),
                format_bytes(self.model_bytes)
            ),
            "loading" => "Loading model. Your library stays available.".into(),
            "starting" => "Starting automatic tagging…".into(),
            _ if !self.enabled => "Automatic tagging is off. Existing tags are kept.".into(),
            _ if debug => format!(
                "{} of {} files tagged.{}",
                self.completed,
                self.total,
                if self.state == "ready" {
                    " Waiting for new files."
                } else {
                    ""
                }
            ),
            _ => String::new(),
        };
        if !status.is_empty() {
            lines.push(status);
        }
        if self.failed > 0 {
            lines.push(format!(
                "{} files could not be tagged. Turn tagging off and on to retry.",
                self.failed
            ));
        }
        if let Some(error) = &self.error {
            lines.push(error.clone());
        }
        lines
    }
    fn progress(&self, debug: bool) -> Option<(u64, u64)> {
        if !self.available || !self.enabled {
            return None;
        }
        if matches!(self.state.as_str(), "starting" | "downloading" | "loading") {
            Some((
                self.downloaded_bytes.min(self.model_bytes),
                self.model_bytes,
            ))
        } else if debug && self.total > 0 {
            Some((self.completed.min(self.total), self.total))
        } else {
            None
        }
    }
}

#[derive(Default)]
pub(super) struct Layout {
    pub height: f64,
    lines: Vec<(f64, String)>,
    bar: Option<(f64, u64, u64)>,
    /// Offset of the "Open the Library" link line, shown when this device cannot tag.
    link: Option<f64>,
    error: bool,
}

impl Layout {
    pub(super) fn new(
        cx: &mut Cx2d,
        font: &mut DrawText,
        width: f64,
        state: &State,
        debug: bool,
    ) -> Self {
        let mut layout = Self::default();
        let messages = match &state.status {
            Some(Ok(status)) => status.lines(debug),
            Some(Err(error)) => {
                layout.error = true;
                vec![format!("Cannot read tagging status: {error}")]
            }
            None => vec!["Checking the optional model download…".into()],
        };
        for message in messages {
            for line in wrap(cx, font, &message, width) {
                layout.lines.push((layout.height, line.to_owned()));
                layout.height += DESCRIPTION_HEIGHT;
            }
        }
        if matches!(&state.status, Some(Ok(status)) if !status.available) {
            layout.link = Some(layout.height);
            layout.height += DESCRIPTION_HEIGHT;
        }
        if let Some((done, total)) = state
            .current()
            .and_then(|s| s.progress(debug))
            .filter(|(_, total)| *total > 0)
        {
            layout.bar = Some((layout.height + 6., done, total));
            layout.height += 16.;
        }
        layout.height += 12.;
        layout
    }
    pub(super) fn draw(
        &self,
        gallery: &mut Gallery,
        cx: &mut Cx2d,
        bounds: Rect,
        actions: &mut Vec<(Rect, Action)>,
        focus: Option<usize>,
    ) {
        let colors = gallery.palette();
        let at = bounds.pos + dvec2(52., bounds.size.y);
        gallery.empty_label.color = Vec4f::from_u32(if self.error {
            colors.destructive
        } else {
            colors.muted_foreground
        });
        for (y, line) in &self.lines {
            gallery.empty_label.draw_abs(cx, at + dvec2(0., *y), line);
        }
        if let Some(y) = self.link {
            let label = "Open the Library to add tags by hand.";
            let link_at = at + dvec2(0., y);
            let hit = rect(
                link_at,
                measure(cx, &mut gallery.empty_label, label),
                DESCRIPTION_HEIGHT,
            );
            gallery.empty_label.color = Vec4f::from_u32(colors.primary);
            gallery.empty_label.draw_abs(cx, link_at, label);
            gallery.pill(
                cx,
                rect(link_at + dvec2(0., DESCRIPTION_HEIGHT - 1.), hit.size.x, 1.),
                colors.primary,
            );
            if focus == Some(actions.len()) {
                gallery.focus_pill.draw_abs(cx, hit);
            }
            actions.push((hit, Action::Navigate(0)));
        }
        if let Some((y, done, total)) = self.bar {
            let width = (bounds.size.x - 72.).max(1.);
            let track = rect(at + dvec2(0., y), width, 6.);
            gallery.pill(cx, track, colors.button);
            if done > 0 {
                gallery.pill(
                    cx,
                    rect(track.pos, width * done as f64 / total as f64, 6.),
                    colors.primary,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;

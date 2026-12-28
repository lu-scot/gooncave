use super::*;
use gooncave_core::{self as core, FavoritesSyncPhase as Phase, FavoritesSyncStatus as Status};
const FOLDED_ERRORS: usize = 6;
const POLL_SECONDS: f64 = 2.;

#[derive(Clone, Copy)]
pub(in crate::app) enum Command {
    Start,
    Cancel,
    Read,
}
#[derive(Clone, Copy)]
pub(super) enum Action {
    Sync(Command),
    Expand,
}

impl Command {
    pub(in crate::app) async fn run(self, db: &core::db::Database) -> Result<Status, String> {
        use core::FavoritesSyncStart::{Busy, Started};
        match self {
            Self::Start => {
                core::start_favorites_sync(db, None, false)
                    .await
                    .map(|start| match start {
                        Started(s) | Busy(s) => s,
                    })
            }
            Self::Cancel => core::cancel_favorites_sync(db),
            Self::Read => core::favorites_sync_status(db),
        }
        .map_err(|e| e.to_string())
    }
}

#[derive(Default)]
pub(in crate::app) struct State {
    pub(in crate::app) has_sites: bool,
    status: Option<Status>,
    pending: Option<Command>,
    timer: Option<Timer>,
    error: Option<String>,
    pub(super) expanded: bool,
    started: bool,
}
impl State {
    pub(in crate::app) fn busy(&self) -> bool {
        self.started || self.pending.is_some() || self.running()
    }

    fn running(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|s| s.status == Phase::Running)
    }
}

fn percent(providers: impl Iterator<Item = (u64, u64)>) -> Option<f64> {
    let (read, total) = providers.fold((0., 0.), |(r, t), (processed, total)| {
        (r + processed.min(total) as f64, t + total as f64)
    });
    (total > 0.).then(|| (100. * read / total).round())
}
impl Gallery {
    pub(in crate::app) fn sync_library_favorites(&mut self, cx: &mut Cx) {
        if self.favorites.has_sites && !self.favorites.busy() {
            self.favorites_action(cx, Action::Sync(Command::Start));
        }
    }

    pub(super) fn favorites_action(&mut self, cx: &mut Cx, action: Action) {
        let s = &mut self.favorites;
        match action {
            Action::Expand => s.expanded = !s.expanded,
            Action::Sync(command) if s.pending.is_none() => {
                if let Some(t) = s.timer.take() {
                    cx.stop_timer(t);
                }
                s.pending = Some(command);
                s.error = None;
                self.request(cx, Request::Favorites(command));
            }
            _ => return,
        }
        self.area.redraw(cx);
    }
    pub(in crate::app) fn favorites_started(&mut self, cx: &mut Cx) {
        self.favorites.started = true;
        self.favorites_action(cx, Action::Sync(Command::Read));
    }
    pub(in crate::app) fn favorites_event(&mut self, cx: &mut Cx, event: &Event) {
        if self
            .favorites
            .timer
            .is_some_and(|t| t.is_event(event).is_some())
        {
            self.favorites.timer = None;
            self.favorites_action(cx, Action::Sync(Command::Read));
        }
    }
    pub(in crate::app) fn favorites_reply(&mut self, cx: &mut Cx, result: Result<Status, String>) {
        let s = &mut self.favorites;
        let command = s.pending.take();
        match result {
            Ok(status) => {
                if status.status != Phase::Running
                    && (s.started || s.running() || matches!(command, Some(Command::Start)))
                {
                    self.updated = true;
                }
                s.started = false;
                s.status = Some(status);
            }
            Err(error) => {
                if !self.accounts.open {
                    self.notices.push_back(imports::Notice::Error(format!(
                        "Could not sync favorites: {error}"
                    )));
                }
                s.error = Some(error);
            }
        }
        if s.started || s.running() {
            s.timer = Some(cx.start_timeout(POLL_SECONDS));
        }
        self.area.redraw(cx);
    }

    pub(super) fn draw_favorites(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        mut y: f64,
        hits: &mut Vec<(Rect, Action)>,
    ) -> f64 {
        let colors = self.palette();
        let s = &self.favorites;
        let left = bounds.pos.x;
        let width = bounds.size.x;
        let running = s.running();
        let mut x = left;
        for (label, cmd, ink) in [
            ("Sync favorites", Command::Start, colors.foreground),
            ("Cancel sync", Command::Cancel, colors.destructive),
        ] {
            if matches!(cmd, Command::Cancel) && !running {
                break;
            }
            let w = self
                .info_label
                .layout(cx, 0., 0., None, false, Align::default(), label)
                .size_in_lpxs
                .width as f64
                + 32.;
            if x > left && x + w > left + width {
                x = left;
                y += 44.;
            }
            let r = Rect {
                pos: dvec2(x, y),
                size: dvec2(w, 36.),
            };
            let enabled = !matches!(s.pending, Some(Command::Start | Command::Cancel))
                && (!running || matches!(cmd, Command::Cancel));
            self.capsule.color = Vec4f::from_u32(colors.button);
            self.capsule.draw_abs(cx, r);
            self.info_label.color = Vec4f::from_u32(if enabled {
                ink
            } else {
                colors.muted_foreground
            });
            self.info_label.draw_abs(cx, r.pos + dvec2(16., 7.), label);
            if enabled {
                hits.push((r, Action::Sync(cmd)));
            }
            x += w + 8.;
        }
        self.info_label.color = Vec4f::from_u32(colors.foreground);
        y += 44.;
        let mut text = |cx: &mut Cx2d, y: &mut f64, color: u32, label: &str| {
            *y += editor::wrapped(
                cx,
                &mut self.info_value,
                dvec2(left, *y),
                width,
                color,
                label,
            );
        };
        let muted = colors.muted_foreground;
        let danger = colors.destructive;
        if let Some(error) = &s.error {
            text(cx, &mut y, danger, &format!("Error: {error}"));
        }
        if matches!(s.pending, Some(Command::Start)) {
            text(cx, &mut y, muted, "Syncing favorites…");
        } else if let Some(status) = &s.status {
            if running {
                text(cx, &mut y, muted, &status.message);
                if let Some(pct) = status.progress.as_ref().and_then(|progress| {
                    percent(progress.providers.iter().map(|p| (p.processed, p.total)))
                }) {
                    y += 8.;
                    for (w, color) in [(width, colors.button), (width * pct / 100., 0x38bdf8ff)] {
                        if w > 0. {
                            self.surface.color = Vec4f::from_u32(color);
                            self.surface.draw_abs(
                                cx,
                                Rect {
                                    pos: dvec2(left, y),
                                    size: dvec2(w, 8.),
                                },
                            );
                        }
                    }
                    y += 8.;
                }
            } else {
                if matches!(status.status, Phase::Error | Phase::Cancelled) {
                    text(cx, &mut y, danger, &status.message);
                }
                if !status.results.is_empty() {
                    let added: u64 = status.results.iter().map(|p| p.added).sum();
                    let removed: u64 = status.results.iter().map(|p| p.removed).sum();
                    text(
                        cx,
                        &mut y,
                        muted,
                        &format!(
                            "Last sync {}: {added} added, {removed} removed",
                            info::local_date_time(&status.updated_at)
                        ),
                    );
                }
            }
            let mut count = 0;
            for p in &status.results {
                for error in &p.errors {
                    if s.expanded || count < FOLDED_ERRORS {
                        text(cx, &mut y, danger, &format!("{}: {error}", p.site_name));
                    }
                    count += 1;
                }
            }
            if count > FOLDED_ERRORS {
                let r = Rect {
                    pos: dvec2(left, y),
                    size: dvec2(110., 36.),
                };
                hits.push((r, Action::Expand));
                y += 8.;
                text(
                    cx,
                    &mut y,
                    colors.primary,
                    if s.expanded { "Show less" } else { "Show more" },
                );
                y += 8.;
            }
        }
        self.info_value.color = Vec4f::from_u32(muted);
        y + 24.
    }
}
#[test]
fn progress_uses_site_totals_and_caps_each_provider_before_combining() {
    assert_eq!(percent([(4, 0)].into_iter()), None);
    assert_eq!(percent([(9, 2), (1, 5), (100, 0)].into_iter()), Some(43.));
}

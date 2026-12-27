use super::*;
use gooncave_core::{
    self as core, SiteTagRefreshPhase as Phase, SiteTagRefreshProgress as Progress,
    SiteTagRefreshStart,
};
use imports::Notice;

const POLL_SECONDS: f64 = 2.;

#[derive(Clone)]
pub(in crate::app) enum Command {
    Start(String),
    Stop(String),
    Read,
}
pub(in crate::app) struct Outcome {
    progress: Progress,
    notice: Option<&'static str>,
}
impl Command {
    pub(in crate::app) async fn run(self, db: &core::db::Database) -> Result<Outcome, String> {
        let mut notice = None;
        let progress = match self {
            Self::Start(id) => match core::start_site_tag_refresh(db, id)
                .await
                .map_err(|e| e.to_string())?
                .ok_or("Site not found. Reload Accounts.")?
            {
                SiteTagRefreshStart::Busy(p) => {
                    notice = Some("A tag re-read is already running.");
                    p
                }
                SiteTagRefreshStart::Started(p) => p,
            },
            command => {
                if let Self::Stop(id) = command {
                    core::cancel_site_tag_refresh(db, &id).map_err(|e| e.to_string())?;
                }
                core::site_tag_refresh_progress(db).map_err(|e| e.to_string())?
            }
        };
        Ok(Outcome { progress, notice })
    }
}

#[derive(Default)]
pub(in crate::app) struct State {
    progress: Option<Progress>,
    timer: Option<Timer>,
    pending: Option<Command>,
    queued: Option<Command>,
}

impl State {
    pub(super) fn line(&self, id: &str) -> Option<(String, bool)> {
        let p = self
            .progress
            .as_ref()
            .filter(|p| p.site_id.as_deref() == Some(id))?;
        let running = p.status == Phase::Running;
        let prefix = if running {
            "Re-reading tags"
        } else {
            "Re-read"
        };
        let mut line = format!(
            "{prefix} {}/{} · {} updated",
            p.processed, p.total, p.updated
        );
        if p.failed > 0 {
            line.push_str(&format!(" · {} failed", p.failed));
        }
        if let Some(error) = &p.error {
            line.push_str(&format!(" · {error}"));
        }
        Some((line, running))
    }
}
impl Gallery {
    pub(super) fn site_refresh_command(&mut self, cx: &mut Cx, command: Command) {
        let state = &mut self.site_refresh;
        if state.pending.is_some() {
            if matches!(state.pending, Some(Command::Read)) && !matches!(command, Command::Read) {
                state.queued = Some(command);
            }
            return;
        }
        if let Some(timer) = state.timer.take() {
            cx.stop_timer(timer);
        }
        state.pending = Some(command.clone());
        self.request(cx, Request::SiteRefresh(command));
    }
    pub(in crate::app) fn site_refresh_event(&mut self, cx: &mut Cx, event: &Event) {
        if self
            .site_refresh
            .timer
            .is_some_and(|timer| timer.is_event(event).is_some())
        {
            self.site_refresh.timer = None;
            self.site_refresh_command(cx, Command::Read);
        }
    }
    pub(in crate::app) fn site_refresh_reply(
        &mut self,
        cx: &mut Cx,
        result: Result<Outcome, String>,
    ) {
        let state = &mut self.site_refresh;
        let command = state.pending.take();
        match result {
            Err(error) => self.notices.push_back(Notice::Error(error)),
            Ok(Outcome {
                progress: p,
                notice,
            }) => {
                if let Some(msg) = notice {
                    self.notices.push_back(Notice::Success(msg.into()));
                } else if let Some(Command::Start(id)) = command {
                    self.accounts.reveal_progress =
                        self.accounts.site().is_some_and(|site| site.id == id)
                            && self.accounts.scroll >= self.accounts.overflow;
                    if p.total == 0 {
                        if let Some(site) = self.accounts.sites.iter().find(|site| site.id == id) {
                            self.notices.push_back(Notice::Success(format!("Nothing to re-read for {}. Every post from this site already has its categories.",site.name)));
                        }
                    }
                }
                if p.updated > 0
                    && state.progress.as_ref().is_none_or(|old| {
                        p.started_at != old.started_at || p.updated != old.updated
                    })
                {
                    self.updated = true;
                }
                state.progress = Some(p);
            }
        }
        if let Some(command) = state.queued.take() {
            self.site_refresh_command(cx, command);
        } else if state
            .progress
            .as_ref()
            .is_some_and(|p| p.status == Phase::Running)
        {
            state.timer = Some(cx.start_timeout(POLL_SECONDS));
        }
        self.area.redraw(cx);
    }
}

#[test]
fn refresh_line_belongs_only_to_the_active_site_and_stop_disappears_on_completion() {
    let mut state = State {
        progress: Some(Progress {
            status: Phase::Running,
            site_id: Some("one".into()),
            processed: 3,
            total: 7,
            updated: 1,
            unchanged: 1,
            failed: 1,
            started_at: None,
            updated_at: String::new(),
            error: None,
        }),
        ..Default::default()
    };
    assert!(state.line("other").is_none());
    assert_eq!(
        state.line("one"),
        Some(("Re-reading tags 3/7 · 1 updated · 1 failed".into(), true))
    );
    state.progress.as_mut().unwrap().status = Phase::Done;
    assert_eq!(
        state.line("one"),
        Some(("Re-read 3/7 · 1 updated · 1 failed".into(), false))
    );
}

#[tokio::test]
async fn empty_refresh_has_no_targets_and_disabled_site_never_starts() {
    let root = tempfile::tempdir().unwrap();
    let db =
        core::db::Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
    let site=crate::accounts::create(&db,serde_json::json!({"name":"Local","engine":"e621","baseUrl":"https://site.example.invalid","enabled":false})).await.unwrap();
    assert!(Command::Start(site.id.clone()).run(&db).await.is_err());
    assert_eq!(
        Command::Read.run(&db).await.unwrap().progress.status,
        Phase::Idle
    );
    crate::accounts::update(&db, site.id.clone(), serde_json::json!({"enabled":true}))
        .await
        .unwrap();
    let result = Command::Start(site.id.clone()).run(&db).await.unwrap();
    assert_eq!(result.progress.total, 0);
    assert_eq!(result.progress.site_id, Some(site.id));
}

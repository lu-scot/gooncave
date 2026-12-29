pub(super) mod backup;
pub(super) mod device_sync;
mod extra;
pub(super) mod file_sources;
mod matching;
pub(super) mod report;
mod root;
pub(in crate::app) mod shortcuts;
pub(super) mod storage;
pub(in crate::app) mod update;
pub(super) use extra::quality::Quality;
pub(super) use extra::tagging;
pub(super) use root::Action as RootAction;

use super::{App, Gallery, Order, Request};
use crate::viewer::DoubleTap;
use gooncave_core::{apply_settings, db::Database, set_trash_enabled, TRASH_DAYS};
use makepad_widgets::*;
use serde_json::json;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Statistics(bool),
    Columns(usize),
    FullscreenActions(bool),
    PullFullscreen(bool),
    DoubleTap(DoubleTap),
    VideoSkip(u32),
    StackDuplicates(bool),
    KeepBestQuality(bool),
    DeleteAddedPhotos(bool),
    DebugInfo(bool),
    CacheLimit(u64),
    Stars(bool),
    AutoVote(bool),
    Trash(bool),
    History(bool),
}

impl Change {
    pub async fn save(self, db: &Database) -> Result<Self, String> {
        let patch = match self {
            Self::Statistics(allowed) => {
                return gooncave_core::save_statistics_choice(db, allowed)
                    .await
                    .map(Self::Statistics)
                    .map_err(|e| e.to_string())
            }
            Self::History(enabled) => {
                return gooncave_core::set_explore_history_enabled(db, enabled)
                    .await
                    .map(|_| self)
                    .map_err(|e| e.to_string())
            }
            Self::Trash(enabled) => {
                return set_trash_enabled(db, enabled)
                    .await
                    .map(|_| self)
                    .map_err(|e| e.to_string())
            }
            Self::Columns(value) => json!({"maxGridColumns":value}),
            Self::StackDuplicates(value) => json!({"exploreStackDuplicates":value}),
            Self::KeepBestQuality(value) => json!({"keepBestQuality":value}),
            Self::DeleteAddedPhotos(value) => json!({"deleteAddedPhotos":value}),
            Self::DebugInfo(value) => json!({"debugInfo":value}),
            Self::CacheLimit(value) => json!({"cacheLimitGb":value}),
            Self::FullscreenActions(value) => json!({"fullscreenActions":value}),
            Self::PullFullscreen(value) => json!({"pullFullscreen":value}),
            Self::DoubleTap(value) => json!({"doubleTap":value}),
            Self::VideoSkip(value) => json!({"videoSkipSeconds":value}),
            Self::Stars(enabled) => json!({"starsEnabled":enabled}),
            Self::AutoVote(enabled) => json!({"autoVoteOnFavorite":enabled}),
        };
        apply_settings(db, "extra".into(), patch)
            .await
            .map(|_| self)
            .map_err(|e| e.to_string())
    }
}

#[derive(Default)]
pub(super) struct Panel {
    pub open: bool,
    pub(super) appearance: bool,
    pub(super) open_extra: bool,
    pub(super) extra: bool,
    pub(super) from_trash: bool,
    root: root::Root,
    pub(super) matching: matching::Matching,
    pub(super) backup: backup::Backup,
    pub(super) file_sources: file_sources::FileSources,
    pub(super) report: report::Panel,
    pub(in crate::app) update: update::Panel,
    pub(super) shortcuts: shortcuts::Shortcuts,
    storage: storage::Storage,
    device_sync: device_sync::DeviceSync,
    extra_ui: extra::Extra,
    pub tracking: bool,
    pub statistics: Option<bool>,
    pub keep_best_quality: bool,
    pub delete_added_photos: bool,
    pub quality: Option<Result<Box<Quality>, String>>,
    pub quality_busy: bool,
    quality_timer: Option<Timer>,
    quality_paused: bool,
    pub debug_info: bool,
    pub cache_usage: Option<Result<u64, String>>,
    pub cache_limit: u64,
    pub fullscreen_actions: bool,
    pub pull_fullscreen: bool,
    pub double_tap: DoubleTap,
    pub video_skip: u32,
    confirming: bool,
    pub pending: usize,
    pub saved: Vec<Result<Change, String>>,
    error: Option<String>,
}

impl Gallery {
    fn quality_event(&mut self, cx: &mut Cx, event: &Event) {
        let s = &mut self.settings;
        match event {
            Event::Pause => s.quality_paused = true,
            Event::Resume => s.quality_paused = false,
            _ => {}
        }
        if !(s.open && s.extra && s.keep_best_quality && s.debug_info && !s.quality_paused) {
            if let Some(timer) = s.quality_timer.take() {
                cx.stop_timer(timer);
            }
            if s.quality.take().is_some() {
                self.area.redraw(cx);
            }
            return;
        }
        if s.quality_timer.is_none() {
            s.quality_timer = Some(cx.start_interval(2.));
        } else if !s
            .quality_timer
            .is_some_and(|timer| timer.is_event(event).is_some())
        {
            return;
        }
        if !s.quality_busy {
            s.quality_busy = true;
            self.request(cx, Request::QualityProgress);
        }
    }

    fn refresh_cache_usage(&mut self, cx: &Cx) {
        self.settings.cache_usage = None;
        if self.settings.debug_info && self.settings.extra {
            self.request(cx, Request::CacheUsage);
        }
    }

    fn apply_setting(&mut self, cx: &mut Cx, change: Change) {
        match change {
            Change::Statistics(allowed) => self.settings.statistics = Some(allowed),
            Change::History(enabled) => self.settings.tracking = enabled,
            Change::StackDuplicates(value) => self.explore_stack_duplicates = value,
            Change::KeepBestQuality(value) => self.settings.keep_best_quality = value,
            Change::DeleteAddedPhotos(value) => self.settings.delete_added_photos = value,
            Change::DebugInfo(value) => {
                self.settings.debug_info = value;
                self.refresh_cache_usage(cx);
            }
            Change::CacheLimit(gb) => {
                self.settings.cache_limit = gb;
                self.refresh_cache_usage(cx);
            }
            Change::FullscreenActions(value) => self.settings.fullscreen_actions = value,
            Change::PullFullscreen(value) => self.settings.pull_fullscreen = value,
            Change::DoubleTap(action) => self.settings.double_tap = action,
            Change::VideoSkip(seconds) => self.settings.video_skip = seconds,
            Change::Trash(enabled) => self.trash.enabled = Some(enabled),
            Change::Columns(columns) => {
                self.max_columns = columns;
                self.grid = None;
                self.area.redraw(cx);
            }
            Change::AutoVote(enabled) => self.post_favorites.auto_vote = enabled,
            Change::Stars(enabled) => {
                self.stars_enabled = enabled;
                if !enabled && self.query.order == Order::Stars {
                    let mut query = self.query.clone();
                    query.order = Order::Newest;
                    self.close_viewer(cx, false);
                    self.search(cx, query);
                }
            }
        }
    }
}

impl Gallery {
    pub(super) fn open_setup_destination(&mut self, cx: &mut Cx, tip: super::setup_hint::Tip) {
        use super::setup_hint::Tip;
        if tip == Tip::Blacklist {
            self.open_blacklist(cx);
            return;
        }
        self.accounts.open = false;
        if self.explore.open {
            self.close_explore(cx);
        }
        self.chrome.close_overlay(false);
        self.completion.dismiss(cx, true);
        self.settings.open = true;
        self.settings.extra = false;
        match tip {
            Tip::Sources => self.open_file_sources(cx),
            Tip::Backup => self.open_backup(cx),
            Tip::Matching => self.open_matching(cx),
            Tip::Extra => self.open_extra_settings(cx),
            Tip::Blacklist => unreachable!(),
        }
    }

    fn open_extra_settings(&mut self, cx: &mut Cx) {
        self.dismiss_setup_hint(cx, super::setup_hint::Tip::Extra);
        self.tagging_stop(cx);
        self.settings.extra = true;
        self.refresh_cache_usage(cx);
        self.settings.extra_ui = extra::Extra::default();
        self.area.redraw(cx);
    }
}

impl App {
    fn navigate_from_settings(&self, cx: &mut Cx, g: &mut Gallery, i: usize) {
        g.tagging_stop(cx);
        use super::explore::Feed;
        g.settings.open = false;
        g.settings.extra = false;
        g.settings.root = root::Root::default();
        self.ui.widget(cx, ids!(bottom_bar)).set_visible(cx, true);
        match i {
            1 => g.open_explore(cx, None),
            2 => g.open_feed(cx, None, Feed::Subscriptions),
            3 => g.open_feed(cx, None, Feed::History),
            _ => g.area.redraw(cx),
        }
    }

    pub(super) fn settings_events(&self, cx: &mut Cx, event: &Event, g: &mut Gallery) -> bool {
        let opening = !g.settings.open;
        if opening {
            g.quality_event(cx, event);
            g.tagging_event(cx, event);
            if !std::mem::take(&mut g.chrome.settings) {
                return false;
            }
            g.chrome.close_overlay(false);
            if !g.ready {
                return true;
            }
            if g.explore.open {
                g.close_explore(cx);
            }
            g.settings.open = true;
            g.settings.extra = std::mem::take(&mut g.settings.open_extra);
            if g.settings.extra {
                g.dismiss_setup_hint(cx, super::setup_hint::Tip::Extra);
            }
            g.refresh_cache_usage(cx);
            if !g.settings.extra {
                g.settings.extra_ui = extra::Extra::default();
            }
            g.settings.error = None;
            g.completion.dismiss(cx, true);
            g.selection.cancel(cx);
            g.points.clear();
            cx.set_key_focus(g.area);
            self.ui.widget(cx, ids!(toolbar)).set_visible(cx, false);
            self.ui.widget(cx, ids!(bottom_bar)).set_visible(cx, false);
            g.area.redraw(cx);
        }
        if !g.settings.saved.is_empty() {
            for result in std::mem::take(&mut g.settings.saved) {
                g.settings.pending = g.settings.pending.saturating_sub(1);
                match result {
                    Ok(change) => g.apply_setting(cx, change),
                    Err(message) => g.settings.error = Some(message),
                }
            }
            g.area.redraw(cx);
        }
        g.quality_event(cx, event);
        g.tagging_event(cx, event);
        if g.settings.matching.open {
            g.matching_timer(cx, event);
        }
        let mut close = !opening && super::dismiss_requested(event);
        if g.settings.report.open && close {
            g.close_report(cx);
            return true;
        }
        if g.settings.file_sources.open && close {
            g.close_file_sources(cx);
            return true;
        }
        if g.settings.backup.open && close {
            if g.sync_confirm(cx, false) {
                return true;
            }
            if g.settings.storage.confirm.take().is_some() {
                g.dialog = None;
                g.storage_request(cx, storage::Job::Read);
            } else if g.dismiss_sync_editor(cx) {
                return true;
            } else {
                g.close_backup(cx);
            }
            g.area.redraw(cx);
            return true;
        }
        if g.settings.appearance && close {
            g.settings.appearance = false;
            g.area.redraw(cx);
            return true;
        }
        if !g.settings.extra && close && g.chrome.drawer {
            g.chrome.close_overlay(true);
            close = false;
        }
        let frame = g.area.rect(cx);
        if g.chrome.animate(cx, event, frame) {
            g.area.redraw(cx);
        }
        if !g.settings.extra {
            if let Event::Actions(actions) = event {
                if let Some(action) = actions
                    .iter()
                    .find_map(|action| action.downcast_ref::<root::Action>().copied())
                {
                    match action {
                        root::Action::Appearance => {
                            g.settings.appearance = true;
                            g.welcome.reset_controls();
                            g.area.redraw(cx);
                            return true;
                        }
                        root::Action::Accounts => {
                            g.settings.open = false;
                            g.open_accounts(cx);
                            return true;
                        }
                        root::Action::Subscriptions => {
                            g.open_following(cx);
                            return true;
                        }
                        root::Action::Shortcuts => {
                            g.open_shortcuts(cx);
                            return true;
                        }
                        root::Action::Update => {
                            g.open_update_notes(cx);
                            return true;
                        }
                        root::Action::Report => {
                            g.open_report(cx);
                            return true;
                        }
                        root::Action::FileSources => {
                            g.open_file_sources(cx);
                            return true;
                        }
                        root::Action::Backup => {
                            g.open_backup(cx);
                            return true;
                        }
                        root::Action::MatchingImages => {
                            g.open_matching(cx);
                            return true;
                        }
                        root::Action::Blacklist => {
                            g.open_blacklist(cx);
                            return true;
                        }
                        root::Action::Trash => {
                            g.settings.from_trash = true;
                            g.chrome.trash = true;
                            g.settings.open = false;
                            return false;
                        }
                        root::Action::Extra => {
                            g.open_extra_settings(cx);
                            g.tagging_event(cx, event);
                            return true;
                        }
                        root::Action::Navigate(i) => {
                            self.navigate_from_settings(cx, g, i);
                            return false;
                        }
                    }
                }
            }
            if g.settings.matching.open
                || g.settings.backup.open
                || g.settings.file_sources.open
                || g.settings.report.open
                || g.settings.shortcuts.open
            {
                return true;
            }
            if close && g.settings.pending == 0 {
                g.settings.open = false;
                g.settings.root = root::Root::default();
                self.ui.widget(cx, ids!(bottom_bar)).set_visible(cx, true);
                cx.set_key_focus(g.area);
                g.area.redraw(cx);
            }
            return g.settings.open;
        }
        use super::chrome::prompt::PromptAction;
        if g.settings.confirming {
            let confirm = matches!(event, Event::Actions(a) if PromptAction::Apply.clicked(a));
            let cancel =
                close || matches!(event, Event::Actions(a) if PromptAction::Cancel.clicked(a));
            if confirm || cancel {
                g.settings.confirming = false;
                g.dialog = None;
                if confirm && !cancel {
                    g.flush_reads(cx);
                    g.settings.pending += 1;
                    g.request(cx, Request::Save(Change::History(false)));
                }
                g.area.redraw(cx);
            }
            return true;
        }
        if close && g.settings.extra_ui.dismiss_picker() {
            g.area.redraw(cx);
            return true;
        }
        if let Event::Actions(actions) = event {
            if let Some(action) = actions
                .iter()
                .find_map(|action| action.downcast_ref::<extra::Action>().copied())
            {
                match action {
                    extra::Action::Back => close = true,
                    extra::Action::OpenReplacement(index) if g.settings.pending == 0 => {
                        if let Some(id) = g
                            .settings
                            .quality
                            .as_ref()
                            .and_then(|result| result.as_ref().ok())
                            .and_then(|q| q.file_id(index))
                        {
                            g.open_local_history_file(cx, id);
                        }
                    }
                    extra::Action::Navigate(i) if g.settings.pending == 0 => {
                        self.navigate_from_settings(cx, g, i);
                        return false;
                    }
                    extra::Action::Change(change) if g.settings.pending == 0 => {
                        g.settings.error = None;
                        if change == Change::History(false) {
                            g.settings.confirming = true;
                        } else {
                            g.settings.pending += 1;
                            g.request(cx, Request::Save(change));
                        }
                    }
                    extra::Action::Select(kind) if g.settings.pending == 0 => {
                        g.open_extra_picker(kind);
                    }
                    extra::Action::Tagging(enabled) => g.tagging_set(cx, enabled),
                    extra::Action::TaggingRetry => g.tagging_retry(cx),
                    #[cfg(target_os = "android")]
                    extra::Action::Lock(setting) => cx.action(setting),
                    extra::Action::Unavailable(name) => {
                        g.notices.push_back(super::imports::Notice::Error(format!(
                            "{name} is unavailable in the native preview. Open the installed app to use it."
                        )));
                    }
                    _ => {}
                }
                g.area.redraw(cx);
            }
        }
        if close && g.settings.pending == 0 {
            g.tagging_stop(cx);
            g.settings.extra = false;
            g.settings.extra_ui = extra::Extra::default();
            cx.set_key_focus(g.area);
            g.area.redraw(cx);
        }
        g.settings.open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::Preferences;

    #[tokio::test]
    async fn declining_survives_restart_and_changing_consent_never_creates_a_report() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let files = dir.path().join("files");
        let mut db = Database::open(&data, &files).unwrap();
        assert_eq!(Preferences::load(&db).await.unwrap().statistics, None);
        for allowed in [false, true, false] {
            Change::Statistics(allowed).save(&db).await.unwrap();
            drop(db);
            db = Database::open(&data, &files).unwrap();
            assert_eq!(
                Preferences::load(&db).await.unwrap().statistics,
                Some(allowed)
            );
            assert_eq!(db.profile().await.unwrap()["statistics"], allowed);
            let reports = db.call(|c| Ok(c.query_row("SELECT COUNT(*) FROM user_settings WHERE key IN ('activity.installation','activity.sent','activity.group')",[], |r|r.get::<_, i64>(0))?)).await.unwrap();
            assert_eq!(reports, 0);
        }
    }

    #[tokio::test]
    async fn history_switch_preserves_unread_filter_across_restarts() {
        use gooncave_core::ExploreReadPreferences;
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let files = dir.path().join("files");
        let db = Database::open(&data, &files).unwrap();
        db.call(|conn| {
            assert!(!ExploreReadPreferences::load(conn)?.unread_only);
            ExploreReadPreferences::save_unread(conn, true)
        })
        .await
        .unwrap();
        Change::History(false).save(&db).await.unwrap();
        drop(db);
        let db = Database::open(&data, &files).unwrap();
        let prefs = db
            .call(|conn| ExploreReadPreferences::load(conn))
            .await
            .unwrap();
        assert!(!prefs.tracking && prefs.unread_only);
        Change::History(true).save(&db).await.unwrap();
        db.call(|conn| {
            let prefs = ExploreReadPreferences::load(conn)?;
            assert!(prefs.tracking && prefs.unread_only);
            ExploreReadPreferences::save_unread(conn, false)?;
            assert!(!ExploreReadPreferences::load(conn)?.unread_only);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn changes_survive_reopening_and_invalid_columns_leave_preferences_intact() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let files = dir.path().join("files");
        let db = Database::open(&data, &files).unwrap();
        assert!(Preferences::load(&db).await.unwrap().auto_vote_on_favorite);
        assert!(Preferences::load(&db).await.unwrap().read_tracking_enabled);
        Change::History(false).save(&db).await.unwrap();
        Change::AutoVote(false).save(&db).await.unwrap();
        assert!(
            !Preferences::load(&db)
                .await
                .unwrap()
                .explore_stack_duplicates
        );
        assert!(!Preferences::load(&db).await.unwrap().keep_best_quality);
        Change::KeepBestQuality(true).save(&db).await.unwrap();
        Change::StackDuplicates(true).save(&db).await.unwrap();
        assert!(!Preferences::load(&db).await.unwrap().delete_added_photos);
        Change::DeleteAddedPhotos(true).save(&db).await.unwrap();
        Change::DebugInfo(true).save(&db).await.unwrap();
        Change::CacheLimit(0).save(&db).await.unwrap();
        assert!(Change::CacheLimit(2).save(&db).await.is_err());
        assert!(Preferences::load(&db).await.unwrap().fullscreen_actions);
        assert!(Preferences::load(&db).await.unwrap().pull_fullscreen);
        Change::PullFullscreen(false).save(&db).await.unwrap();
        Change::FullscreenActions(false).save(&db).await.unwrap();
        Change::DoubleTap(DoubleTap::Exit).save(&db).await.unwrap();
        Change::VideoSkip(15).save(&db).await.unwrap();
        Change::Stars(true).save(&db).await.unwrap();
        Change::Columns(3).save(&db).await.unwrap();
        Change::Trash(false).save(&db).await.unwrap();
        assert!(Change::Columns(13).save(&db).await.is_err());
        assert!(Change::VideoSkip(7).save(&db).await.is_err());
        drop(db);
        let db = Database::open(&data, &files).unwrap();
        let saved = Preferences::load(&db).await.unwrap();
        assert!(!saved.read_tracking_enabled);
        Change::History(true).save(&db).await.unwrap();
        assert!(Preferences::load(&db).await.unwrap().read_tracking_enabled);
        assert!(saved.stars_enabled);
        assert!(!saved.auto_vote_on_favorite);
        assert_eq!(saved.max_grid_columns, 3);
        assert_eq!(saved.double_tap, DoubleTap::Exit);
        assert!(!saved.fullscreen_actions);
        assert!(!saved.pull_fullscreen);
        assert_eq!(saved.cache_limit_gb, 0);
        assert!(saved.keep_best_quality);
        assert!(saved.delete_added_photos);
        assert!(saved.debug_info);
        assert!(saved.explore_stack_duplicates);
        assert_eq!(saved.video_skip_seconds, 15);
        assert!(!gooncave_core::trash_enabled(&db).await.unwrap());
        Change::Trash(true).save(&db).await.unwrap();
        assert!(gooncave_core::trash_enabled(&db).await.unwrap());
    }
}

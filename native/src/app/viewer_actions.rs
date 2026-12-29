use super::*;
use crate::appearance::{Page, Quick};
use chrono::{DateTime, Utc};
use gooncave_core::db::Database;
use serde::Deserialize;

const STAR_UNDO_SECONDS: f64 = 5.;
const DELETE_UNDO_SECONDS: f64 = 8.;

#[derive(Default)]
pub(super) struct State {
    pub(super) keep_all: bool,
    keeping: HashSet<String>,
    menu: bool,
    focus: Option<Action>,
    quit_after_write: bool,
    stopping_sync: bool,
    sync_stopped: bool,
    star: Option<PendingStar>,
    votes: HashMap<String, StarFields>,
    clock: Option<Timer>,
    delete: Option<PendingDelete>,
    deleting: HashSet<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct StarFields {
    stars: Option<i64>,
    #[serde(rename = "nextStarAt")]
    next: Option<String>,
}

struct PendingStar {
    id: String,
    timer: Timer,
    previous: StarFields,
}

struct PendingDelete {
    sha: String,
    change: trash::Change,
    timer: Timer,
    enabled: bool,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(super) struct Vote {
    #[serde(flatten)]
    pub(super) fields: StarFields,
    pub(super) error: Option<String>,
}

impl StarFields {
    pub(super) fn apply(&self, file: &mut File) {
        file.stars = self.stars;
        file.next_star_at.clone_from(&self.next);
    }
}

fn preview_star(file: &mut File, now: DateTime<Utc>) -> StarFields {
    let previous = StarFields {
        stars: file.stars,
        next: file.next_star_at.take(),
    };
    file.stars = Some(file.stars.unwrap_or_default().saturating_add(1));
    file.next_star_at = Some((now + chrono::Duration::days(1)).to_rfc3339());
    previous
}

pub(super) async fn vote(db: &Database, id: String) -> Result<Vote, String> {
    let value = gooncave_core::files::change_star(db, id, 1)
        .await
        .map_err(|error| error.to_string())?
        .ok_or("File not found")?;
    serde_json::from_value(value).map_err(|error| format!("Cannot read star status: {error}"))
}

pub(super) fn cooldown(next: Option<&str>, now: DateTime<Utc>) -> Option<i64> {
    let deadline = DateTime::parse_from_rfc3339(next?).ok()?;
    let remaining = (deadline.timestamp_millis() - now.timestamp_millis()) as f64;
    (remaining > 0.).then(|| (remaining / 3_600_000.).round().max(1.) as i64)
}

fn rect(pos: Vec2d, x: f64, y: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(x, y),
    }
}

pub(in crate::app) fn fullscreen_more_bounds(toggle: Rect) -> Rect {
    rect(
        toggle.pos - dvec2(toggle.size.x + 8., 0.),
        toggle.size.x,
        toggle.size.y,
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    More,
    GiveStar,
    Share,
    Keep,
    Delete,
    UndoStar,
    UndoDelete,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LibraryControl {
    Back,
    Fullscreen,
    Retry,
    Previous,
    Next,
    Action(Action),
}

impl LibraryControl {
    fn key(self) -> u64 {
        let index = match self {
            Self::Back => 0,
            Self::Fullscreen => 1,
            Self::Retry => 2,
            Self::Action(Action::More) => 3,
            Self::Action(Action::GiveStar) => 4,
            Self::Action(Action::Share) => 5,
            Self::Action(Action::Keep) => 6,
            Self::Action(Action::Delete) => 7,
            Self::Action(Action::UndoStar) => 8,
            Self::Action(Action::UndoDelete) => 9,
            Self::Previous => 10,
            Self::Next => 11,
        };
        live_id!(library_viewer_control).0.wrapping_add(index)
    }

    fn label(self, detail: &Detail) -> &'static str {
        match self {
            Self::Back => "Back to library",
            Self::Fullscreen if detail.fullscreen => "Exit fullscreen",
            Self::Fullscreen => "View fullscreen",
            Self::Retry => "Try again",
            Self::Previous => "Previous",
            Self::Next => "Next",
            Self::Action(Action::More) => "More actions",
            Self::Action(Action::GiveStar) => "Give a star",
            Self::Action(Action::Share) => "Share",
            Self::Action(Action::Keep) if detail.kept == Some(true) => "Remove from device",
            Self::Action(Action::Keep) => "Keep on device",
            Self::Action(Action::Delete) => "Delete file",
            Self::Action(Action::UndoStar | Action::UndoDelete) => "Undo",
        }
    }
}

fn visible_control_bounds(bounds: Rect, frame: Rect) -> Option<Rect> {
    let pos = dvec2(bounds.pos.x.max(frame.pos.x), bounds.pos.y.max(frame.pos.y));
    let end = bounds.pos + bounds.size;
    let limit = frame.pos + frame.size;
    let size = dvec2(end.x.min(limit.x), end.y.min(limit.y)) - pos;
    (size.x > 0. && size.y > 0.).then_some(Rect { pos, size })
}

struct Bounds {
    more: Rect,
    panel: Option<Rect>,
    shortcut: Option<(Action, Rect)>,
    rows: Vec<(Action, Rect)>,
}

impl Bounds {
    fn new(
        frame: Rect,
        detail: &Detail,
        file: &File,
        actions: &State,
        stars_enabled: bool,
        fullscreen_actions: bool,
        quick: Quick,
    ) -> Option<Self> {
        if detail.fullscreen && !fullscreen_actions {
            return None;
        }
        let edge = if frame.size.x >= 1024. { 24. } else { 20. };
        let more = if detail.fullscreen {
            fullscreen_more_bounds(detail.layout(frame, file).toggle)
        } else {
            rect(
                frame.pos + frame.size - dvec2(edge + 62., edge + 62.),
                62.,
                62.,
            )
        };
        let show_star = stars_enabled
            && (actions.star.is_some()
                || cooldown(file.next_star_at.as_deref(), Utc::now()).is_none());
        let pinned = if detail.fullscreen {
            None
        } else {
            match quick {
                Quick::Share => Some(Action::Share),
                Quick::Delete => Some(Action::Delete),
                Quick::Vote if show_star => Some(Action::GiveStar),
                Quick::Keep if !actions.keep_all => Some(Action::Keep),
                _ => None,
            }
        };
        let shortcut = pinned.map(|action| (action, rect(more.pos + dvec2(-56., 7.), 48., 48.)));
        let available = [
            show_star.then_some(Action::GiveStar),
            (!actions.keep_all).then_some(Action::Keep),
            Some(Action::Share),
            Some(Action::Delete),
        ];
        let options = available
            .into_iter()
            .flatten()
            .filter(|a| Some(*a) != pinned);
        let count = options.clone().count() as f64;
        let width = if !actions.keep_all && pinned != Some(Action::Keep) {
            210.
        } else {
            166.
        };
        let panel = (actions.menu && count > 0.).then(|| {
            rect(
                more.pos + dvec2(more.size.x - width, -(50. * count + 23.)),
                width,
                50. * count + 11.,
            )
        });
        let rows = panel
            .map(|p| {
                options
                    .enumerate()
                    .map(|(i, a)| {
                        (
                            a,
                            rect(p.pos + dvec2(6., 6. + i as f64 * 50.), width - 12., 48.),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            more,
            panel,
            shortcut,
            rows,
        })
    }

    fn focus(&self, current: Option<Action>, step: isize) -> Action {
        let n = self.rows.len();
        if n == 0 {
            return Action::More;
        }
        let index =
            current.and_then(|action| self.rows.iter().position(|(choice, _)| *choice == action));
        self.rows[index.map_or(if step < 0 { n - 1 } else { 0 }, |i| {
            (i as isize + step).rem_euclid(n as isize) as usize
        })]
        .0
    }

    fn target(&self, pos: Vec2d) -> Option<Action> {
        if self.more.contains(pos) {
            return Some(Action::More);
        }
        self.rows
            .iter()
            .chain(self.shortcut.iter())
            .find_map(|(a, r)| r.contains(pos).then_some(*a))
    }
}

fn shows_delete_undo(file: &File) -> bool {
    use gooncave_core::media::{detect_kind, MediaKind};
    file.media_type.as_deref() != Some("VIDEO")
        && !matches!(
            detect_kind(std::path::Path::new(&file.path)),
            Some(MediaKind::Video)
        )
}

fn undo_bounds(frame: Rect, fullscreen: bool, deleting: bool, also_star: bool) -> (Rect, Rect) {
    let width: f64 = if deleting { 213. } else { 158. };
    let bottom = if fullscreen { 116. } else { 24. } + if deleting && also_star { 52. } else { 0. };
    let bounds = rect(
        frame.pos + dvec2((frame.size.x - width) / 2., frame.size.y - bottom - 44.),
        width,
        44.,
    );
    let undo = rect(bounds.pos + dvec2(width - 63., 0.), 63., 44.);
    (bounds, undo)
}

impl Gallery {
    fn library_viewer_controls(&self, frame: Rect) -> Vec<(LibraryControl, Rect)> {
        let Some(detail) = self.detail.as_ref() else {
            return Vec::new();
        };
        if self.explore.open
            || self.settings.open
            || detail.sources.is_some()
            || self.trash.busy()
            || self.removing_tag()
            || self.tag_menu_open()
        {
            return Vec::new();
        }
        let Some(file) = self.files.get(detail.index) else {
            return Vec::new();
        };
        let mut controls = Vec::new();
        if !self.viewer_actions.menu {
            let layout = detail.layout(frame, file);
            if let Some(back) = layout.back {
                controls.push((LibraryControl::Back, back));
            }
            controls.push((LibraryControl::Fullscreen, layout.toggle));
            if let Some(retry) = detail.retry_original {
                controls.push((LibraryControl::Retry, retry));
            }
            if layout.back.is_some() {
                let sides = self.library_sides();
                for (control, side) in [(LibraryControl::Previous, -1), (LibraryControl::Next, 1)] {
                    if sides[nav_arrows::index(side)] {
                        controls.push((control, nav_arrows::control(layout.media, side)));
                    }
                }
            }
        }
        if let Some(bounds) = self.viewer_action_bounds(frame) {
            controls.push((LibraryControl::Action(Action::More), bounds.more));
            for &(action, rect) in bounds.rows.iter().chain(bounds.shortcut.iter()) {
                controls.push((LibraryControl::Action(action), rect));
            }
        }
        if self.viewer_actions.delete.is_some() {
            controls.push((
                LibraryControl::Action(Action::UndoDelete),
                undo_bounds(
                    frame,
                    detail.fullscreen,
                    true,
                    self.viewer_actions.star.is_some(),
                )
                .1,
            ));
        }
        if self.viewer_actions.star.is_some() {
            controls.push((
                LibraryControl::Action(Action::UndoStar),
                undo_bounds(frame, detail.fullscreen, false, false).1,
            ));
        }
        controls
            .into_iter()
            .filter_map(|(control, bounds)| {
                visible_control_bounds(bounds, frame).map(|r| (control, r))
            })
            .collect()
    }

    pub(in crate::app) fn library_viewer_semantics(
        &self,
        cx: &Cx,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, Role, States},
        };
        let Some(detail) = &self.detail else {
            return;
        };
        for (control, bounds) in self.library_viewer_controls(self.area.rect(cx)) {
            let label = if control == LibraryControl::Back && self.local_history_viewer() {
                "Back to History"
            } else {
                control.label(detail)
            };
            out.push((
                control.key(),
                None,
                Node {
                    role: Role::Button,
                    name: label.into(),
                    bounds: a11y::semantic_rect(bounds),
                    states: States::FOCUSABLE,
                    actions: Actions::PRESS,
                    ..Default::default()
                },
            ));
        }
    }

    pub(in crate::app) fn library_viewer_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        if request.action != Actions::PRESS {
            return ActionResult::Unhandled;
        }
        let frame = self.area.rect(cx);
        let key = cx.a11y.action_part_key(request.node);
        let Some((control, bounds)) = self
            .library_viewer_controls(frame)
            .into_iter()
            .find(|(control, _)| Some(control.key()) == key)
        else {
            return ActionResult::Unhandled;
        };
        match control {
            LibraryControl::Back => self.close(cx),
            LibraryControl::Fullscreen => {
                if let Some(detail) = &mut self.detail {
                    detail.toggle_fullscreen();
                }
            }
            LibraryControl::Retry => {
                if let Some(detail) = &mut self.detail {
                    detail.retry_failed_original();
                }
            }
            LibraryControl::Previous => self.step(cx, -1),
            LibraryControl::Next => self.step(cx, 1),
            LibraryControl::Action(_) => {
                let center = bounds.pos + bounds.size * 0.5;
                if !self.viewer_action_tap(cx, frame, center, center) {
                    return ActionResult::Unhandled;
                }
            }
        }
        self.area.redraw(cx);
        ActionResult::Handled
    }

    pub(in crate::app) fn viewer_menu_open(&self) -> bool {
        self.viewer_actions.menu
    }

    pub(super) fn viewer_file_hidden(&self, index: usize) -> bool {
        self.files
            .get(index)
            .is_some_and(|file| self.viewer_sha_hidden(&file.sha256))
    }

    pub(in crate::app) fn viewer_sha_hidden(&self, sha: &str) -> bool {
        self.viewer_actions
            .delete
            .as_ref()
            .is_some_and(|entry| entry.sha == sha)
            || self.viewer_actions.deleting.contains(sha)
    }

    pub(super) fn viewer_step_index(&self, from: usize, direction: isize) -> Option<usize> {
        if self.local_history_viewer() || direction == 0 {
            return None;
        }
        let (library, index) = self.library_step_origin(from);
        let mut index = index?;
        loop {
            index = index.checked_add_signed(direction)?;
            let file = library.get(index)?;
            if !self.viewer_sha_hidden(&file.sha256) {
                return Some(index);
            }
        }
    }

    /// Which arrows of the Library viewer lead to a file.
    pub(super) fn library_sides(&self) -> nav_arrows::Sides {
        self.detail.as_ref().map_or([false; 2], |detail| {
            [-1, 1].map(|side| self.viewer_step_index(detail.index, side).is_some())
        })
    }

    fn toggle_keep(&mut self, cx: &mut Cx) {
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        let Some(kept) = detail.kept else {
            return;
        };
        let file = &self.files[detail.index];
        if self.viewer_actions.keep_all || !self.viewer_actions.keeping.insert(file.sha256.clone())
        {
            return;
        }
        let sha = file.sha256.clone();
        let request = Request::SetKeep(file.id.clone(), sha.clone(), !kept);
        if !self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.send.send(request).is_ok())
        {
            self.keep_reply(
                cx,
                sha,
                Err("Library unavailable. Restart GoonCave.".into()),
            );
        }
    }

    pub(super) fn keep_reply(
        &mut self,
        cx: &mut Cx,
        sha: String,
        result: Result<gooncave_core::FileKeep, String>,
    ) {
        self.viewer_actions.keeping.remove(&sha);
        let current = self
            .detail
            .as_mut()
            .filter(|d| self.files[d.index].sha256 == sha);
        let active = current.is_some();
        let notice = match result {
            Ok(status) => {
                if let Some(detail) = current {
                    detail.kept = Some(status.kept);
                    if status.kept && detail.failed {
                        detail.failed = false;
                    }
                }
                self.updated = true;
                imports::Notice::Success(
                    if status.kept {
                        "Downloaded and kept on this device"
                    } else if status.location_type == "REMOTE" {
                        "No longer kept: removed from this device"
                    } else {
                        "No longer kept: it can be removed from this device to free space"
                    }
                    .into(),
                )
            }
            Err(error) => imports::Notice::Error(format!(
                "The file could not be kept on this device: {error}"
            )),
        };
        if active {
            self.close_viewer_menu();
        }
        self.notices.push_back(notice);
        self.area.redraw(cx);
        self.finish_viewer_quit(cx);
    }

    fn give_star(&mut self, cx: &mut Cx) {
        let Some(detail) = &self.detail else { return };
        let file = &mut self.files[detail.index];
        let now = Utc::now();
        if !self.stars_enabled
            || self.viewer_actions.star.is_some()
            || self.viewer_actions.votes.contains_key(&file.id)
            || cooldown(file.next_star_at.as_deref(), now).is_some()
        {
            return;
        }
        let timer = cx.start_timeout(STAR_UNDO_SECONDS);
        self.viewer_actions.star = Some(PendingStar {
            id: file.id.clone(),
            timer,
            previous: preview_star(file, now),
        });
        self.viewer_actions.menu = false;
        self.update_viewer_info(cx);
    }

    pub(super) fn library_star_pending(&self, id: &str) -> bool {
        self.viewer_actions.votes.contains_key(id)
            || self
                .viewer_actions
                .star
                .as_ref()
                .is_some_and(|star| star.id == id)
    }

    pub(super) fn can_give_library_star(&self, index: usize, now: DateTime<Utc>) -> bool {
        self.stars_enabled
            && self.files.get(index).is_some_and(|file| {
                !self.viewer_file_hidden(index)
                    && !self.library_star_pending(&file.id)
                    && cooldown(file.next_star_at.as_deref(), now).is_none()
            })
    }

    pub(super) fn give_library_star(&mut self, cx: &mut Cx, index: usize) {
        let now = Utc::now();
        if self.can_give_library_star(index, now) {
            let file = &mut self.files[index];
            let id = file.id.clone();
            let previous = preview_star(file, now);
            self.write_library_star(cx, id, previous);
        }
    }

    fn undo_viewer_star(&mut self, cx: &mut Cx) {
        let Some(star) = self.viewer_actions.star.take() else {
            return;
        };
        cx.stop_timer(star.timer);
        if let Some(file) = self.files.iter_mut().find(|f| f.id == star.id) {
            file.stars = star.previous.stars;
            file.next_star_at = star.previous.next;
        }
        self.update_viewer_info(cx);
    }

    pub(super) fn commit_viewer_star(&mut self, cx: &mut Cx) {
        self.viewer_actions.menu = false;
        if let Some(clock) = self.viewer_actions.clock.take() {
            cx.stop_timer(clock);
        }
        let Some(star) = self.viewer_actions.star.take() else {
            return;
        };
        cx.stop_timer(star.timer);
        self.write_library_star(cx, star.id, star.previous);
    }

    fn write_library_star(&mut self, cx: &mut Cx, id: String, previous: StarFields) {
        self.viewer_actions.votes.insert(id.clone(), previous);
        let sent = self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.send.send(Request::ViewerStar(id.clone())).is_ok());
        if !sent {
            self.viewer_star_reply(cx, id, Err("Library unavailable. Restart GoonCave.".into()));
        }
        self.area.redraw(cx);
    }

    pub(super) fn viewer_star_reply(
        &mut self,
        cx: &mut Cx,
        id: String,
        result: Result<Vote, String>,
    ) {
        let previous = self.viewer_actions.votes.remove(&id);
        let (values, message) = match result {
            Ok(vote) => {
                if vote.error.is_none() && self.query.order == Order::Stars {
                    self.refresh = true;
                }
                (Some(vote.fields), vote.error)
            }
            Err(error) => (previous, Some(error)),
        };
        if let Some(values) = values {
            for file in self
                .files
                .iter_mut()
                .chain(self.explore.local_history.library.iter_mut().flatten())
                .chain(self.library_navigation.library.iter_mut().flatten())
            {
                if file.id == id {
                    values.apply(file);
                }
            }
        }
        if let Some(error) = message {
            self.notices.push_back(imports::Notice::Error(format!(
                "Could not give the star: {error}"
            )));
        }
        self.update_viewer_info(cx);
        self.finish_viewer_quit(cx);
    }

    pub(super) fn update_viewer_info(&mut self, cx: &mut Cx) {
        if let Some(detail) = self
            .detail
            .as_mut()
            .filter(|_| self.welcome.appearance.shows(Section::Info))
        {
            detail.info = info::rows(
                &self.files[detail.index],
                detail.site_info.as_ref(),
                self.stars_enabled,
            );
        }
        self.area.redraw(cx);
    }

    fn ask_viewer_delete(&mut self, cx: &mut Cx) {
        self.viewer_actions.menu = false;
        let (Some(detail), Some(enabled)) = (&self.detail, self.trash.enabled) else {
            if self.detail.is_some() {
                self.notices.push_back(imports::Notice::Error(
                    "Trash settings are unavailable. Try again after the library loads.".into(),
                ));
            }
            return;
        };
        let file = &self.files[detail.index];
        self.trash.confirm = Some(trash::Change::Delete {
            files: vec![(file.id.clone(), file.sha256.clone())],
            enabled,
        });
        self.area.redraw(cx);
    }

    pub(super) fn stage_viewer_delete(&mut self, cx: &mut Cx, change: trash::Change) {
        let trash::Change::Delete { files, enabled } = &change else {
            return;
        };
        let Some((id, sha)) = files.first() else {
            return;
        };
        let enabled = *enabled;
        let sha = sha.clone();
        self.commit_viewer_delete(cx);
        self.track_local_history_delete(sha.clone(), id.clone());
        let timer = cx.start_timeout(DELETE_UNDO_SECONDS);
        self.viewer_actions.delete = Some(PendingDelete {
            sha,
            timer,
            change,
            enabled,
        });
        self.selection.ids.clear();
        if let Some(detail) = &self.detail {
            let next = self
                .viewer_step_index(detail.index, 1)
                .or_else(|| self.viewer_step_index(detail.index, -1));
            let (library, _) = self.library_step_origin(detail.index);
            if let Some(index) = next.filter(|&index| shows_delete_undo(&library[index])) {
                let fullscreen = detail.fullscreen;
                self.open_library_list_file(cx, index);
                if let Some(detail) = &mut self.detail {
                    detail.fullscreen = fullscreen;
                }
            } else {
                self.close(cx);
            }
        }
        self.area.redraw(cx);
    }

    fn commit_viewer_delete(&mut self, cx: &mut Cx) {
        let Some(entry) = self.viewer_actions.delete.take() else {
            return;
        };
        cx.stop_timer(entry.timer);
        self.viewer_actions.deleting.insert(entry.sha.clone());
        let sent = self.worker.as_ref().is_some_and(|worker| {
            worker
                .send
                .send(Request::ViewerDelete(entry.sha.clone(), entry.change))
                .is_ok()
        });
        if !sent {
            self.viewer_delete_reply(
                cx,
                entry.sha,
                Err("Library unavailable. Restart GoonCave.".into()),
            );
        }
        self.area.redraw(cx);
    }

    pub(super) fn viewer_delete_reply(
        &mut self,
        cx: &mut Cx,
        sha: String,
        result: Result<String, String>,
    ) {
        self.viewer_actions.deleting.remove(&sha);
        self.finish_local_history_delete(&sha, result.is_ok());
        match result {
            Ok(_) => {
                if self.trash.open {
                    self.refresh = true;
                    self.finish_viewer_quit(cx);
                    return;
                }
                self.remove_library_files(cx, |hash| hash == sha);
            }
            Err(error) => self
                .notices
                .push_back(imports::Notice::Error(format!("Delete failed: {error}"))),
        }
        self.area.redraw(cx);
        self.finish_viewer_quit(cx);
    }

    pub(super) fn remove_library_files(
        &mut self,
        cx: &mut Cx,
        deleted_hash: impl Fn(&str) -> bool,
    ) {
        let current = self.detail.as_ref().map(|d| self.files[d.index].id.clone());
        let before = self.files.len();
        self.files.retain(|f| !deleted_hash(&f.sha256));
        let library = self
            .explore
            .local_history
            .library
            .as_mut()
            .or(self.library_navigation.library.as_mut());
        let deleted = if let Some(library) = library {
            let before = library.len();
            library.retain(|f| !deleted_hash(&f.sha256));
            before - library.len()
        } else {
            before - self.files.len()
        };
        if let Some(total) = &mut self.total {
            *total = total.saturating_sub(deleted);
        }
        if let Some(id) = current {
            if let Some(index) = self.files.iter().position(|f| f.id == id) {
                if let Some(detail) = &mut self.detail {
                    detail.index = index;
                }
            } else {
                self.close(cx);
            }
        }
        // Thumbnail and page replies store indices from before deletion.
        self.revision = self.revision.wrapping_add(1);
        self.pending.clear();
        self.loading = false;
        self.grid = None;
        self.images.retain(|hash, _| !deleted_hash(hash));
        self.library_duplicates_requested = false;
        self.library_duplicates_pending = false;
        let library = self
            .explore
            .local_history
            .library
            .as_ref()
            .or(self.library_navigation.library.as_ref())
            .unwrap_or(&self.files);
        self.selection.reconcile(library);
    }

    pub(super) fn finish_viewer_quit(&mut self, cx: &mut Cx) {
        if self.viewer_actions.quit_after_write && !self.viewer_writes_pending() {
            self.viewer_actions.quit_after_write = false;
            if !self.stop_library_sync(cx) {
                cx.quit();
            }
        }
    }

    fn stop_library_sync(&mut self, cx: &mut Cx) -> bool {
        if self.worker.is_none() || self.viewer_actions.sync_stopped {
            return false;
        }
        if !self.viewer_actions.stopping_sync {
            self.viewer_actions.stopping_sync = true;
            self.flush_reads(cx);
            self.request(cx, Request::StopLibrarySync);
        }
        true
    }

    pub(super) fn library_sync_stopped(&mut self, cx: &mut Cx) {
        self.viewer_actions.sync_stopped = true;
        cx.quit();
    }

    fn viewer_writes_pending(&self) -> bool {
        !self.viewer_actions.keeping.is_empty()
            || !self.viewer_actions.votes.is_empty()
            || !self.viewer_actions.deleting.is_empty()
            || self.backup_in_progress()
            || self.storage_write_pending()
            || self.file_sources_write_pending()
    }

    pub(super) fn viewer_action_event(&mut self, cx: &mut Cx, event: &Event) {
        let quitting = matches!(event, Event::QuitRequested(_) | Event::Shutdown);
        if quitting
            || self
                .viewer_actions
                .star
                .as_ref()
                .is_some_and(|star| star.timer.is_event(event).is_some())
        {
            let menu = self.viewer_actions.menu;
            self.commit_viewer_star(cx);
            self.viewer_actions.menu = menu;
        }
        if quitting
            || self
                .viewer_actions
                .delete
                .as_ref()
                .is_some_and(|entry| entry.timer.is_event(event).is_some())
        {
            self.commit_viewer_delete(cx);
        }
        if self
            .viewer_actions
            .clock
            .is_some_and(|timer| timer.is_event(event).is_some())
        {
            self.viewer_actions.clock = None;
            self.update_viewer_info(cx);
        }
        if let Event::QuitRequested(quit) = event {
            if self.viewer_writes_pending() {
                self.viewer_actions.quit_after_write = true;
                quit.handled.set(true);
            } else if self.stop_library_sync(cx) {
                quit.handled.set(true);
            }
        }
        if self.viewer_actions.menu && event.back_pressed() {
            self.viewer_actions.menu = false;
            self.area.redraw(cx);
        }
    }

    fn viewer_action_bounds(&self, frame: Rect) -> Option<Bounds> {
        let detail = self.detail.as_ref()?;
        Bounds::new(
            frame,
            detail,
            &self.files[detail.index],
            &self.viewer_actions,
            self.stars_enabled,
            self.settings.fullscreen_actions,
            self.welcome.appearance.action(Page::File),
        )
    }

    pub(super) fn video_library_actions(&self, frame: Rect) -> super::video_overlay::Actions {
        let bounds = self.viewer_action_bounds(frame);
        super::video_overlay::Actions {
            menu: self.viewer_actions.menu,
            more: bounds.as_ref().map(|b| b.more),
            shortcut: bounds.and_then(|b| b.shortcut.map(|(_, r)| r)),
        }
    }

    pub(super) fn close_viewer_menu(&mut self) {
        self.viewer_actions.menu = false;
        self.viewer_actions.focus = None;
    }

    pub(in crate::app) fn viewer_action_hit(&self, frame: Rect, point: Vec2d) -> bool {
        self.viewer_action_bounds(frame).is_some_and(|bounds| {
            bounds.target(point).is_some()
                || bounds.panel.is_some_and(|panel| panel.contains(point))
        })
    }

    pub(super) fn viewer_action_key(&mut self, cx: &mut Cx, key: &KeyEvent) -> bool {
        if self.viewer_actions.menu && key.key_code == KeyCode::Escape {
            self.viewer_actions.menu = false;
            if self.viewer_actions.focus.is_some() {
                self.viewer_actions.focus = Some(Action::More);
            }
        } else {
            if !cx.has_key_focus(self.area)
                || key.is_repeat
                || key.modifiers.control
                || key.modifiers.logo
                || key.modifiers.alt
            {
                return false;
            }
            let bounds = self.viewer_action_bounds(self.area.rect(cx));
            if let Some(bounds) = bounds.filter(|_| {
                self.viewer_actions.menu
                    || self.detail.as_ref().is_some_and(|detail| detail.fullscreen)
            }) {
                match (self.viewer_actions.menu, key.key_code) {
                    (true, KeyCode::Tab | KeyCode::ArrowUp | KeyCode::ArrowDown) => {
                        let backwards = key.modifiers.shift || key.key_code == KeyCode::ArrowUp;
                        self.viewer_actions.focus = Some(
                            bounds.focus(self.viewer_actions.focus, if backwards { -1 } else { 1 }),
                        );
                    }
                    (false, KeyCode::Tab) => self.viewer_actions.focus = Some(Action::More),
                    (false, KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space)
                        if self.viewer_actions.focus == Some(Action::More) =>
                    {
                        self.viewer_actions.menu = true;
                        self.viewer_actions.focus = None;
                        if let Some(bounds) = self.viewer_action_bounds(self.area.rect(cx)) {
                            self.viewer_actions.focus = Some(bounds.focus(None, 1));
                        }
                    }
                    (true, KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space) => {
                        match self.viewer_actions.focus {
                            Some(Action::Share) => self.open_sources(cx),
                            Some(Action::Keep) => self.toggle_keep(cx),
                            Some(Action::GiveStar) => self.give_star(cx),
                            Some(Action::Delete) => self.ask_viewer_delete(cx),
                            _ => return false,
                        }
                    }
                    _ => return self.viewer_direct_key(cx, key),
                }
            } else {
                return self.viewer_direct_key(cx, key);
            }
        }
        self.area.redraw(cx);
        true
    }

    fn viewer_direct_key(&mut self, cx: &mut Cx, key: &KeyEvent) -> bool {
        use crate::app::settings::shortcuts::{Context, ShortcutAction};
        match self.shortcut_action(key, Context::Detail) {
            Some(ShortcutAction::Delete) => self.ask_viewer_delete(cx),
            Some(ShortcutAction::VoteUp) => self.give_star(cx),
            _ => return false,
        }
        self.area.redraw(cx);
        true
    }

    pub(super) fn viewer_action_tap(
        &mut self,
        cx: &mut Cx,
        frame: Rect,
        start: Vec2d,
        end: Vec2d,
    ) -> bool {
        if self.trash.busy() || self.removing_tag() || self.tag_menu_open() {
            return false;
        }
        let fullscreen = self.detail.as_ref().is_some_and(|d| d.fullscreen);
        let target = |pos| {
            if self.viewer_actions.delete.is_some()
                && self.main_page_or_detail()
                && undo_bounds(frame, fullscreen, true, self.viewer_actions.star.is_some())
                    .1
                    .contains(pos)
            {
                return Some(Action::UndoDelete);
            }
            if self.viewer_actions.star.is_some()
                && undo_bounds(frame, fullscreen, false, false).1.contains(pos)
            {
                return Some(Action::UndoStar);
            }
            self.viewer_action_bounds(frame)?.target(pos)
        };
        let action = target(end).filter(|action| target(start) == Some(*action));
        match action {
            Some(Action::More) => {
                self.viewer_actions.menu = !self.viewer_actions.menu;
                self.viewer_actions.focus = None;
            }
            Some(Action::Share) => self.open_sources(cx),
            Some(Action::Keep) => self.toggle_keep(cx),
            Some(Action::GiveStar) => self.give_star(cx),
            Some(Action::Delete) => self.ask_viewer_delete(cx),
            Some(Action::UndoStar) => self.undo_viewer_star(cx),
            Some(Action::UndoDelete) => {
                if let Some(entry) = self.viewer_actions.delete.take() {
                    cx.stop_timer(entry.timer);
                    self.finish_local_history_delete(&entry.sha, false);
                }
            }
            None if self.viewer_actions.menu => {
                self.viewer_actions.menu = false;
                self.viewer_actions.focus = None;
                if self.viewer_action_bounds(frame).is_none() {
                    return false;
                }
            }
            None => return false,
        }
        self.area.redraw(cx);
        true
    }

    fn main_page_or_detail(&self) -> bool {
        self.main_page() || self.detail.is_some() || self.local_history_delete_undo_visible()
    }

    pub(super) fn draw_viewer_actions(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let fullscreen = self.detail.as_ref().is_some_and(|d| d.fullscreen);
        if let Some(detail) = &self.detail {
            let file = &self.files[detail.index];
            let hours = cooldown(file.next_star_at.as_deref(), Utc::now());
            if hours.is_some() && self.viewer_actions.clock.is_none() {
                self.viewer_actions.clock = Some(cx.start_timeout(60.));
            }
            if let Some(bounds) = self.viewer_action_bounds(frame) {
                self.capsule.color = Vec4f::from_u32(if fullscreen {
                    0x2e2e2e9e
                } else {
                    colors.primary
                });
                self.capsule.draw_abs(cx, bounds.more);
                let size = if fullscreen { 17.6 } else { 24. };
                chrome::glyph(
                    cx,
                    &mut self.more_icon,
                    bounds.more.pos + (bounds.more.size - dvec2(size, size)) * 0.5,
                    size,
                    if fullscreen {
                        0xffffffff
                    } else {
                        colors.primary_foreground
                    },
                );
                if let Some(panel) = bounds.panel {
                    self.explore_menu_surface.draw_abs(cx, panel);
                }
                if self.viewer_actions.focus == Some(Action::More) {
                    self.focus_pill.draw_abs(cx, bounds.more);
                }
                for &(action, r) in bounds.rows.iter().chain(bounds.shortcut.iter()) {
                    let pinned = bounds.shortcut.is_some_and(|(a, _)| a == action);
                    let busy = self.viewer_actions.keeping.contains(&file.sha256);
                    let (icon, label, ink) = match action {
                        Action::GiveStar if hours.is_some() => (
                            &mut self.clock_icon,
                            format!("{}h", hours.unwrap()),
                            colors.foreground,
                        ),
                        Action::GiveStar => (
                            &mut self.star_icon,
                            "Give a star".into(),
                            if self.viewer_actions.votes.contains_key(&file.id) {
                                colors.muted_foreground
                            } else {
                                colors.foreground
                            },
                        ),
                        Action::Keep => {
                            let kept = detail.kept == Some(true);
                            let label = if busy {
                                "Updating device…"
                            } else if kept {
                                "Remove from device"
                            } else {
                                "Keep on device"
                            };
                            (
                                if kept {
                                    &mut self.extra_drive_icon
                                } else {
                                    &mut self.keep_icon
                                },
                                label.into(),
                                if busy || detail.kept.is_none() {
                                    colors.muted_foreground
                                } else {
                                    colors.foreground
                                },
                            )
                        }
                        Action::Share => (
                            &mut self.explore_share_icon,
                            "Share".into(),
                            colors.foreground,
                        ),
                        Action::Delete => (
                            &mut self.delete_icon,
                            "Delete file".into(),
                            if self.trash.enabled.is_none() {
                                colors.muted_foreground
                            } else if pinned {
                                colors.foreground
                            } else {
                                colors.destructive
                            },
                        ),
                        _ => unreachable!(),
                    };
                    if pinned {
                        self.capsule.color = Vec4f::from_u32(colors.muted);
                        self.capsule.draw_abs(cx, r);
                        chrome::glyph(cx, icon, r.pos + dvec2(12., 12.), 24., ink);
                    } else {
                        chrome::glyph(cx, icon, r.pos + dvec2(10., 14.), 20., ink);
                        self.bar_text.color = Vec4f::from_u32(ink);
                        self.bar_text.draw_abs(cx, r.pos + dvec2(44., 13.), &label);
                    }
                    if self.viewer_actions.focus == Some(action) {
                        self.focus_pill.draw_abs(cx, r);
                    }
                }
            }
        }
        if let Some(entry) = self
            .viewer_actions
            .delete
            .as_ref()
            .filter(|_| self.main_page_or_detail())
        {
            let label = if entry.enabled {
                "Moved to the trash"
            } else {
                "File deleted"
            };
            let (bounds, undo) =
                undo_bounds(frame, fullscreen, true, self.viewer_actions.star.is_some());
            self.draw_viewer_undo(cx, bounds, undo, label);
        }
        if self.viewer_actions.star.is_some() {
            let (bounds, undo) = undo_bounds(frame, fullscreen, false, false);
            self.draw_viewer_undo(cx, bounds, undo, "Star given");
        }
    }

    fn draw_viewer_undo(&mut self, cx: &mut Cx2d, bounds: Rect, undo: Rect, label: &str) {
        let colors = self.palette();
        let previous = self.empty_label.color;
        self.capsule.color = Vec4f::from_u32(colors.primary);
        self.capsule.draw_abs(cx, bounds);
        self.empty_label.color = Vec4f::from_u32(colors.primary_foreground);
        self.empty_label
            .draw_abs(cx, bounds.pos + dvec2(20., 13.), label);
        self.empty_label
            .draw_abs(cx, undo.pos + dvec2(13., 13.), "Undo");
        self.empty_label.color = previous;
        self.surface.color = Vec4f::from_u32(colors.primary_foreground);
        self.surface
            .draw_abs(cx, rect(undo.pos + dvec2(13., 29.), 26., 1.));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmed_deletions_remove_all_loaded_copies_without_reordering_the_rest() {
        let mut cx = Cx::new(Box::new(|_, _| {}));
        let mut gallery = cx.with_vm(Gallery::script_new);
        gallery.files = [
            ("first", "a"),
            ("removed", "deleted"),
            ("last", "b"),
            ("copy", "deleted"),
        ]
        .into_iter()
        .map(|(id, hash)| {
            serde_json::from_value(serde_json::json!({
                "id": id, "sha256": hash, "path": format!("{id}.png")
            }))
            .unwrap()
        })
        .collect();
        gallery.total = Some(4);
        gallery.scroll = 90.;
        gallery
            .selection
            .ids
            .extend(["removed".into(), "last".into()]);
        gallery.remove_library_files(&mut cx, |hash| hash == "deleted");
        let ids: Vec<_> = gallery.files.iter().map(|file| file.id.as_str()).collect();
        assert_eq!(ids, ["first", "last"]);
        assert_eq!(gallery.total, Some(2));
        assert_eq!(gallery.scroll, 90.);
        assert_eq!(gallery.selection.ids, HashSet::from(["last".into()]));
    }

    #[test]
    fn library_controls_have_distinct_keys_and_clip_to_the_window() {
        let controls = [
            LibraryControl::Back,
            LibraryControl::Fullscreen,
            LibraryControl::Retry,
            LibraryControl::Action(Action::More),
            LibraryControl::Action(Action::GiveStar),
            LibraryControl::Action(Action::Share),
            LibraryControl::Action(Action::Keep),
            LibraryControl::Action(Action::Delete),
            LibraryControl::Action(Action::UndoStar),
            LibraryControl::Action(Action::UndoDelete),
        ];
        let keys: HashSet<_> = controls.into_iter().map(LibraryControl::key).collect();
        assert_eq!(keys.len(), controls.len());
        let frame = rect(dvec2(10., 20.), 100., 80.);
        let clipped = visible_control_bounds(rect(dvec2(5., 90.), 30., 20.), frame).unwrap();
        assert_eq!(clipped.pos, dvec2(10., 90.));
        assert_eq!(clipped.size, dvec2(25., 10.));
        assert!(visible_control_bounds(rect(dvec2(10., 100.), 30., 20.), frame).is_none());
    }

    #[test]
    fn countdown_rounds_hours_and_disappears_at_deadline() {
        let now = DateTime::parse_from_rfc3339("2026-04-04T20:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(cooldown(Some("2026-04-05T20:00:00Z"), now), Some(24));
        assert_eq!(cooldown(Some("2026-04-04T20:00:01Z"), now), Some(1));
        assert_eq!(cooldown(Some("2026-04-04T20:00:00Z"), now), None);
        assert_eq!(cooldown(Some("invalid"), now), None);
    }

    #[test]
    fn optimistic_tile_star_can_restore_the_exact_previous_fields() {
        let mut file: File = serde_json::from_value(serde_json::json!({
            "id": "test", "sha256": "test", "path": "test.png", "stars": 2,
            "nextStarAt": "2025-01-01T00:00:00Z"
        }))
        .unwrap();
        let now = DateTime::parse_from_rfc3339("2025-01-02T00:00:00Z")
            .unwrap()
            .to_utc();
        let previous = preview_star(&mut file, now);
        assert_eq!(file.stars, Some(3));
        assert_eq!(cooldown(file.next_star_at.as_deref(), now), Some(24));
        previous.apply(&mut file);
        assert_eq!(file.stars, Some(2));
        assert_eq!(file.next_star_at.as_deref(), Some("2025-01-01T00:00:00Z"));
    }
    #[test]
    fn only_non_video_neighbors_can_keep_delete_undo_visible() {
        let file = |path, kind| {
            serde_json::from_value::<File>(serde_json::json!({
                "id": "a", "sha256": "a", "path": path, "mediaType": kind
            }))
            .unwrap()
        };
        assert!(shows_delete_undo(&file("a.png", "IMAGE")));
        assert!(!shows_delete_undo(&file("a.mp4", "IMAGE")));
        assert!(!shows_delete_undo(&file("managed-copy", "VIDEO")));
    }

    #[test]
    fn file_shortcut_moves_back_to_more_in_fullscreen_and_obeys_device_settings() {
        let file: File = serde_json::from_str(r#"{"id":"a","sha256":"a","path":"a"}"#).unwrap();
        let state = State {
            menu: true,
            ..Default::default()
        };
        for width in [390., 1024.] {
            let frame = rect(dvec2(0., 0.), width, 768.);
            for (choice, action) in [
                (Quick::Share, Action::Share),
                (Quick::Delete, Action::Delete),
                (Quick::Vote, Action::GiveStar),
                (Quick::Keep, Action::Keep),
            ] {
                let mut detail = Detail::default();
                let bounds =
                    Bounds::new(frame, &detail, &file, &state, true, true, choice).unwrap();
                let (_, r) = bounds.shortcut.unwrap();
                assert_eq!(bounds.target(r.pos + r.size * 0.5), Some(action));
                assert!(bounds.rows.iter().all(|(item, _)| *item != action));
                detail.fullscreen = true;
                let full = Bounds::new(frame, &detail, &file, &state, true, true, choice).unwrap();
                assert!(full.shortcut.is_none());
                assert!(full.rows.iter().any(|(item, _)| *item == action));
            }
            let all = State {
                menu: true,
                keep_all: true,
                ..Default::default()
            };
            for choice in [Quick::Vote, Quick::Keep, Quick::None] {
                let bounds =
                    Bounds::new(frame, &Detail::default(), &file, &all, false, true, choice)
                        .unwrap();
                assert!(bounds.shortcut.is_none());
                assert!(bounds
                    .rows
                    .iter()
                    .all(|(a, _)| !matches!(a, Action::GiveStar | Action::Keep)));
            }
        }
    }

    #[test]
    fn actions_keep_fullscreen_exit_reachable_at_both_widths() {
        let file: File = serde_json::from_str(r#"{"id":"a","sha256":"a","path":"a"}"#).unwrap();
        let state = State {
            keep_all: true,
            menu: true,
            ..Default::default()
        };
        for width in [390., 1024.] {
            let frame = rect(dvec2(0., 24.), width, 650.);
            let detail = Detail {
                fullscreen: true,
                ..Default::default()
            };
            let bounds =
                Bounds::new(frame, &detail, &file, &state, true, true, Quick::Share).unwrap();
            let toggle = detail.layout(frame, &file).toggle;
            assert_eq!(toggle.pos.x - (bounds.more.pos.x + bounds.more.size.x), 8.);
            assert_eq!(
                bounds.target(bounds.rows.last().unwrap().1.pos + dvec2(10., 10.)),
                Some(Action::Delete)
            );
            let bounds =
                Bounds::new(frame, &detail, &file, &state, false, true, Quick::Share).unwrap();
            assert!(!bounds.rows.iter().any(|(a, _)| *a == Action::GiveStar));
            assert_eq!(bounds.focus(None, 1), Action::Share);
            assert!(
                Bounds::new(frame, &detail, &file, &state, true, false, Quick::Share).is_none()
            );
            let normal = Detail::default();
            assert!(
                Bounds::new(frame, &normal, &file, &state, true, false, Quick::Share).is_some()
            );
        }
    }
}

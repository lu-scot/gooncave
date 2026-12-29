use super::{App, Gallery, Request};
use gooncave_core::{db::Database, files::import_paths};
use makepad_widgets::{
    makepad_platform::{
        clipboard_read::{ClipboardContent, ClipboardImage},
        event::TouchState,
        file_dialogs::{FileDialog, FileDialogAction},
    },
    *,
};
use serde::Deserialize;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const NOTICE_LIST: u64 = live_id!(notifications).0;
const NOTICE_MESSAGE: u64 = live_id!(notification_message).0;
const NOTICE_RETRY: u64 = live_id!(retry_failed_notice).0;

#[cfg(target_os = "android")]
pub(super) mod android;

#[derive(Deserialize, Default)]
struct Report {
    uploaded: Vec<Uploaded>,
    rejected: Vec<Refusal>,
    #[serde(default)]
    deleted: usize,
    #[serde(default, rename = "deleteError")]
    delete_error: Option<String>,
}
#[derive(Deserialize)]
struct Uploaded {
    name: String,
}
#[derive(Deserialize)]
struct Refusal {
    name: String,
    reason: String,
}

pub(super) enum Notice {
    Success(String),
    Pool {
        site: String,
        id: String,
        message: String,
    },
    Error(String),
    Pending(String),
    Retry(String, super::bulk::Batch),
    ExploreRetry(String, super::bulk::ExploreBatch),
}

impl Notice {
    pub(super) fn message(&self) -> &str {
        match self {
            Self::Success(message)
            | Self::Pool { message, .. }
            | Self::Error(message)
            | Self::Pending(message)
            | Self::Retry(message, _)
            | Self::ExploreRetry(message, _) => message,
        }
    }

    pub(super) fn duration(&self) -> f64 {
        if matches!(self, Self::Retry(..) | Self::ExploreRetry(..)) {
            10.
        } else {
            4.
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum NoticeFocus {
    List,
    Message,
    Retry,
}

impl NoticeFocus {
    fn tab(self, reverse: bool, retry: bool) -> Option<Self> {
        match (self, reverse) {
            (Self::List, false) | (Self::Retry, true) => Some(Self::Message),
            (Self::Message, true) => Some(Self::List),
            (Self::Message, false) if retry => Some(Self::Retry),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct NoticeInteraction {
    pointer: Option<Vec2d>,
    drag: Option<(Option<u64>, Vec2d, bool)>,
    started: Option<Instant>,
    remaining: Option<Duration>,
    pub(super) focus: Option<NoticeFocus>,
    expanded: bool,
    owns_key_focus: bool,
}

fn dismiss_swipe(delta: Vec2d) -> bool {
    const SWIPE_THRESHOLD: f64 = 45.;
    if delta.x.abs() >= delta.y.abs() {
        delta.x <= -SWIPE_THRESHOLD
    } else {
        delta.y >= SWIPE_THRESHOLD
    }
}

impl NoticeInteraction {
    fn reset_clock(&mut self) {
        self.started = None;
        self.remaining = None;
    }

    fn gesture(
        &mut self,
        id: Option<u64>,
        point: Vec2d,
        state: TouchState,
        bounds: Option<Rect>,
        dismissible: bool,
    ) -> (bool, bool) {
        if state == TouchState::Start {
            if dismissible && bounds.is_some_and(|r| r.contains(point)) {
                self.drag = Some((id, point, false));
            }
            return (false, false);
        }
        let Some((owner, start, moved)) = self.drag.as_mut() else {
            return (false, false);
        };
        if *owner != id {
            return (false, false);
        }
        let delta = point - *start;
        *moved |= delta.length() > 10.;
        let consumed = *moved;
        if matches!(state, TouchState::Stop | TouchState::Cancel) {
            self.drag = None;
            return (consumed, state == TouchState::Stop && dismiss_swipe(delta));
        }
        (consumed, false)
    }
}

pub(super) async fn add(db: &Database, paths: Vec<PathBuf>) -> Result<(bool, Vec<Notice>), String> {
    #[cfg(target_os = "android")]
    let report = android::import(db, paths).await?;
    #[cfg(not(target_os = "android"))]
    let report = read_paths(db, paths).await?;
    Ok(report.messages())
}

async fn read_paths(db: &Database, paths: Vec<PathBuf>) -> Result<Report, String> {
    let value = import_paths(db, paths).await.map_err(|e| e.to_string())?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

pub(super) async fn add_clipboard_image(
    db: &Database,
    image: ClipboardImage,
) -> Result<(bool, Vec<Notice>), String> {
    let staging =
        tempfile::tempdir_in(db.library().temp_dir()).map_err(|error| error.to_string())?;
    let stamp = chrono::Utc::now()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        .replace([':', '.'], "-");
    let path = staging.path().join(format!("pasted-{stamp}-1.png"));
    let output = path.clone();
    tokio::task::spawn_blocking(move || write_clipboard_image(&output, image))
        .await
        .map_err(|error| error.to_string())??;
    Ok(read_paths(db, vec![path]).await?.messages())
}

fn write_clipboard_image(path: &std::path::Path, image: ClipboardImage) -> Result<(), String> {
    let limit = gooncave_core::files::MAX_UPLOAD_BYTES;
    match image {
        ClipboardImage::Png(bytes) if !bytes.is_empty() && bytes.len() <= limit => {
            std::fs::write(path, bytes.as_slice()).map_err(|error| error.to_string())
        }
        ClipboardImage::Rgba {
            width,
            height,
            rgba,
        } if !rgba.is_empty() && rgba.len() <= limit => {
            let expected = (width as usize)
                .checked_mul(height as usize)
                .and_then(|pixels| pixels.checked_mul(4));
            if expected != Some(rgba.len()) {
                return Err("The clipboard picture has invalid dimensions.".into());
            }
            ::image::save_buffer_with_format(
                path,
                rgba.as_slice(),
                width,
                height,
                ::image::ColorType::Rgba8,
                ::image::ImageFormat::Png,
            )
            .map_err(|error| error.to_string())
        }
        _ => Err("The clipboard picture is empty or exceeds the file size limit.".into()),
    }
}

enum ClipboardImport {
    Paths(Vec<PathBuf>),
    Image(ClipboardImage),
}

fn clipboard_import(content: &ClipboardContent) -> Option<ClipboardImport> {
    let paths = content
        .files
        .iter()
        .map(|file| PathBuf::from(&file.path))
        .filter(|path| path.is_absolute())
        .collect::<Vec<_>>();
    if paths.is_empty() {
        content.image.clone().map(ClipboardImport::Image)
    } else {
        Some(ClipboardImport::Paths(paths))
    }
}

#[cfg(any(target_os = "ios", target_os = "android", test))]
pub(super) fn report(value: serde_json::Value) -> Result<(bool, Vec<Notice>), String> {
    serde_json::from_value::<Report>(value)
        .map(Report::messages)
        .map_err(|error| error.to_string())
}

impl Report {
    fn messages(self) -> (bool, Vec<Notice>) {
        let report = self;
        let count = report.uploaded.len();
        let mut messages = Vec::new();
        if count > 0 {
            messages.push(Notice::Success(if count == 1 {
                format!("Added {}", report.uploaded[0].name)
            } else {
                format!("Added {count} files")
            }));
        }
        for item in report.rejected {
            messages.push(Notice::Error(format!(
                "{} was not added: {}",
                item.name, item.reason
            )));
        }
        if let Some(error) = report.delete_error {
            messages.push(Notice::Error(format!(
                "The originals were not deleted from Photos: {error}"
            )));
        } else if report.deleted > 0 {
            messages.push(Notice::Success(if report.deleted == 1 {
                "Deleted the original from Photos".into()
            } else {
                format!("Deleted {} originals from Photos", report.deleted)
            }));
        }
        (count > 0, messages)
    }
}

pub(super) fn open_folder(db: &Database) -> Result<(), String> {
    let folder = db
        .library()
        .root
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !folder.is_dir() {
        return Err("Library folder unavailable".into());
    }
    let program = if cfg!(target_os = "windows") {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let status = std::process::Command::new(program)
        .arg(folder)
        .status()
        .map_err(|e| format!("Cannot open the library folder — {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Cannot open the library folder. Check the file manager.".into())
    }
}

impl Gallery {
    fn focus_notice(&mut self, cx: &mut Cx, focus: NoticeFocus) {
        if self.notice_interaction.focus.is_none()
            && self.area.is_valid(cx)
            && cx.next_key_focus() != self.area
        {
            cx.set_key_focus_from_user(self.area);
            self.notice_interaction.owns_key_focus = true;
        }
        self.notice_interaction.focus = Some(focus);
        self.notice_interaction.expanded = true;
        self.area.redraw(cx);
    }

    fn leave_notice_keyboard(&mut self, cx: &mut Cx) {
        if std::mem::take(&mut self.notice_interaction.owns_key_focus)
            && cx.next_key_focus() == self.area
        {
            cx.revert_key_focus();
        }
        self.notice_interaction.focus = None;
        self.notice_interaction.expanded = false;
    }

    pub(super) fn reset_notice(&mut self, cx: &mut Cx) {
        self.notice_interaction.reset_clock();
        self.leave_notice_keyboard(cx);
    }

    pub(super) fn notice_key(&mut self, cx: &mut Cx, event: &Event) -> bool {
        if self.chrome.notice.is_none() || self.chrome.drawer {
            self.leave_notice_keyboard(cx);
            return false;
        }
        let Event::KeyDown(key) = event else {
            return self.notice_interaction.focus.is_some()
                && matches!(
                    event,
                    Event::TextInput(_)
                        | Event::TextCopy(_)
                        | Event::TextCut(_)
                        | Event::ImeAction(_)
                );
        };
        if key.key_code == KeyCode::KeyT
            && key.modifiers.alt
            && !key.modifiers.control
            && !key.modifiers.logo
            && !key.modifiers.shift
        {
            self.focus_notice(cx, NoticeFocus::List);
            return true;
        }
        let Some(focus) = self.notice_interaction.focus else {
            return false;
        };
        match key.key_code {
            KeyCode::Tab => {
                let next = focus.tab(key.modifiers.shift, self.retry_notice_bounds().is_some());
                self.notice_interaction.focus = next;
                if next.is_none() {
                    self.leave_notice_keyboard(cx);
                }
            }
            KeyCode::Escape => self.notice_interaction.expanded = false,
            KeyCode::ReturnKey | KeyCode::Space
                if focus == NoticeFocus::Retry && !key.is_repeat =>
            {
                self.activate_notice_retry(cx);
            }
            _ => return true,
        }
        self.area.redraw(cx);
        true
    }

    pub(super) fn notice_semantics(
        &self,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, Role, States},
        };
        let Some((bounds, _)) = self.chrome.notice.filter(|_| !self.chrome.drawer) else {
            return;
        };
        let Some(notice) = self.notices.front().or_else(|| self.importing.front()) else {
            return;
        };
        let focus_state = |focused| {
            States::FOCUSABLE
                | if focused {
                    // Makepad maps a selected virtual part to its owner's real keyboard area.
                    States::SELECTED
                } else {
                    States::empty()
                }
        };
        let bounds = a11y::semantic_rect(bounds);
        for (id, parent, role, name, focus) in [
            (
                NOTICE_LIST,
                None,
                Role::List,
                "Notifications",
                NoticeFocus::List,
            ),
            (
                NOTICE_MESSAGE,
                Some(NOTICE_LIST),
                Role::ListItem,
                notice.message(),
                NoticeFocus::Message,
            ),
        ] {
            out.push((
                id,
                parent,
                Node {
                    role,
                    name: name.into(),
                    bounds,
                    states: focus_state(self.notice_interaction.focus == Some(focus)),
                    actions: Actions::FOCUS,
                    ..Default::default()
                },
            ));
        }
        if let Some(retry) = self.retry_notice_bounds() {
            out.push((
                NOTICE_RETRY,
                Some(NOTICE_MESSAGE),
                Node {
                    role: Role::Button,
                    name: "Retry failed".into(),
                    bounds: a11y::semantic_rect(retry),
                    states: focus_state(self.notice_interaction.focus == Some(NoticeFocus::Retry)),
                    actions: Actions::PRESS | Actions::FOCUS,
                    ..Default::default()
                },
            ));
        }
    }

    pub(super) fn notice_accessibility_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> bool {
        use makepad_platform::a11y_tree::Actions;
        let Some(key) = cx.a11y.action_part_key(request.node) else {
            return false;
        };
        if self.chrome.notice.is_none() || self.chrome.drawer {
            return false;
        }
        if request.action == Actions::PRESS
            && key == NOTICE_RETRY
            && self.retry_notice_bounds().is_some()
        {
            self.activate_notice_retry(cx);
            return true;
        }
        if request.action != Actions::FOCUS {
            return false;
        }
        let focus = match key {
            NOTICE_LIST => NoticeFocus::List,
            NOTICE_MESSAGE => NoticeFocus::Message,
            NOTICE_RETRY if self.retry_notice_bounds().is_some() => NoticeFocus::Retry,
            _ => return false,
        };
        self.focus_notice(cx, focus);
        true
    }

    fn can_paste_library(&self) -> bool {
        self.ready
            && self.main_page()
            && !self.settings.open
            && !self.settings.update.notes_open()
            && !self.chrome.showing_search()
            && !self.chrome.drawer
            && self.selection.ids.is_empty()
            && self.dialog.is_none()
    }

    fn add_paths(&mut self, cx: &mut Cx, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if !cfg!(target_os = "android") {
            self.importing
                .push_back(Notice::Pending(if paths.len() == 1 {
                    "Adding a file…".into()
                } else {
                    format!("Adding {} files…", paths.len())
                }));
            self.area.redraw(cx);
        }
        self.request(cx, Request::Import(paths));
    }
}

fn pick_files(cx: &mut Cx) {
    let dialog = FileDialog::new()
        .set_title("Add files".into())
        .set_id(live_id!(add_files))
        .set_multiple(true);
    crate::file_dialog::select(cx, dialog);
}

impl App {
    pub(super) fn imports(&self, cx: &mut Cx, event: &Event, gallery: &mut Gallery) {
        if std::mem::take(&mut gallery.chrome.add) {
            #[cfg(target_os = "ios")]
            if gallery.settings.delete_added_photos {
                gallery
                    .importing
                    .push_back(Notice::Pending("Adding photos…".into()));
                gallery.request(cx, Request::ImportPhotos);
                gallery.area.redraw(cx);
                return;
            }
            pick_files(cx);
        }
        match event {
            Event::KeyDown(key)
                if key.key_code == KeyCode::KeyV
                    && (key.modifiers.logo || key.modifiers.control)
                    && !key.modifiers.alt
                    && !key.modifiers.shift
                    && !key.is_repeat
                    && gallery.can_paste_library() =>
            {
                let request = cx.read_clipboard();
                gallery.clipboard_read = (request != 0).then_some(request);
            }
            Event::Clipboard(clipboard) if gallery.clipboard_read == Some(clipboard.request) => {
                gallery.clipboard_read = None;
                if gallery.can_paste_library() {
                    match clipboard_import(&clipboard.content) {
                        Some(ClipboardImport::Paths(paths)) => gallery.add_paths(cx, paths),
                        Some(ClipboardImport::Image(image)) => {
                            gallery
                                .importing
                                .push_back(Notice::Pending("Adding a file…".into()));
                            gallery.request(cx, Request::ImportClipboardImage(image));
                            gallery.area.redraw(cx);
                        }
                        None => {}
                    }
                }
            }
            Event::Drag(drag)
                if gallery.detail.is_none()
                    && drag
                        .items
                        .iter()
                        .any(|i| matches!(i, DragItem::FilePath { .. })) =>
            {
                *drag.response.lock().unwrap_or_else(|e| e.into_inner()) = DragResponse::Copy;
            }
            Event::Drop(drop) if gallery.detail.is_none() => {
                let paths = drop
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        DragItem::FilePath { path, .. } => Some(PathBuf::from(path)),
                        _ => None,
                    })
                    .collect();
                gallery.add_paths(cx, paths);
            }
            Event::Actions(actions) => {
                for action in actions.iter() {
                    if let Some(FileDialogAction::FileSelected { id, paths }) =
                        action.downcast_ref::<FileDialogAction>()
                    {
                        if *id == live_id!(add_files) {
                            gallery.add_paths(cx, paths.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    pub(super) fn notice_events(&self, cx: &mut Cx, event: &Event, gallery: &mut Gallery) -> bool {
        if let Event::Actions(actions) = event {
            for action in actions {
                if let Some(error) = action.downcast_ref::<crate::file_dialog::PickerError>() {
                    gallery.notices.push_back(Notice::Error(error.0.clone()));
                    gallery.area.redraw(cx);
                }
            }
        }
        let bounds = gallery.chrome.notice.map(|(bounds, _)| bounds);
        let dismissible = gallery
            .notices
            .front()
            .is_some_and(|notice| !matches!(notice, Notice::Pending(_)));
        let outside_press = match event {
            Event::MouseDown(e) => !bounds.is_some_and(|rect| rect.contains(e.abs)),
            Event::TouchUpdate(e) => e.touches.iter().any(|touch| {
                touch.state == TouchState::Start
                    && !bounds.is_some_and(|rect| rect.contains(touch.abs))
            }),
            _ => false,
        };
        if bounds.is_none() || gallery.chrome.drawer || outside_press {
            gallery.leave_notice_keyboard(cx);
        }
        let interaction = &mut gallery.notice_interaction;
        if gallery.notice_timer.is_none() && interaction.started.is_some() {
            interaction.reset_clock();
        }
        let (consumed, dismiss) = match event {
            Event::MouseMove(e) => {
                interaction.pointer = Some(e.abs);
                interaction.gesture(None, e.abs, TouchState::Move, bounds, dismissible)
            }
            Event::MouseLeave(_) => {
                interaction.pointer = None;
                if interaction.drag.is_some_and(|(id, _, _)| id.is_none()) {
                    interaction.drag = None;
                }
                (false, false)
            }
            Event::MouseDown(e) if e.button == MouseButton::PRIMARY => {
                interaction.pointer = Some(e.abs);
                interaction.gesture(None, e.abs, TouchState::Start, bounds, dismissible)
            }
            Event::MouseUp(e) if e.button == MouseButton::PRIMARY => {
                interaction.pointer = Some(e.abs);
                interaction.gesture(None, e.abs, TouchState::Stop, bounds, dismissible)
            }
            Event::TouchUpdate(e) => {
                let mut result = (false, false);
                for touch in &e.touches {
                    let outcome = interaction.gesture(
                        Some(touch.uid),
                        touch.abs,
                        touch.state,
                        bounds,
                        dismissible,
                    );
                    result.0 |= outcome.0;
                    result.1 |= outcome.1;
                }
                result
            }
            Event::Pause | Event::FingerCancel(_) => {
                interaction.drag = None;
                interaction.pointer = None;
                (false, false)
            }
            _ => (false, false),
        };
        if dismiss {
            if let Some(timer) = gallery.notice_timer.take() {
                cx.stop_timer(timer);
            }
            gallery.notices.pop_front();
            gallery.chrome.notice = None;
            gallery.reset_notice(cx);
            gallery.area.redraw(cx);
            return true;
        }
        let hovered = bounds.is_some_and(|r| {
            gallery
                .notice_interaction
                .pointer
                .is_some_and(|p| r.contains(p))
        });
        let paused = hovered
            || gallery.notice_interaction.drag.is_some()
            || gallery.notice_interaction.expanded
            || (gallery.notice_interaction.focus.is_none()
                && gallery.retry_notice_bounds().is_some()
                && gallery.retry_notice_focused());
        if paused {
            if let Some(timer) = gallery.notice_timer.take() {
                cx.stop_timer(timer);
                if let Some(started) = gallery.notice_interaction.started.take() {
                    let duration = gallery.notices.front().map_or(0., Notice::duration);
                    let remaining = gallery
                        .notice_interaction
                        .remaining
                        .unwrap_or_else(|| Duration::from_secs_f64(duration));
                    gallery.notice_interaction.remaining =
                        Some(remaining.saturating_sub(started.elapsed()));
                }
            }
        }
        if gallery
            .notice_timer
            .is_some_and(|timer| timer.is_event(event).is_some())
        {
            gallery.notice_timer = None;
            gallery.notices.pop_front();
            gallery.chrome.notice = None;
            gallery.reset_notice(cx);
            gallery.area.redraw(cx);
        }
        if let Some(notice) = gallery.notices.front().filter(|_| {
            !paused
                && gallery.notice_timer.is_none()
                && (gallery.explore.open
                    || gallery.accounts.open
                    || gallery.main_page()
                    || gallery.trash.open
                    || gallery.detail.as_ref().is_some_and(|d| d.video.is_none()))
        }) {
            let duration = gallery
                .notice_interaction
                .remaining
                .take()
                .unwrap_or_else(|| Duration::from_secs_f64(notice.duration()));
            gallery.notice_interaction.started = Some(Instant::now());
            gallery.notice_interaction.remaining = Some(duration);
            gallery.notice_timer = Some(cx.start_timeout(duration.as_secs_f64()));
            gallery.area.redraw(cx);
        }
        consumed
    }
}

#[cfg(target_os = "ios")]
pub(super) async fn photos(db: &Database) -> Result<(bool, Vec<Notice>), String> {
    let value = gooncave_core::photos::add_from_photos(db)
        .await
        .map_err(|error| error.to_string())?;
    report(value)
}

#[cfg(any(test, target_os = "android"))]
fn media(kind: &str) -> bool {
    kind.starts_with("image/") || kind.starts_with("video/")
}

#[cfg(any(test, target_os = "android"))]
fn stage(
    mut source: impl std::io::Read,
    folder: &std::path::Path,
    label: &str,
    extension: &str,
    limit: u64,
) -> Result<PathBuf, String> {
    let base = label.rsplit_once('.').map_or(label, |(stem, _)| stem);
    let stem: String = base
        .chars()
        .take(100)
        .map(|c| {
            if c.is_ascii_alphanumeric() || " _-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = if stem.trim().is_empty() {
        folder
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Missing import directory")?
    } else {
        &stem
    };
    if !extension.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Invalid media extension".into());
    }
    let path = folder.join(format!("{stem}.{extension}"));
    gooncave_core::media::detect_kind(&path).ok_or("Unsupported media")?;
    let mut out = std::fs::File::create_new(&path).map_err(|e| e.to_string())?;
    if std::io::copy(&mut std::io::Read::take(&mut source, limit + 1), &mut out)
        .map_err(|e| e.to_string())?
        > limit
    {
        return Err("File exceeds the import limit".into());
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_hotkey_expands_and_tab_returns_keys_to_the_screen() {
        let mut cx = Cx::new(Box::new(|_, _| {}));
        let mut gallery = cx.with_vm(Gallery::script_new);
        let key = |key_code, alt| {
            Event::KeyDown(KeyEvent {
                key_code,
                modifiers: KeyModifiers {
                    alt,
                    ..Default::default()
                },
                ..Default::default()
            })
        };
        let hotkey = key(KeyCode::KeyT, true);
        assert!(!gallery.notice_key(&mut cx, &hotkey));
        gallery
            .notices
            .push_back(Notice::Success("Added file".into()));
        gallery.chrome.notice = Some((
            Rect {
                pos: dvec2(0., 0.),
                size: dvec2(240., 45.),
            },
            None,
        ));
        assert!(gallery.notice_key(&mut cx, &hotkey));
        assert_eq!(gallery.notice_interaction.focus, Some(NoticeFocus::List));
        assert!(gallery.notice_interaction.expanded);
        assert!(gallery.notice_key(&mut cx, &key(KeyCode::Tab, false)));
        assert_eq!(gallery.notice_interaction.focus, Some(NoticeFocus::Message));
        assert!(gallery.notice_key(&mut cx, &key(KeyCode::Escape, false)));
        assert!(!gallery.notice_interaction.expanded);
        assert_eq!(gallery.notice_interaction.focus, Some(NoticeFocus::Message));
        assert!(gallery.notice_key(&mut cx, &key(KeyCode::Tab, false)));
        assert!(gallery.notice_interaction.focus.is_none());
        assert!(!gallery.notice_key(&mut cx, &key(KeyCode::Space, false)));
    }

    #[test]
    fn notification_tab_order_includes_plain_messages_and_optional_retry() {
        use NoticeFocus::{List, Message, Retry};
        assert_eq!(List.tab(false, false), Some(Message));
        assert_eq!(Message.tab(false, false), None);
        assert_eq!(Message.tab(false, true), Some(Retry));
        assert_eq!(Retry.tab(false, true), None);
        assert_eq!(Retry.tab(true, true), Some(Message));
        assert_eq!(Message.tab(true, true), Some(List));
        assert_eq!(List.tab(true, true), None);
    }

    #[test]
    fn notice_swipes_only_dismiss_left_or_down_from_the_notice() {
        let bounds = Some(Rect {
            pos: dvec2(0., 0.),
            size: dvec2(200., 100.),
        });
        for (end, dismiss) in [
            (dvec2(40., 50.), true),
            (dvec2(100., 110.), true),
            (dvec2(160., 50.), false),
            (dvec2(100., 0.), false),
            (dvec2(70., 50.), false),
        ] {
            let mut interaction = NoticeInteraction::default();
            interaction.gesture(Some(1), dvec2(100., 50.), TouchState::Start, bounds, true);
            assert_eq!(
                interaction
                    .gesture(Some(1), end, TouchState::Stop, bounds, true)
                    .1,
                dismiss
            );
        }
        let mut interaction = NoticeInteraction::default();
        interaction.gesture(Some(1), dvec2(100., 50.), TouchState::Start, bounds, false);
        assert_eq!(
            interaction.gesture(Some(1), dvec2(20., 50.), TouchState::Stop, bounds, false),
            (false, false)
        );
    }

    #[test]
    fn clipboard_prefers_real_files_and_ignores_text_or_relative_paths() {
        use makepad_widgets::makepad_platform::clipboard_read::ClipboardFile;
        use std::sync::Arc;

        let mut content = ClipboardContent {
            text: Some("/scratch/quoted-image.png".into()),
            files: vec![ClipboardFile {
                url: "file:relative.png".into(),
                path: "relative.png".into(),
            }],
            ..Default::default()
        };
        assert!(clipboard_import(&content).is_none());
        content.image = Some(ClipboardImage::Png(Arc::new(vec![1])));
        assert!(matches!(
            clipboard_import(&content),
            Some(ClipboardImport::Image(_))
        ));
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("photo.png");
        content.files.push(ClipboardFile {
            url: format!("file://{}", path.display()),
            path: path.to_string_lossy().into_owned(),
        });
        assert!(
            matches!(clipboard_import(&content), Some(ClipboardImport::Paths(paths)) if paths == [path])
        );
    }

    #[tokio::test]
    async fn clipboard_picture_enters_the_managed_library_and_releases_staging() {
        use std::sync::Arc;
        let fixture = tempfile::tempdir().unwrap();
        let db = Database::open(
            &fixture.path().join("data"),
            &fixture.path().join("library"),
        )
        .unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let image = |pixels| ClipboardImage::Rgba {
            width: 32,
            height: 32,
            rgba: Arc::new(pixels),
        };
        assert!(add_clipboard_image(&db, image(vec![0; 20])).await.is_err());
        let (added, messages) = add_clipboard_image(&db, image(vec![255; 32 * 32 * 4]))
            .await
            .unwrap();
        assert!(added);
        assert!(
            matches!(&messages[..], [Notice::Success(message)] if message.starts_with("Added pasted-"))
        );
        let files = std::fs::read_dir(&db.library().root)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(::image::open(files[0].path()).unwrap().width(), 32);
        assert!(std::fs::read_dir(db.library().temp_dir())
            .unwrap()
            .next()
            .is_none());
    }

    #[test]
    fn photo_deletion_reports_success_and_failure_without_hiding_imports() {
        let (_, messages) = report(serde_json::json!({
            "uploaded": [{"name": "photo.png"}], "rejected": [], "deleted": 2
        }))
        .unwrap();
        assert!(matches!(&messages[0], Notice::Success(s) if s == "Added photo.png"));
        assert!(
            matches!(&messages[1], Notice::Success(s) if s == "Deleted 2 originals from Photos")
        );
        let (_, messages) = report(serde_json::json!({
            "uploaded": [{"name": "photo.png"}], "rejected": [], "deleted": 0,
            "deleteError": "Permission denied"
        }))
        .unwrap();
        assert!(matches!(&messages[0], Notice::Success(_)));
        assert!(matches!(&messages[1], Notice::Error(s) if s.contains("Permission denied")));
    }
    #[test]
    fn folders_skip_directories_and_non_media() {
        assert!(media("image/avif"));
        assert!(media("video/webm"));
        for mime in [
            "vnd.android.document/directory",
            "text/plain",
            "application/octet-stream",
            "",
            "image",
        ] {
            assert!(!media(mime));
        }
    }
    #[test]
    fn provider_names_stay_private_and_streams_are_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let copy = |bytes: &[u8], name, ext| stage(bytes, dir.path(), name, ext, 3);
        let path = copy(b"abc", "../x.txt", "png").unwrap();
        assert_eq!(path, dir.path().join("___x.png"));
        assert!(copy(b"x", "../x.txt", "png").is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"abc");
        assert!(copy(b"abcd", "large.jpg", "jpg").is_err());
        assert!(copy(b"a", "name", "../x.png").is_err());
        assert!(copy(b"a", "name", "exe").is_err());
        assert!(copy(b"a", "", "mp4").is_ok());
    }
    #[tokio::test]
    async fn mixed_batch_keeps_originals_and_reports_refusals() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let good = dir.path().join("photo.png");
        ::image::RgbImage::new(32, 32).save(&good).unwrap();
        let bad = dir.path().join("invalid.jpg");
        std::fs::write(&bad, b"not a picture").unwrap();
        let (changed, messages) = add(&db, vec![good.clone(), bad.clone()]).await.unwrap();
        assert!(changed && good.exists() && bad.exists());
        assert_eq!(messages.len(), 2);
        assert!(matches!(&messages[0],Notice::Success(s) if s=="Added photo.png"));
        assert!(
            matches!(&messages[1],Notice::Error(s) if s.starts_with("invalid.jpg was not added: "))
        );
        assert!(!db.library().root.join("invalid.jpg").exists());
        assert_eq!(
            std::fs::read(good).unwrap(),
            std::fs::read(db.library().root.join("photo.png")).unwrap()
        );
    }
}

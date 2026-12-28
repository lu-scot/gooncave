use super::{App, Gallery, Request};
use gooncave_core::{db::Database, files::import_paths};
use makepad_widgets::{
    makepad_platform::file_dialogs::{FileDialog, FileDialogAction},
    *,
};
use serde::Deserialize;
use std::path::PathBuf;

#[cfg(target_os = "android")]
pub(super) mod android;

#[derive(Deserialize, Default)]
struct Report {
    uploaded: Vec<Uploaded>,
    rejected: Vec<Refusal>,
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
}

impl Notice {
    pub(super) fn duration(&self) -> f64 {
        if matches!(self, Self::Retry(..)) {
            10.
        } else {
            4.
        }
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
        if cfg!(target_os = "ios") {
            return;
        }
        if std::mem::take(&mut gallery.chrome.add) {
            pick_files(cx);
        }
        match event {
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
    pub(super) fn notice_events(&self, cx: &mut Cx, event: &Event, gallery: &mut Gallery) {
        if let Event::Actions(actions) = event {
            for action in actions {
                if let Some(error) = action.downcast_ref::<crate::file_dialog::PickerError>() {
                    gallery.notices.push_back(Notice::Error(error.0.clone()));
                    gallery.area.redraw(cx);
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
            gallery.area.redraw(cx);
        }
        if let Some(notice) = gallery.notices.front().filter(|_| {
            gallery.notice_timer.is_none()
                && (gallery.explore.open
                    || gallery.accounts.open
                    || gallery.main_page()
                    || gallery.trash.open
                    || gallery.detail.as_ref().is_some_and(|d| d.video.is_none()))
        }) {
            gallery.notice_timer = Some(cx.start_timeout(notice.duration()));
            gallery.area.redraw(cx);
        }
    }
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

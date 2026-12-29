use super::*;
use crate::app::accounts::list::Face;
use crate::app::{chrome, tags};
use serde::Deserialize;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::app) enum Job {
    Read,
    SetUpload(bool),
    PreviewKeep(bool),
    SetKeep(bool),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::app) struct Options {
    upload: bool,
    keep_all: bool,
    default_keep_all: bool,
    folder_connected: bool,
    local_bytes: u64,
    status: Progress,
}

#[derive(Deserialize)]
struct Progress {
    state: Option<String>,
    total: Option<u64>,
    done: Option<u64>,
    error: Option<String>,
}

#[derive(Deserialize)]
pub(in crate::app) struct Preview {
    download: Files,
    free: Files,
    staying: Files,
}

#[derive(Deserialize)]
struct Files {
    files: u64,
    bytes: u64,
}

pub(in crate::app) enum Outcome {
    Options(Options),
    Preview(bool, Preview),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Upload,
    KeepAll,
    Reload,
}

#[derive(Default)]
pub(super) struct Storage {
    options: Option<Options>,
    pending: Option<Job>,
    pub(super) confirm: Option<(bool, String)>,
    error: Option<String>,
    load_error: Option<String>,
    timer: Option<Timer>,
}

impl Job {
    pub(in crate::app) async fn run(self, db: &Database) -> Result<Outcome, String> {
        use gooncave_core::{preview_orig_settings, read_orig_settings, save_orig_settings};
        let response = match self {
            Self::Read => read_orig_settings(db).await,
            Self::SetUpload(upload) => save_orig_settings(db, json!({"upload": upload})).await,
            Self::SetKeep(keep) => save_orig_settings(db, json!({"keepAll": keep})).await,
            Self::PreviewKeep(keep) => {
                let response = preview_orig_settings(db, keep)
                    .await
                    .map_err(|error| error.to_string())?;
                return serde_json::from_value(response)
                    .map(|preview| Outcome::Preview(keep, preview))
                    .map_err(|error| error.to_string());
            }
        }
        .map_err(|error| error.to_string())?;
        serde_json::from_value(response)
            .map(Outcome::Options)
            .map_err(|error| error.to_string())
    }
}

fn file_count(count: u64) -> String {
    format!("{count} {}", if count == 1 { "file" } else { "files" })
}

impl Preview {
    fn message(&self, keep: bool) -> Option<String> {
        let bytes = super::extra::format_bytes;
        if keep {
            return (self.download.files > 0).then(|| {
                format!(
                    "GoonCave downloads {} ({}) to this device.",
                    file_count(self.download.files),
                    bytes(self.download.bytes),
                )
            });
        }
        if self.free.files == 0 {
            return None;
        }
        let staying = match self.staying.files {
            0 => String::new(),
            1 => " 1 favorite stays here: its post is no longer on the site.".into(),
            count => {
                format!(" {count} favorites stay here: their posts are no longer on the site.")
            }
        };
        Some(format!(
            "Up to {} ({}) leave this device. Booru favorites can leave at once. Other files leave once the folder has a copy. They stay in the library and download when you open them.{staying}",
            file_count(self.free.files), bytes(self.free.bytes),
        ))
    }
}

impl Gallery {
    pub(in crate::app) fn storage_write_pending(&self) -> bool {
        matches!(
            self.settings.storage.pending,
            Some(Job::SetKeep(_) | Job::SetUpload(_))
        )
    }

    pub(super) fn storage_request(&mut self, cx: &Cx, job: Job) {
        let state = &mut self.settings.storage;
        if state.pending.is_some() {
            return;
        }
        if job != Job::Read {
            state.error = None;
        }
        state.pending = Some(job);
        self.request(cx, Request::OriginalSettings(job));
    }

    pub(in crate::app) fn storage_reply(&mut self, cx: &mut Cx, result: Result<Outcome, String>) {
        let state = &mut self.settings.storage;
        let job = state.pending.take();
        match result {
            Ok(Outcome::Options(options)) => {
                self.viewer_actions.keep_all = options.keep_all;
                state.error = None;
                state.load_error = None;
                state.options = Some(options);
            }
            Ok(Outcome::Preview(keep, preview)) if self.settings.backup.open => {
                if let Some(message) = preview.message(keep) {
                    state.confirm = Some((keep, message));
                } else {
                    self.storage_request(cx, Job::SetKeep(keep));
                }
            }
            Ok(Outcome::Preview(_, _)) => {}
            Err(error) if job == Some(Job::Read) => state.load_error = Some(error),
            Err(error) => state.error = Some(error),
        }
        if self.settings.backup.open {
            let state = &mut self.settings.storage;
            if let Some(timer) = state.timer.take() {
                cx.stop_timer(timer);
            }
            let active = state.options.as_ref().is_some_and(|options| {
                matches!(
                    options.status.state.as_deref(),
                    Some("uploading" | "downloading")
                )
            });
            state.timer = Some(cx.start_timeout(if active { 2. } else { 10. }));
        }
        self.finish_viewer_quit(cx);
        self.area.redraw(cx);
    }

    pub(in crate::app) fn storage_tick(&mut self, cx: &mut Cx, event: &Event) {
        let state = &mut self.settings.storage;
        if !self.settings.backup.open {
            if let Some(timer) = state.timer.take() {
                cx.stop_timer(timer);
            }
            state.confirm = None;
            return;
        }
        if state
            .timer
            .is_some_and(|timer| timer.is_event(event).is_some())
        {
            state.timer = None;
            if state.confirm.is_none() {
                self.storage_request(cx, Job::Read);
            }
        }
    }

    pub(super) fn storage_action(&mut self, cx: &Cx, action: Action) {
        let job = match (action, &self.settings.storage.options) {
            (Action::Reload, _) => Job::Read,
            (Action::KeepAll, Some(options)) => Job::PreviewKeep(!options.keep_all),
            (Action::Upload, Some(options)) if options.folder_connected => {
                Job::SetUpload(!options.upload)
            }
            _ => return,
        };
        self.storage_request(cx, job);
    }

    pub(super) fn draw_storage(
        &mut self,
        cx: &mut Cx2d,
        mut at: Vec2d,
        width: f64,
    ) -> (f64, Vec<(Rect, Action)>) {
        let colors = self.palette();
        self.info_title.color = Vec4f::from_u32(colors.foreground);
        self.info_title.draw_abs(cx, at, "Pictures and videos");
        at.y += 32.;
        let state = std::mem::take(&mut self.settings.storage);
        let mut controls = Vec::new();
        if let (None, Some(error)) = (&state.options, &state.load_error) {
            at.y += self.settings_paragraph(
                cx,
                at.x,
                at.y,
                width,
                &format!("These settings could not be loaded: {error}"),
                colors.foreground,
            ) + 8.;
            let idle = state.pending.is_none();
            let button = self.file_source_button(cx, at, "Load them again", idle);
            if idle {
                controls.push((button, Action::Reload));
            }
            at.y += button.size.y + 16.;
        } else if let Some(options) = &state.options {
            let upload = if options.folder_connected {
                format!("Uploads your files, about {}, so every device can open them. Booru favorites and settings sync even when this is off.", super::extra::format_bytes(options.local_bytes))
            } else {
                "Connect Google Drive or a WebDAV folder above first: the files go there.".into()
            };
            let mut keep = "Off: files with a copy in the folder or on their site leave this device, and download again when you open them.".to_string();
            if options.keep_all != options.default_keep_all {
                keep.push_str(if options.default_keep_all {
                    " Default here: on."
                } else {
                    " Default here: off."
                });
            }
            let old = (self.bar_text.color, self.empty_label.color);
            for (index, (label, text, checked, enabled)) in [
                (
                    "Sync files too",
                    upload,
                    options.upload,
                    options.folder_connected,
                ),
                (
                    "Keep every file on this device",
                    keep,
                    options.keep_all,
                    true,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let enabled = enabled && state.pending.is_none_or(|job| job == Job::Read);
                let label_x = at.x + 44.;
                let text_width = (width - 100.).max(1.);
                let lines = chrome::notice_lines(&text, text_width, |line| {
                    tags::measure(cx, &mut self.empty_label, line)
                });
                let height = 48. + lines.len() as f64 * 17.;
                let row = Rect {
                    pos: at,
                    size: dvec2(width, height),
                };
                self.draw_segment_with_state(cx, row, Face::stacked(index, 2), false, false);
                let icon = if index == 0 {
                    &mut self.sync_upload_icon
                } else {
                    &mut self.extra_drive_icon
                };
                chrome::glyph(
                    cx,
                    icon,
                    at + dvec2(13., (height - 20.) / 2.),
                    20.,
                    colors.muted_foreground,
                );
                self.bar_text.color = Vec4f::from_u32(colors.foreground);
                self.bar_text
                    .draw_abs(cx, dvec2(label_x, at.y + 12.), label);
                self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
                for (i, line) in lines.iter().enumerate() {
                    self.empty_label.draw_abs(
                        cx,
                        dvec2(label_x, at.y + 35. + i as f64 * 17.),
                        line,
                    );
                }
                let switch = Rect {
                    pos: dvec2(at.x + width - 49., at.y + (height - 20.) / 2.),
                    size: dvec2(34., 20.),
                };
                self.pill(
                    cx,
                    switch,
                    if checked && enabled {
                        colors.primary
                    } else {
                        colors.input
                    },
                );
                let knob_x = switch.pos.x + if checked { 16. } else { 2. };
                self.pill(
                    cx,
                    Rect {
                        pos: dvec2(knob_x, switch.pos.y + 2.),
                        size: dvec2(16., 16.),
                    },
                    if checked && enabled {
                        colors.primary_foreground
                    } else {
                        colors.muted_foreground
                    },
                );
                if enabled {
                    controls.push((
                        row,
                        if index == 1 {
                            Action::KeepAll
                        } else {
                            Action::Upload
                        },
                    ));
                }
                at.y += height + 2.;
            }
            (self.bar_text.color, self.empty_label.color) = old;
            let progress = &options.status;
            let activity = match progress.state.as_deref() {
                Some("uploading") => Some("Uploading pictures and videos to the folder…"),
                Some("downloading") => Some("Downloading pictures and videos to this device…"),
                _ => None,
            };
            if let Some(label) = activity {
                let label = progress.total.map_or_else(
                    || label.to_string(),
                    |total| format!("{label} {} of {total}", progress.done.unwrap_or_default()),
                );
                at.y += self.settings_paragraph(
                    cx,
                    at.x,
                    at.y + 7.,
                    width,
                    &label,
                    colors.muted_foreground,
                ) + 10.;
            }
            if let Some(error) = &progress.error {
                at.y +=
                    self.settings_paragraph(cx, at.x, at.y + 7., width, error, colors.destructive)
                        + 10.;
            }
        } else if state.error.is_none() {
            at.y += self.settings_paragraph(
                cx,
                at.x,
                at.y,
                width,
                "Counting your files…",
                colors.muted_foreground,
            );
        }
        if let Some(error) = &state.error {
            at.y += self.settings_paragraph(cx, at.x, at.y, width, error, colors.destructive);
        }
        self.settings.storage = state;
        (at.y + 20., controls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_require_confirmation_only_when_files_will_move() {
        let preview: Preview = serde_json::from_value(json!({
            "download": {"files": 0, "bytes": 0},
            "free": {"files": 2, "bytes": 3072},
            "staying": {"files": 1, "bytes": 1024}
        }))
        .unwrap();
        assert_eq!(preview.message(true), None);
        let release = preview.message(false).unwrap();
        assert!(release.contains("2 files"));
        assert!(release.contains("1 favorite stays here"));
        let empty: Preview = serde_json::from_value(json!({
            "download": {"files": 0, "bytes": 0},
            "free": {"files": 0, "bytes": 0},
            "staying": {"files": 1, "bytes": 1024}
        }))
        .unwrap();
        assert_eq!(empty.message(false), None);
    }
}

use super::*;
use crate::app::accounts::list::{content, Face};
use crate::app::{chrome, tags};
use makepad_widgets::makepad_platform::file_dialogs::{FileDialog, FileDialogAction};
use std::io::{Read, Write};
use std::path::PathBuf;

const SAVE: LiveId = live_id!(save_library_backup);
const IMPORT: LiveId = live_id!(import_library_backup);
const DESCRIPTION: &str = "Saves tags, stars, favorites, read marks, sources and settings, without passwords, keys or media files. Importing never deletes anything.";

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Back,
    Export,
    Import,
    Storage(super::storage::Action),
    Sync(super::device_sync::Action),
    Navigate(usize),
}

pub(in crate::app) enum Job {
    Export(PathBuf),
    Import(PathBuf),
}

pub(in crate::app) enum Outcome {
    Exported(String),
    #[cfg(target_os = "android")]
    ExportedDocument,
    Imported {
        waiting: u64,
    },
}

#[derive(Default)]
pub(in crate::app) struct Backup {
    pub(in crate::app) open: bool,
    picker: Option<Action>,
    running: Option<Action>,
    result: Option<Result<Outcome, String>>,
    controls: Vec<(Rect, Action)>,
    focus: Option<Action>,
    drag: Option<f64>,
    scroll: f64,
    overflow: f64,
}

impl Backup {
    fn scroll_by(&mut self, delta: f64) {
        self.scroll = (self.scroll + delta).clamp(0., self.overflow);
    }

    fn busy(&self) -> bool {
        self.picker.is_some() || self.running.is_some()
    }
}

impl Gallery {
    pub(in crate::app) fn backup_in_progress(&self) -> bool {
        self.settings.backup.running.is_some()
    }

    pub(super) fn open_backup(&mut self, cx: &mut Cx) {
        self.close_matching(cx);
        self.settings.backup.open = true;
        self.settings.backup.scroll = 0.;
        self.settings.backup.focus = None;
        self.storage_request(cx, super::storage::Job::Read);
        self.sync_request(cx, super::device_sync::Job::Read);
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    pub(super) fn close_backup(&mut self, cx: &mut Cx) {
        self.settings.backup.open = false;
        self.clear_sync_editor();
        cx.set_key_focus(self.area);
        self.area.redraw(cx);
    }

    fn backup_action(&mut self, cx: &mut Cx, action: Action) {
        let panel = &mut self.settings.backup;
        match action {
            Action::Back => self.close_backup(cx),
            Action::Storage(action) => self.storage_action(cx, action),
            Action::Sync(action) => self.sync_action(cx, action),
            Action::Navigate(index) => {
                self.close_backup(cx);
                cx.action(RootAction::Navigate(index));
            }
            Action::Export if !panel.busy() => {
                panel.picker = Some(action);
                panel.result = None;
                let name = format!(
                    "gooncave-backup-{}.json.gz",
                    chrono::Local::now().format("%F")
                );
                crate::file_dialog::save(
                    cx,
                    FileDialog::new()
                        .set_title("Download backup".into())
                        .set_id(SAVE)
                        .set_filename(name),
                );
            }
            Action::Import if !panel.busy() => {
                panel.picker = Some(action);
                panel.result = None;
                crate::file_dialog::select(
                    cx,
                    FileDialog::new()
                        .set_title("Import backup".into())
                        .set_id(IMPORT)
                        .add_filter("GoonCave backup".into(), vec!["gz".into()]),
                );
            }
            _ => {}
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn backup_file_event(&mut self, cx: &mut Cx, event: &Event) {
        let Event::Actions(actions) = event else {
            return;
        };
        for action in actions {
            let Some(answer) = action.downcast_ref::<FileDialogAction>() else {
                continue;
            };
            let panel = &mut self.settings.backup;
            let job = match (panel.picker, answer) {
                (Some(Action::Export), FileDialogAction::SaveFileSelected { id, path })
                    if *id == SAVE =>
                {
                    Some(Job::Export(path.clone()))
                }
                (Some(Action::Import), FileDialogAction::FileSelected { id, paths })
                    if *id == IMPORT =>
                {
                    paths.first().cloned().map(Job::Import)
                }
                (Some(Action::Export), answer) if answer.id() == SAVE => None,
                (Some(Action::Import), answer) if answer.id() == IMPORT => None,
                _ => continue,
            };
            let selected = panel.picker.take();
            if let Some(job) = job {
                panel.running = selected;
                self.request(cx, Request::Backup(job));
            }
            self.area.redraw(cx);
        }
    }

    pub(in crate::app) fn backup_reply(&mut self, cx: &mut Cx, result: Result<Outcome, String>) {
        if matches!(result, Ok(Outcome::Imported { .. })) {
            self.updated = true;
            self.request(cx, Request::ReloadBackupPreferences);
        }
        self.settings.backup.running = None;
        self.settings.backup.result = Some(result);
        self.finish_viewer_quit(cx);
    }
}

impl Gallery {
    pub(in crate::app) fn backup_input(&mut self, cx: &mut Cx, event: &Event) {
        use crate::app::chrome::prompt::PromptAction;
        if self.settings.device_sync.confirmation().is_some() {
            if let Event::Actions(actions) = event {
                let apply = PromptAction::Apply.clicked(actions);
                if apply || PromptAction::Cancel.clicked(actions) {
                    self.sync_confirm(cx, apply);
                }
            } else {
                self.confirm_input(cx, event);
            }
            return;
        }
        if self.settings.storage.confirm.is_some() {
            if let Event::Actions(actions) = event {
                let apply = PromptAction::Apply.clicked(actions);
                if apply || PromptAction::Cancel.clicked(actions) {
                    let choice = self.settings.storage.confirm.take();
                    self.dialog = None;
                    if let Some((keep, _)) = choice.filter(|_| apply) {
                        self.storage_request(cx, super::storage::Job::SetKeep(keep));
                    } else {
                        self.storage_request(cx, super::storage::Job::Read);
                    }
                    self.area.redraw(cx);
                }
            } else {
                self.confirm_input(cx, event);
            }
            return;
        }
        if self.settings.device_sync.editing()
            && matches!(event, Event::KeyDown(_))
            && !cx.has_key_focus(self.area)
        {
            return;
        }
        let over_sync_field = |point| self.sync_field_at(point);
        if matches!(event, Event::MouseDown(e) if over_sync_field(e.abs))
            || matches!(event, Event::TouchUpdate(e) if e.touches.iter().any(|touch| over_sync_field(touch.abs)))
        {
            return;
        }
        let panel = &mut self.settings.backup;
        let action = match event {
            Event::Scroll(e) => {
                panel.scroll_by(e.scroll.y);
                None
            }
            Event::KeyDown(e) if e.key_code == KeyCode::Tab => {
                let n = panel.controls.len();
                if n != 0 {
                    let current = panel
                        .controls
                        .iter()
                        .position(|(_, a)| Some(*a) == panel.focus);
                    let next = if e.modifiers.shift {
                        (current.unwrap_or(0) + n - 1) % n
                    } else {
                        (current.unwrap_or(n - 1) + 1) % n
                    };
                    panel.focus = Some(panel.controls[next].1);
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
                    panel.focus = None;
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
                        .controls
                        .iter()
                        .find(|(r, _)| r.contains(e.abs) && r.contains(e.abs_start))
                        .map(|&(_, action)| action)
                }
                _ => return,
            },
        };
        if let Some(action) = action {
            self.backup_action(cx, action);
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn draw_settings_backup(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let body = content(frame);
        let mut panel = std::mem::take(&mut self.settings.backup);
        panel.controls.clear();
        let shifted = Rect {
            pos: frame.pos - dvec2(0., panel.scroll),
            size: frame.size,
        };
        let back = self.draw_accounts_header(cx, shifted, "Backup & sync", "Back to Settings");
        panel.controls.push((back, Action::Back));
        if panel.focus == Some(Action::Back) {
            self.focus_pill.draw_abs(cx, back);
        }
        let x = body.pos.x;
        let width = body.size.x;
        let (sync_end, sync_controls) =
            self.draw_device_sync(cx, dvec2(x, body.pos.y - panel.scroll), width);
        for (row, sync) in sync_controls {
            let action = Action::Sync(sync);
            if panel.focus == Some(action) {
                self.focus_pill.draw_abs(cx, row);
            }
            panel.controls.push((row, action));
        }
        let (y, storage_controls) = self.draw_storage(cx, dvec2(x, sync_end), width);
        for (row, storage) in storage_controls {
            let action = Action::Storage(storage);
            if panel.focus == Some(action) {
                self.focus_pill.draw_abs(cx, row);
            }
            panel.controls.push((row, action));
        }
        self.info_title.color = Vec4f::from_u32(colors.foreground);
        self.info_title.draw_abs(cx, dvec2(x, y), "Backup file");
        let available = (width - 28.).max(1.);
        let start = dvec2(x + 14., y + 45.);
        let description = chrome::notice_lines(DESCRIPTION, available, |text| {
            tags::measure(cx, &mut self.empty_label, text)
        });
        let result = panel.result.as_ref().map(|result| match result {
            Ok(Outcome::Exported(name)) => (format!("Saved as {name}."), colors.foreground),
            #[cfg(target_os = "android")]
            Ok(Outcome::ExportedDocument) => ("Saved the backup in the location you chose.".into(), colors.foreground),
            Ok(Outcome::Imported { waiting: 0 }) => ("Imported. Everything in the file is now on this device.".into(), colors.foreground),
            Ok(Outcome::Imported { .. }) => ("Imported. Tags and stars of files or sites that are not on this device appear when you add them.".into(), colors.foreground),
            Err(error) => (error.clone(), colors.destructive),
        });
        let status = result.as_ref().map(|(text, ink)| {
            (
                chrome::notice_lines(text, available, |line| {
                    tags::measure(cx, &mut self.empty_label, line)
                }),
                *ink,
            )
        });
        let buttons = [
            (Action::Export, "Download backup", "Preparing the backup…"),
            (Action::Import, "Import backup", "Importing…"),
        ]
        .map(|(action, idle, active)| {
            let text = if panel.running == Some(action) {
                active
            } else {
                idle
            };
            let w = (tags::measure(cx, &mut self.empty_label, text) + 24.).min(available);
            (action, text, w)
        });
        let mut at = start + dvec2(0., description.len() as f64 * 18. + 10.);
        let second_row = buttons[0].2 + buttons[1].2 + 8. > available;
        let button_bottom = at.y + if second_row { 70. } else { 32. };
        let status_top = button_bottom + 12.;
        let bottom = status.as_ref().map_or(button_bottom, |(lines, _)| {
            status_top + lines.len() as f64 * 18.
        });
        let row = Rect {
            pos: dvec2(x, y + 32.),
            size: dvec2(width, bottom + 14. - (y + 32.)),
        };
        self.draw_segment_with_state(cx, row, Face::Single, false, false);
        let previous = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        for (i, text) in description.iter().enumerate() {
            self.empty_label
                .draw_abs(cx, start + dvec2(0., i as f64 * 18.), text);
        }
        for (i, (action, text, w)) in buttons.into_iter().enumerate() {
            if i == 1 && second_row {
                at = dvec2(start.x, at.y + 38.);
            }
            let button = Rect {
                pos: at,
                size: dvec2(w, 32.),
            };
            self.pill(cx, button, colors.button);
            self.settings_button_label(
                cx,
                button,
                text,
                if panel.busy() {
                    colors.muted_foreground
                } else {
                    colors.foreground
                },
            );
            if panel.focus == Some(action) {
                self.focus_pill.draw_abs(cx, button);
            }
            if !panel.busy() {
                panel.controls.push((button, action));
            }
            at.x += w + 8.;
        }
        if let Some((lines, ink)) = status {
            self.empty_label.color = Vec4f::from_u32(ink);
            for (i, line) in lines.iter().enumerate() {
                self.empty_label
                    .draw_abs(cx, dvec2(start.x, status_top + i as f64 * 18.), line);
            }
        }
        self.empty_label.color = previous;
        panel.overflow = (bottom + 24. - frame.pos.y + panel.scroll - frame.size.y).max(0.);
        panel.scroll_by(0.);
        panel.controls.retain(|(r, _)| {
            r.pos.y >= frame.pos.y && r.pos.y + r.size.y <= frame.pos.y + frame.size.y
        });
        self.draw_navigation(cx, frame, Some(4));
        if frame.size.x >= chrome::WIDE {
            panel
                .controls
                .extend((0..4).map(|i| (chrome::menu_row(frame, i), Action::Navigate(i))));
        }
        self.settings.backup = panel;
        if let Some(message) = self.settings.device_sync.confirmation() {
            use crate::app::chrome::prompt::ConfirmButton;
            self.draw_confirm_message(
                cx,
                frame,
                "Connect another folder?",
                &message,
                ConfirmButton::Primary("Connect"),
                None,
            );
        } else if let Some((keep, message)) = self.settings.storage.confirm.clone() {
            use crate::app::chrome::prompt::ConfirmButton;
            let (title, label) = if keep {
                ("Keep every file here?", "Download them")
            } else {
                ("Stop keeping every file?", "Free the space")
            };
            self.draw_confirm_message(
                cx,
                frame,
                title,
                &message,
                ConfirmButton::Primary(label),
                None,
            );
        }
    }
}

impl Job {
    pub(in crate::app) async fn run(self, db: &Database) -> Result<Outcome, String> {
        match self {
            Self::Export(path) => {
                let bytes = gooncave_core::export_backup(db)
                    .await
                    .map_err(|error| error.to_string())?;
                tokio::task::spawn_blocking(move || write_backup(path, &bytes))
                    .await
                    .map_err(|error| error.to_string())?
            }
            Self::Import(path) => {
                let bytes = tokio::task::spawn_blocking(move || read_backup(path))
                    .await
                    .map_err(|error| error.to_string())??;
                let result = gooncave_core::import_backup_bytes(db, bytes)
                    .await
                    .map_err(|error| error.to_string())?;
                let waiting = result["waiting"]
                    .as_u64()
                    .ok_or("Backup import did not report progress.")?;
                Ok(Outcome::Imported { waiting })
            }
        }
    }
}

fn read_backup(path: PathBuf) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "android")]
    let source = if path.to_str().is_some_and(|p| p.starts_with("content://")) {
        crate::app::imports::android::open_picked_document(&path, false)
    } else {
        std::fs::File::open(&path).map_err(|error| error.to_string())
    };
    #[cfg(not(target_os = "android"))]
    let source = std::fs::File::open(path);
    let source = source.map_err(|error| format!("Could not open the chosen backup. {error}"))?;
    let limit = gooncave_core::MAX_BACKUP_BYTES;
    let mut bytes = Vec::new();
    source
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read the chosen backup. {error}"))?;
    if bytes.len() > limit {
        return Err("The backup file exceeds the 1 GiB limit.".into());
    }
    Ok(bytes)
}

fn write_backup(path: PathBuf, bytes: &[u8]) -> Result<Outcome, String> {
    #[cfg(target_os = "android")]
    if path.to_str().is_some_and(|p| p.starts_with("content://")) {
        let mut output = crate::app::imports::android::open_picked_document(&path, true)
            .map_err(|error| format!("Could not open the chosen destination. {error}"))?;
        output
            .write_all(bytes)
            .and_then(|_| output.flush())
            .map_err(|error| {
                format!("Could not save the backup to the chosen location. {error}")
            })?;
        return Ok(Outcome::ExportedDocument);
    }
    let name = path
        .file_name()
        .ok_or("Choose a filename for the backup.")?
        .to_string_lossy()
        .into_owned();
    #[cfg(target_os = "linux")]
    if crate::file_dialog::portal_document(&path) {
        let write = || -> std::io::Result<()> {
            let mut file = std::fs::File::create(&path)?;
            file.write_all(bytes)?;
            file.sync_all()
        };
        write().map_err(|error| {
            format!("Could not save the backup to the chosen location. {error}")
        })?;
        return Ok(Outcome::Exported(name));
    }
    let folder = path
        .parent()
        .ok_or("Choose a folder for the backup.")?
        .to_owned();
    let write = || -> std::io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        #[cfg(not(target_os = "ios"))]
        file.persist(path)?;
        #[cfg(target_os = "ios")]
        file.persist_noclobber(path)?;
        Ok(())
    };
    write()
        .map_err(|error| format!("Could not save the backup to the chosen location. {error}"))?;
    Ok(Outcome::Exported(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn chosen_backup_file_round_trips_and_rejects_bad_input() {
        let root = tempfile::tempdir().unwrap();
        let db_path = |name| root.path().join(name);
        let source = Database::open(&db_path("source"), &db_path("source-library")).unwrap();
        let target = Database::open(&db_path("target"), &db_path("target-library")).unwrap();
        set_trash_enabled(&source, true).await.unwrap();
        set_trash_enabled(&target, false).await.unwrap();
        assert!(
            !crate::query::Preferences::load(&target)
                .await
                .unwrap()
                .trash_enabled
        );
        let path = db_path("backup.json.gz");
        assert!(
            matches!(Job::Export(path.clone()).run(&source).await.unwrap(), Outcome::Exported(name) if name == "backup.json.gz")
        );
        assert_eq!(&std::fs::read(&path).unwrap()[..2], &[0x1f, 0x8b]);
        assert!(matches!(
            Job::Import(path).run(&target).await.unwrap(),
            Outcome::Imported { waiting: 0 }
        ));
        assert!(gooncave_core::trash_enabled(&target).await.unwrap());
        assert!(
            crate::query::Preferences::load(&target)
                .await
                .unwrap()
                .trash_enabled
        );
        let damaged = db_path("damaged.json.gz");
        std::fs::write(&damaged, b"damaged").unwrap();
        assert!(Job::Import(damaged).run(&target).await.is_err());
        assert!(gooncave_core::trash_enabled(&target).await.unwrap());
    }
}

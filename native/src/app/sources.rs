mod data;
mod render;

use super::*;
pub(super) use data::{load, Favorite, Report};
use makepad_widgets::makepad_platform::{file_dialogs::FileDialogAction, OpenUrlInPlace};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Close,
    Open(usize),
    Copy(usize),
    #[cfg(any(target_os = "android", target_os = "ios"))]
    Share(usize),
    Save,
    Scan,
}

#[derive(Default)]
pub(super) struct Dialog {
    report: Option<Report>,
    busy: bool,
    panel: Rect,
    strip: Rect,
    offset: f64,
    limit: f64,
    focus: Option<Action>,
    targets: Vec<(Rect, Action)>,
    scroll: f64,
    bottom: f64,
    drag: Option<(Vec2d, Vec2d)>,
}

impl Dialog {
    fn reveal(&mut self, r: Rect) {
        let top = self.panel.pos.y;
        let bottom = top + self.panel.size.y;
        self.scroll =
            (self.scroll + (r.pos.y - top).min(0.) + (r.pos.y + r.size.y - bottom).max(0.))
                .clamp(0., self.bottom);
    }

    fn hit(&self, p: Vec2d) -> Option<Action> {
        if !self.panel.contains(p) {
            return Some(Action::Close);
        }
        self.targets
            .iter()
            .find_map(|(r, a)| r.contains(p).then_some(*a))
    }

    fn input(&mut self, cx: &mut Cx, event: &Event, area: Area) -> Option<Action> {
        if dismiss_requested(event) {
            return Some(Action::Close);
        }
        match event {
            Event::KeyDown(e) if !e.is_repeat => match e.key_code {
                KeyCode::ReturnKey | KeyCode::Space | KeyCode::NumpadEnter => return self.focus,
                KeyCode::Tab | KeyCode::ArrowRight | KeyCode::ArrowLeft
                    if !self.targets.is_empty() =>
                {
                    let back = e.modifiers.shift || e.key_code == KeyCode::ArrowLeft;
                    let n = self.targets.len();
                    let index = self
                        .targets
                        .iter()
                        .position(|(_, a)| Some(*a) == self.focus);
                    let i = if back {
                        (index.unwrap_or(0) + n - 1) % n
                    } else {
                        (index.unwrap_or(n - 1) + 1) % n
                    };
                    let (r, a) = self.targets[i];
                    self.focus = Some(a);
                    self.reveal(r);
                    if !matches!(a, Action::Close | Action::Scan | Action::Save) {
                        let left = self.strip.pos.x + 24.;
                        let right = self.strip.pos.x + self.strip.size.x - 24.;
                        self.offset = (self.offset
                            + (r.pos.x - left).min(0.)
                            + (r.pos.x + r.size.x - right).max(0.))
                        .clamp(0., self.limit);
                    }
                }
                _ => return None,
            },
            Event::Scroll(e)
                if self.panel.contains(e.abs)
                    && self.bottom > 0.
                    && (!self.strip.contains(e.abs) || e.scroll.y.abs() >= e.scroll.x.abs()) =>
            {
                self.scroll = (self.scroll + e.scroll.y).clamp(0., self.bottom);
            }
            Event::Scroll(e) if self.strip.contains(e.abs) => {
                let change = if e.scroll.x.abs() > e.scroll.y.abs() {
                    e.scroll.x
                } else {
                    e.scroll.y
                };
                self.offset = (self.offset + change).clamp(0., self.limit);
            }
            Event::FingerCancel(_) | Event::Pause => self.drag = None,
            _ => match event.hits(cx, area) {
                Hit::FingerDown(e) if e.device.is_primary_hit() => {
                    self.drag = Some((e.abs, dvec2(self.offset, self.scroll)))
                }
                Hit::FingerMove(e) => {
                    if let Some((origin, start)) = self.drag {
                        let delta = origin - e.abs;
                        if self.strip.contains(origin) && delta.x.abs() > delta.y.abs() {
                            self.offset = (start.x + delta.x).clamp(0., self.limit);
                        } else if self.panel.contains(origin) {
                            self.scroll = (start.y + delta.y).clamp(0., self.bottom);
                        }
                    }
                }
                Hit::FingerUp(e) => {
                    let (origin, _) = self.drag.take()?;
                    if e.is_over
                        && (origin - e.abs).length() < AXIS_THRESHOLD
                        && self.hit(origin) == self.hit(e.abs)
                    {
                        return self.hit(origin);
                    }
                }
                _ => return None,
            },
        }
        area.redraw(cx);
        None
    }
}

#[derive(Default)]
pub(super) struct Pending(HashSet<String>);

impl Pending {
    fn start(&mut self, file: &str) -> bool {
        self.0.insert(file.to_owned())
    }

    fn finish(&mut self, file: &str, visible: Option<&str>) -> bool {
        self.0.remove(file) && visible == Some(file)
    }
}

impl Gallery {
    pub(super) fn open_sources(&mut self, cx: &mut Cx) {
        self.close_viewer_menu();
        let Some(d) = self.detail.as_mut() else {
            return;
        };
        d.sources = Some(Dialog::default());
        cx.set_key_focus(self.area);
        self.load_sources(cx, false);
    }

    fn load_sources(&mut self, cx: &mut Cx, scan: bool) {
        let Some(d) = self.detail.as_mut() else {
            return;
        };
        let Some(dialog) = d.sources.as_mut().filter(|s| !s.busy) else {
            return;
        };
        dialog.busy = true;
        let id = self.files[d.index].id.clone();
        if !self.pending_sources.start(&id) {
            return;
        }
        let links = if scan {
            None
        } else {
            d.tags
                .as_ref()
                .and_then(|r| r.as_ref().ok())
                .map(|p| p.links.clone())
        };
        let request = Request::Sources(id, links, self.settings.debug_info, scan);
        self.request(cx, request);
    }

    pub(super) fn source_reply(&mut self, cx: &mut Cx, id: String, scan: bool, report: Report) {
        let visible = self
            .detail
            .as_ref()
            .map(|d| self.files[d.index].id.as_str());
        if !self.pending_sources.finish(&id, visible) {
            return;
        }
        let Some(d) = self.detail.as_mut() else {
            return;
        };
        if let Some(dialog) = d.sources.as_mut() {
            dialog.busy = false;
            dialog.report = Some(report);
        }
        if scan && self.welcome.appearance.shows(Section::Tags) {
            let generation = d.generation;
            self.request(cx, Request::Tags(generation, id));
        }
        self.area.redraw(cx);
    }

    pub(super) fn source_input(&mut self, cx: &mut Cx, event: &Event) {
        let Some(d) = self.detail.as_mut() else {
            return;
        };
        let Some(dialog) = d.sources.as_mut() else {
            return;
        };
        let Some(action) = dialog.input(cx, event, self.area) else {
            return;
        };
        match action {
            Action::Close => d.sources = None,
            Action::Scan => self.load_sources(cx, true),
            Action::Save if self.saving_source.is_some() => return,
            #[cfg(any(target_os = "android", target_os = "ios"))]
            Action::Save => {
                let id = self.files[d.index].id.clone();
                self.saving_source = Some(id.clone());
                self.request(cx, Request::ShareOriginal(id));
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Action::Save => {
                let file = &self.files[d.index];
                let name = std::path::Path::new(&file.path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("original");
                self.saving_source = Some(file.id.clone());
                crate::file_dialog::save(
                    cx,
                    makepad_widgets::makepad_platform::file_dialogs::FileDialog::new()
                        .set_title("Download file".into())
                        .set_id(live_id!(save_source))
                        .set_filename(name.into()),
                );
            }
            other => {
                let index = match other {
                    Action::Open(i) | Action::Copy(i) => i,
                    #[cfg(any(target_os = "android", target_os = "ios"))]
                    Action::Share(i) => i,
                    _ => unreachable!(),
                };
                let Some(card) = dialog.report.as_ref().and_then(|r| r.cards.get(index)) else {
                    return;
                };
                if matches!(action, Action::Open(_)) {
                    cx.open_url(&card.url, OpenUrlInPlace::No);
                } else {
                    #[cfg(target_os = "ios")]
                    if matches!(action, Action::Share(_)) {
                        let url = card.url.clone();
                        self.share_web_link(cx, url);
                        return;
                    }
                    #[cfg(target_os = "android")]
                    if matches!(action, Action::Share(_)) {
                        match explore::detail::android::share_link(&card.url){
                            Ok(())=>return,
                            Err(_)=>eprintln!("[developer] Android share sheet unavailable, copying the source link"),
                        }
                    }
                    cx.copy_to_clipboard(&card.url);
                    self.notices.push_back(imports::Notice::Success(format!(
                        "{} link copied",
                        card.site
                    )));
                }
            }
        }
        self.area.redraw(cx);
    }

    #[cfg(target_os = "ios")]
    pub(super) fn share_web_link(&mut self, cx: &mut Cx, url: String) {
        if self.saving_source.is_some() {
            return;
        }
        self.saving_source = Some(url.clone());
        self.request(cx, Request::ShareSourceLink(url));
    }

    pub(super) fn source_save_event(&mut self, cx: &mut Cx, event: &Event) {
        let Event::Actions(actions) = event else {
            return;
        };
        if self.saving_source.is_none() {
            return;
        }
        for action in actions {
            match action.downcast_ref::<FileDialogAction>() {
                Some(FileDialogAction::SaveFileSelected { id, path })
                    if *id == live_id!(save_source) =>
                {
                    if let Some(file) = self.saving_source.take() {
                        self.request(cx, Request::SaveSource(file, path.clone()));
                    }
                }
                Some(FileDialogAction::SaveFileCancelled { id })
                    if *id == live_id!(save_source) =>
                {
                    self.saving_source = None
                }
                _ => {}
            }
        }
    }
}

#[cfg(target_os = "android")]
pub(super) async fn share_original(
    db: &gooncave_core::db::Database,
    id: String,
) -> Result<(), String> {
    let source = gooncave_core::files::original_for_export(db, id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("The original is unavailable.")?;
    tokio::task::spawn_blocking(move || {
        explore::detail::android::share_original(
            source
                .to_str()
                .ok_or("The original filename is not valid UTF-8.")?,
        )
        .map_err(|error| {
            eprintln!("[developer] Android file share failed: {error}");
            "Could not share the original. Check the available storage and try again.".to_string()
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(target_os = "ios")]
pub(super) async fn share_original(
    db: &gooncave_core::db::Database,
    id: String,
) -> Result<(), String> {
    gooncave_core::native_share::send_library_file(db, id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "The original is unavailable.".to_string())?;
    Ok(())
}

pub(super) async fn save(
    db: &gooncave_core::db::Database,
    id: String,
    dest: std::path::PathBuf,
) -> Result<(), String> {
    let source = gooncave_core::files::original_for_export(db, id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("The original is unavailable.")?;
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let mut input = std::fs::File::open(source)?;
        #[cfg(target_os = "linux")]
        if crate::file_dialog::portal_document(&dest) {
            let mut output = std::fs::File::create(dest)?;
            std::io::copy(&mut input, &mut output)?;
            return output.sync_all();
        }
        let mut output = tempfile::NamedTempFile::new_in(
            dest.parent().ok_or(std::io::ErrorKind::InvalidInput)?,
        )?;
        std::io::copy(&mut input, &mut output)?;
        output.as_file().sync_all()?;
        output.persist_noclobber(dest)?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("Could not save this file. Choose a new filename and try again. {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_reuses_pending_work_and_receives_only_its_file() {
        let mut pending = Pending::default();
        assert!(pending.start("first"));
        assert!(!pending.start("first"));
        assert!(pending.start("second"));
        assert!(!pending.finish("first", Some("second")));
        assert!(pending.start("first"));
        assert!(pending.finish("second", Some("second")));
        assert!(!pending.finish("second", Some("second")));
        assert!(!pending.finish("first", None));
        assert!(pending.start("first"));
    }

    #[tokio::test]
    async fn save_copies_original_without_replacing_existing_file() {
        let root = tempfile::tempdir().unwrap();
        let db = gooncave_core::db::Database::open(
            &root.path().join("data"),
            &root.path().join("library"),
        )
        .unwrap();
        let input = db.library().root.join("original.png");
        ::image::RgbImage::new(32, 32).save(&input).unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let id = crate::library::page(&db, Default::default(), 0)
            .await
            .unwrap()
            .files[0]
            .id
            .clone();
        let output = root.path().join("saved.png");
        std::fs::write(&output, b"existing").unwrap();
        assert!(save(&db, id.clone(), output.clone()).await.is_err());
        assert_eq!(std::fs::read(&output).unwrap(), b"existing");
        let output = root.path().join("another.png");
        save(&db, id, output.clone()).await.unwrap();
        assert_eq!(
            std::fs::read(output).unwrap(),
            std::fs::read(input).unwrap()
        );
        assert!(save(&db, "missing".into(), root.path().join("missing.png"))
            .await
            .is_err());
    }

    #[test]
    fn short_panel_reveals_scan_then_close_without_scrolling_past_content() {
        let mut dialog = Dialog {
            panel: Rect {
                pos: dvec2(16., 16.),
                size: dvec2(512., 280.),
            },
            bottom: 150.,
            ..Default::default()
        };
        let mut button = Rect {
            pos: dvec2(450., 350.),
            size: dvec2(40., 40.),
        };
        dialog.reveal(button);
        assert_eq!(dialog.scroll, 94.);
        button.pos.y = 24. - dialog.scroll;
        dialog.reveal(button);
        assert_eq!(dialog.scroll, 8.);
        button.pos.y = 500.;
        dialog.reveal(button);
        assert_eq!(dialog.scroll, dialog.bottom);
    }
}
